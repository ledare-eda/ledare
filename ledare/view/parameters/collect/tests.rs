// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit and integration tests for `collect_data`: CLI parsing, textproto
//! formatting, binary protobuf manifest and parameter/requirement inputs,
//! provenance tracking, base-vs-variant diffs (maps, bytes, non-finite floats,
//! invalid lengths, extensions, editions oneofs, proto3 implicit presence),
//! child block hierarchy, cross-repository `--descriptor_set_in`, and schema
//! compatibility isolation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use collect_manifest_rust_proto::ledare::view::parameters::{
    CollectChildRef, CollectManifest, CollectNode, CollectSchema,
};
use parameters_view_rust_proto::ledare::view::parameters::{
    FieldView, OriginKind, field_view, scalar_value,
};

use crate::origins::{short_package_path, split_field_path};
use crate::schema::order_proto_roots;
use crate::textproto::{format_bytes_textproto, format_num_compact};
use crate::{build_view_data, parse_args};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestTempDir {
    path: PathBuf,
}

impl TestTempDir {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..1000 {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("ledare_collect_test_{name}_{pid}_{seq}"));
            if std::fs::create_dir(&path).is_ok() {
                return Self { path };
            }
        }
        panic!("could not create unique temp dir");
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn rlocation(env_var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("Bazel runfiles");
    let raw = std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    rf.rlocation(&raw)
        .unwrap_or_else(|| panic!("runfile {raw} not found"))
}

fn run_protoc_descriptor_set(
    protoc: &Path,
    roots: &[&str],
    proto_files: &[&str],
    out_ds: &Path,
    descriptor_set_in: &[&Path],
) {
    let mut cmd = Command::new(protoc);
    cmd.arg("--include_imports")
        .arg(format!("--descriptor_set_out={}", out_ds.display()));
    if !descriptor_set_in.is_empty() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let joined = descriptor_set_in
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(sep);
        cmd.arg(format!("--descriptor_set_in={joined}"));
    }
    for root in roots {
        cmd.arg(format!("-I{root}"));
    }
    for f in proto_files {
        cmd.arg(f);
    }
    let out = cmd.output().expect("run protoc");
    assert!(
        out.status.success(),
        "protoc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_binpb(
    binary_proto: &Path,
    ds_paths: &[&Path],
    message_type: &str,
    text: &str,
    out_path: &Path,
) -> PathBuf {
    let txt_path = out_path.with_extension("txtpb");
    std::fs::write(&txt_path, text).expect("write txtpb fixture");
    let mut cmd = Command::new(binary_proto);
    cmd.arg("--allow_partial")
        .arg("--allow_extensions")
        .arg(format!("--message={message_type}"))
        .arg(format!("--source={}", txt_path.display()));
    for ds in ds_paths {
        cmd.arg(format!("--descriptor_set={}", ds.display()));
    }
    cmd.arg(&txt_path).arg(out_path);
    let out = cmd.output().expect("run binary_proto");
    assert!(
        out.status.success(),
        "binary_proto failed for {message_type}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out_path.to_path_buf()
}

fn by_name(fields: &[FieldView]) -> HashMap<&str, &FieldView> {
    fields.iter().map(|f| (f.name.as_str(), f)).collect()
}

#[test]
fn parse_args_supports_inline_and_spaced_flags() {
    let parsed = parse_args([
        "--manifest=m.binpb".to_owned(),
        "--out".to_owned(),
        "out.binpb".to_owned(),
        "--protoc=protoc".to_owned(),
        "--descriptor-set=a.binpb".to_owned(),
        "--descriptor-set".to_owned(),
        "b.binpb".to_owned(),
        "--proto-root=r1".to_owned(),
        "--proto-file=f.proto".to_owned(),
    ])
    .expect("valid args");
    assert_eq!(parsed.manifest, PathBuf::from("m.binpb"));
    assert_eq!(parsed.out, PathBuf::from("out.binpb"));
    assert_eq!(parsed.protoc, Some(PathBuf::from("protoc")));
    assert_eq!(
        parsed.descriptor_sets,
        vec![PathBuf::from("a.binpb"), PathBuf::from("b.binpb")]
    );
    assert_eq!(parsed.proto_roots, vec!["r1"]);
    assert_eq!(parsed.proto_files, vec![PathBuf::from("f.proto")]);

    assert!(parse_args(["--out=o.binpb".to_owned()]).is_err());
    assert!(parse_args(["--manifest=m.binpb".to_owned()]).is_err());
    assert!(
        parse_args([
            "--manifest=m.binpb".to_owned(),
            "--out=o".to_owned(),
            "--bogus".to_owned()
        ])
        .is_err()
    );
}

#[test]
fn path_root_and_formatting_helpers_handle_edge_cases() {
    assert_eq!(
        split_field_path("cfg.item.[ledare.view.parameters.test.Declaration.extra]"),
        vec![
            "cfg",
            "item",
            "[ledare.view.parameters.test.Declaration.extra]"
        ]
    );
    assert_eq!(
        short_package_path(
            "blocks/strongarm/parameters/sky130A.txtpb",
            "//blocks/strongarm:strongarm"
        ),
        "parameters/sky130A.txtpb"
    );
    assert_eq!(
        short_package_path("other/pkg/file.txtpb", "//blocks/strongarm:strongarm"),
        "other/pkg/file.txtpb"
    );
    assert_eq!(
        order_proto_roots(&[
            ".".to_owned(),
            "a".to_owned(),
            "a/b/c".to_owned(),
            "a/b".to_owned(),
            "a".to_owned(),
        ]),
        vec!["a/b/c", "a/b", "a", "."]
    );
    assert_eq!(format_num_compact(f64::NAN, false), "nan");
    assert_eq!(format_num_compact(f64::INFINITY, false), "inf");
    assert_eq!(format_num_compact(f64::NEG_INFINITY, false), "-inf");
    assert_eq!(format_num_compact(0.0, false), "0");
    assert_eq!(format_num_compact(0.0, true), "0");
    assert_eq!(format_num_compact(-0.0, false), "-0");
    assert_eq!(format_num_compact(-0.0, true), "-0");
    assert_eq!(format_num_compact(2.0, false), "2");
    assert_eq!(format_num_compact(1.0000001, false), "1.0000001");
    assert_eq!(format_num_compact(1e308, false), "1e+308");
    assert_eq!(format_num_compact(1e-5, false), "1e-05");
    assert_eq!(
        format_bytes_textproto(b"a\"b\\c\x00\n"),
        "\"a\\\"b\\\\c\\000\\n\""
    );
}

#[test]
fn collects_origins_diffs_maps_oneofs_children_extensions_and_docstrings() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let test_proto = rlocation("TEST_PROTO");
    let circuit_proto = rlocation("CIRCUIT_PROTO");
    let params_proto = rlocation("PARAMETERS_PROTO");
    let units_proto = rlocation("UNITS_PROTO");
    let quantity_proto = rlocation("QUANTITY_PROTO");
    let well_known_desc = rlocation("WELL_KNOWN_DESCRIPTOR_PROTO");

    let repo_root = params_proto
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .to_string_lossy()
        .into_owned();
    let wk_str = well_known_desc.to_string_lossy();
    let wk_idx = wk_str
        .find("/google/protobuf/")
        .expect("well-known google/protobuf prefix");
    let wk_root = wk_str[..wk_idx].to_owned();

    let tmp = TestTempDir::new("full");
    let t = tmp.path();
    let ds_path = t.join("encode_schema.binpb");

    let rel = |p: &Path| {
        p.strip_prefix(&repo_root)
            .expect("relative to repo root")
            .to_string_lossy()
            .into_owned()
    };
    let rel_test = rel(&test_proto);
    let rel_circuit = rel(&circuit_proto);
    let rel_params = rel(&params_proto);
    let rel_units = rel(&units_proto);
    let rel_quantity = rel(&quantity_proto);

    run_protoc_descriptor_set(
        &protoc,
        &[&repo_root, &wk_root],
        &[
            &rel_test,
            &rel_circuit,
            &rel_params,
            &rel_units,
            &rel_quantity,
        ],
        &ds_path,
        &[],
    );

    let child_type = "ledare.view.parameters.test.ChildParams";
    let sample_type = "ledare.view.parameters.test.SampleParams";
    let reqs_type = "ledare.view.parameters.test.SampleReqs";

    let child_base_raw = write_binpb(
        &binary_proto,
        &[&ds_path],
        child_type,
        "wn { um: 0.42 }\nwp { um: 0.84 }\n",
        &t.join("child_base_raw.binpb"),
    );
    let child_base_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        child_type,
        "wn { um: 0.42 }\nwp { um: 0.84 }\n",
        &t.join("child_base_merged.binpb"),
    );
    let child_var_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        child_type,
        "wn { um: 1.26 }\nwp { um: 0.84 }\n",
        &t.join("child_var_merged.binpb"),
    );

    let base_common = "\
input_pair { w { um: 1.5 } l { um: 0.15 } fingers: 4 multiplier: 1 }
coupling { numerator: 1 denominator: 2 }
match_level: PRECISE
pins { port: \"inp\" at { nm: -500 } }
single_cuts { nets: \"vdd\" why: \"narrow strap\" at: \"m1/m2\" }
no_matched_enclosures { devices: \"M1\" why: \"asymmetrical guard\" }
weights { key: \"zeta\" value: 2 }
weights { key: \"alpha\" value: 1 }
named_stages { key: \"s1\" value { wn { um: 0.5 } wp { um: 1.0 } } }
choice_a: 0
blob: \"payload -1 uA end\\000\\n\"
byte_map { key: \"k\" value: \"a\\\"b\" }
gain: inf
nan_probe: nan
fine_ratio: 1.0000001
cfg {
  item {
    label_id: 1
    [ledare.view.parameters.test.Declaration.extra]: 1
  }
  stages { key: \"s1\" value { wn { um: 0.5 } wp { um: 1.0 } } }
}
probe_length { um: inf }
huge_length { um: 1e308 }
[ledare.view.parameters.test.review_count]: 1
";
    let base_raw = write_binpb(
        &binary_proto,
        &[&ds_path],
        sample_type,
        base_common,
        &t.join("base_raw.binpb"),
    );
    let base_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        sample_type,
        &format!("{base_common}stage {{ wn {{ um: 1.26 }} wp {{ um: 0.84 }} }}\n"),
        &t.join("base_merged.binpb"),
    );
    let var_raw = write_binpb(
        &binary_proto,
        &[&ds_path],
        sample_type,
        "\
cfg {
  item {
    [ledare.view.parameters.test.Declaration.extra]: 2
  }
  stages { key: \"s1\" value { wn { um: 0.8 } wp { um: 1.0 } } }
}
added_cfg {
  item {
    [ledare.view.parameters.test.Declaration.extra]: 3
  }
  stages { key: \"gain\" value { wn { um: 0.4 } wp { um: 0.6 } } }
}
empty_cfg {}
[ledare.view.parameters.test.review_count]: 2
",
        &t.join("var_raw.binpb"),
    );
    let var_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        sample_type,
        "\
input_pair { w { um: 1.5 } l { um: 0.15 } fingers: 4 multiplier: 1 }
slices: 4
coupling { numerator: 1 denominator: 2 }
match_level: PRECISE
pins { port: \"inp\" at { nm: -500 } }
single_cuts { nets: \"vdd\" why: \"narrow strap\" at: \"m1/m2\" }
no_matched_enclosures { devices: \"M1\" why: \"asymmetrical guard\" }
stage { wn { um: 1.26 } wp { um: 0.84 } }
weights { key: \"zeta\" value: 3 }
weights { key: \"alpha\" value: 1 }
named_stages { key: \"s1\" value { wn { um: 0.5 } wp { um: 1.0 } } }
choice_b: 1
blob: \"payload -2 uA end\\000\\n\"
byte_map { key: \"k\" value: \"a\\\"b\" }
gain: -inf
nan_probe: nan
fine_ratio: 1.0000002
cfg {
  item {
    label_id: 1
    [ledare.view.parameters.test.Declaration.extra]: 2
  }
  stages { key: \"s1\" value { wn { um: 0.8 } wp { um: 1.0 } } }
}
added_cfg {
  item {
    [ledare.view.parameters.test.Declaration.extra]: 3
  }
  stages { key: \"gain\" value { wn { um: 0.4 } wp { um: 0.6 } } }
}
empty_cfg {}
probe_length { um: nan }
huge_length { um: 1e308 }
[ledare.view.parameters.test.review_count]: 2
",
        &t.join("var_merged.binpb"),
    );

    let base_req_raw = write_binpb(
        &binary_proto,
        &[&ds_path],
        reqs_type,
        "lifetime { temperature { value: 90 unit: \"degC\" } supply_scales: [0.9, 1.0, 1.083] }\ndelay_max { value: 500 unit: \"ps\" }\n",
        &t.join("base_req_raw.binpb"),
    );
    let base_req_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        reqs_type,
        "lifetime { temperature { value: 90 unit: \"degC\" } supply_scales: [0.9, 1.0, 1.083] }\ndelay_max { value: 500 unit: \"ps\" }\n",
        &t.join("base_req_merged.binpb"),
    );
    let var_req_merged = write_binpb(
        &binary_proto,
        &[&ds_path],
        reqs_type,
        "lifetime { temperature { value: 90 unit: \"degC\" } supply_scales: [0.9, 1.0, 1.083] }\ndelay_max { value: 300 unit: \"ps\" }\n",
        &t.join("var_req_merged.binpb"),
    );

    let manifest = CollectManifest {
        root: "//test:var".into(),
        pdk: "pdkA".into(),
        nodes: vec![
            CollectNode {
                block: "//test:child_base".into(),
                name: "child_base".into(),
                parameters_binary: child_base_merged.to_string_lossy().into_owned(),
                parameters_type: child_type.into(),
                raw_parameters_binary: child_base_raw.to_string_lossy().into_owned(),
                raw_parameters_short: "test/child/pdkA.txtpb".into(),
                ..Default::default()
            },
            CollectNode {
                block: "//test:child_var".into(),
                name: "child_var".into(),
                parameters_binary: child_var_merged.to_string_lossy().into_owned(),
                parameters_type: child_type.into(),
                raw_parameter_paths: vec!["wn".into()],
                variant_of: "//test:child_base".into(),
                ..Default::default()
            },
            CollectNode {
                block: "//test:base".into(),
                name: "base".into(),
                parameters_binary: base_merged.to_string_lossy().into_owned(),
                parameters_type: sample_type.into(),
                requirements_binary: base_req_merged.to_string_lossy().into_owned(),
                requirements_type: reqs_type.into(),
                raw_parameters_binary: base_raw.to_string_lossy().into_owned(),
                raw_parameters_short: "test/parameters/pdkA.txtpb".into(),
                raw_requirements_binary: base_req_raw.to_string_lossy().into_owned(),
                raw_requirements_short: "test/requirements/pdkA.txtpb".into(),
                children: vec![CollectChildRef {
                    field: "stage".into(),
                    block: "//test:child_var".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            CollectNode {
                block: "//test:var".into(),
                name: "var".into(),
                parameters_binary: var_merged.to_string_lossy().into_owned(),
                parameters_type: sample_type.into(),
                requirements_binary: var_req_merged.to_string_lossy().into_owned(),
                requirements_type: reqs_type.into(),
                raw_parameters_binary: var_raw.to_string_lossy().into_owned(),
                raw_parameters_short: "test/parameters/var.txtpb".into(),
                raw_parameter_paths: vec![
                    "slices".into(),
                    "weights".into(),
                    "choice_b".into(),
                    "gain".into(),
                ],
                raw_requirement_paths: vec!["delay_max".into()],
                variant_of: "//test:base".into(),
                children: vec![CollectChildRef {
                    field: "stage".into(),
                    block: "//test:child_var".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let data = build_view_data(
        &manifest,
        &[ds_path],
        Some(&protoc),
        &[repo_root, wk_root],
        &[
            test_proto,
            circuit_proto,
            params_proto,
            units_proto,
            quantity_proto,
        ],
    )
    .expect("build_view_data");

    assert_eq!(data.block, "//test:var");
    assert_eq!(data.variant_of, "//test:base");
    assert_eq!(data.variant_of_name, "base");

    let params = data.parameters.as_option().expect("parameters view");
    assert!(params.doc.contains("Top-level fixture block parameters"));

    let p_raw = data.parameters_raw.as_option().expect("parameters_raw");
    assert!(p_raw.content.starts_with(
        "# proto-file: ledare/view/parameters/collect_data_test.proto\n# proto-message: ledare.view.parameters.test.SampleParams\n\n"
    ));
    assert!(p_raw.content.contains("slices: 4"));

    let r_raw = data.requirements_raw.as_option().expect("requirements_raw");
    assert!(r_raw.content.starts_with(
        "# proto-file: ledare/view/parameters/collect_data_test.proto\n# proto-message: ledare.view.parameters.test.SampleReqs\n\n"
    ));
    assert!(r_raw.content.contains("unit: \"ps\""));

    let p_fields = by_name(&params.fields);

    // Custom options, default diff, variant BUILD origin, docstring.
    let slices = p_fields["slices"];
    assert_eq!(
        slices.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_BUILD)
    );
    assert!(slices.variant_api);
    assert_eq!(slices.at_least, Some(1.0));
    assert_eq!(slices.default_text, "2");
    assert!(slices.doc.contains("Minimum number of parallel slices"));
    let slices_diff = slices.diff.as_option().expect("slices diff");
    assert_eq!(slices_diff.old_summary, "2 (default)");
    assert_eq!(slices_diff.new_summary, "4");

    // Required MosfetSize with inherited file origin.
    let inp = p_fields["input_pair"];
    assert!(inp.required);
    assert_eq!(
        inp.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_FILE)
    );
    assert!(
        inp.origin
            .as_option()
            .unwrap()
            .location
            .contains("via //test:base")
    );
    let Some(field_view::Value::MosfetSize(ms)) = &inp.value else {
        panic!("expected MosfetSize");
    };
    assert_eq!(ms.w_nm, 1500);
    assert_eq!(ms.l_nm, 150);
    assert_eq!(ms.fingers, 4);
    assert!(!ms.fingers_default);

    // Recursive child variant block.
    let stage = p_fields["stage"];
    assert_eq!(
        stage.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_CHILD)
    );
    let Some(field_view::Value::ChildBlock(cb)) = &stage.value else {
        panic!("expected ChildBlock");
    };
    assert_eq!(cb.target, "//test:child_var");
    assert_eq!(cb.variant_of, "//test:child_base");
    assert_eq!(cb.changed_count, 1);

    // Maps: sorted keys, key-level diff summary, deterministic raw_text order.
    let weights = p_fields["weights"];
    assert_eq!(weights.type_name, "map<string, int32>");
    let Some(field_view::Value::MapValue(mv)) = &weights.value else {
        panic!("expected MapValue");
    };
    let weight_pairs: Vec<(&str, &str)> = mv
        .entries
        .iter()
        .map(|e| (e.key.as_str(), e.value_display.as_str()))
        .collect();
    assert_eq!(weight_pairs, vec![("alpha", "1"), ("zeta", "3")]);
    let w_diff = weights.diff.as_option().expect("weights diff");
    assert_eq!(w_diff.old_summary, "zeta: 2");
    assert_eq!(w_diff.new_summary, "zeta: 3");
    assert!(w_diff.old_raw.contains("\"zeta\""));
    assert!(
        weights.raw_text.find("\"alpha\"").unwrap() < weights.raw_text.find("\"zeta\"").unwrap()
    );

    // Bytes, non-finite floats, NaN equality, round-trip precision.
    let blob = p_fields["blob"];
    let Some(field_view::Value::Scalar(blob_sv)) = &blob.value else {
        panic!("expected Scalar for blob");
    };
    assert_eq!(
        blob_sv.kind.as_known(),
        Some(scalar_value::Kind::SCALAR_BYTES)
    );
    assert_eq!(blob_sv.display, "\"payload -2 uA end\\000\\n\"");
    assert_eq!(
        blob.diff.as_option().unwrap().old_summary,
        "\"payload -1 uA end\\000\\n\""
    );

    let gain = p_fields["gain"];
    assert_eq!(gain.diff.as_option().unwrap().old_summary, "inf");
    assert_eq!(gain.diff.as_option().unwrap().new_summary, "-inf");

    let nan_probe = p_fields["nan_probe"];
    assert!(
        !nan_probe.diff.is_set(),
        "unchanged NaN must not report a diff"
    );

    let fine_ratio = p_fields["fine_ratio"];
    assert_eq!(
        fine_ratio.diff.as_option().unwrap().old_summary,
        "1.0000001"
    );
    assert_eq!(
        fine_ratio.diff.as_option().unwrap().new_summary,
        "1.0000002"
    );

    // Invalid Length handling (inf / nan / 1e308).
    let probe_len = p_fields["probe_length"];
    let Some(field_view::Value::Length(pl)) = &probe_len.value else {
        panic!("expected Length");
    };
    assert_eq!(pl.invalid_display, "nan \u{b5}m (invalid length)");
    assert_eq!(
        probe_len.diff.as_option().unwrap().old_summary,
        "inf \u{b5}m (invalid length)"
    );
    let huge_len = p_fields["huge_length"];
    let Some(field_view::Value::Length(hl)) = &huge_len.value else {
        panic!("expected Length");
    };
    assert!(hl.invalid_display.contains("1e+308"));
    assert!(hl.invalid_display.contains("invalid length"));

    // Deep nested message with nested extension & nested map diff.
    let Some(field_view::Value::NestedMessage(cfg_nm)) = &p_fields["cfg"].value else {
        panic!("expected NestedMessage for cfg");
    };
    let cfg_fields = by_name(&cfg_nm.message.as_option().unwrap().fields);
    let Some(field_view::Value::NestedMessage(item_nm)) = &cfg_fields["item"].value else {
        panic!("expected NestedMessage for item");
    };
    let item_fields = by_name(&item_nm.message.as_option().unwrap().fields);
    let nested_ext = item_fields["[ledare.view.parameters.test.Declaration.extra]"];
    assert!(nested_ext.doc.contains("Nested extension field"));
    assert_eq!(
        nested_ext.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_FILE)
    );
    assert_eq!(nested_ext.diff.as_option().unwrap().old_summary, "1");
    assert_eq!(nested_ext.diff.as_option().unwrap().new_summary, "2");
    let nested_stages_diff = cfg_fields["stages"]
        .diff
        .as_option()
        .expect("nested stages diff");
    assert!(nested_stages_diff.old_summary.contains("0.5"));
    assert!(nested_stages_diff.new_summary.contains("0.8"));

    // Newly added nested message vs empty presence-only message.
    let Some(field_view::Value::NestedMessage(added_nm)) = &p_fields["added_cfg"].value else {
        panic!("expected NestedMessage for added_cfg");
    };
    let added_fields = by_name(&added_nm.message.as_option().unwrap().fields);
    let Some(field_view::Value::NestedMessage(added_item_nm)) = &added_fields["item"].value else {
        panic!("expected NestedMessage for added_cfg.item");
    };
    let added_ext = by_name(&added_item_nm.message.as_option().unwrap().fields)["[ledare.view.parameters.test.Declaration.extra]"];
    assert!(added_ext.variant_api);
    assert_eq!(added_ext.diff.as_option().unwrap().old_summary, "(unset)");
    assert_eq!(added_ext.diff.as_option().unwrap().new_summary, "3");

    let empty_cfg = p_fields["empty_cfg"];
    assert_eq!(empty_cfg.diff.as_option().unwrap().old_summary, "(unset)");
    assert_eq!(empty_cfg.diff.as_option().unwrap().new_summary, "{}");
    let Some(field_view::Value::NestedMessage(empty_nm)) = &empty_cfg.value else {
        panic!("expected NestedMessage for empty_cfg");
    };
    assert!(
        empty_nm
            .message
            .as_option()
            .unwrap()
            .fields
            .iter()
            .all(|f| !f.diff.is_set())
    );

    // Top-level extension.
    let ext = p_fields["[ledare.view.parameters.test.review_count]"];
    assert_eq!(ext.number, 100);
    assert!(ext.doc.contains("Custom extension count"));
    assert_eq!(
        ext.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_FILE)
    );
    assert_eq!(ext.diff.as_option().unwrap().old_summary, "1");
    assert_eq!(ext.diff.as_option().unwrap().new_summary, "2");
    assert!(
        ext.raw_text
            .contains("[ledare.view.parameters.test.review_count]")
    );

    // Editions oneof presence clear.
    let choice_a = p_fields["choice_a"];
    assert!(!choice_a.is_set);
    assert!(choice_a.is_active);
    assert!(
        choice_a.value.is_none(),
        "cleared oneof arm must leave value unset"
    );
    assert_eq!(choice_a.diff.as_option().unwrap().old_summary, "0");
    assert_eq!(choice_a.diff.as_option().unwrap().new_summary, "(unset)");
    assert_eq!(
        choice_a.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_BUILD)
    );

    let choice_b = p_fields["choice_b"];
    assert!(choice_b.is_set);
    assert_eq!(choice_b.diff.as_option().unwrap().old_summary, "(unset)");
    assert_eq!(choice_b.diff.as_option().unwrap().new_summary, "1");

    // Requirements Quantity diff.
    let reqs = data.requirements.as_option().expect("requirements view");
    let r_fields = by_name(&reqs.fields);
    let delay = r_fields["delay_max"];
    assert_eq!(delay.dimension, "s");
    let d_diff = delay.diff.as_option().expect("delay diff");
    assert_eq!(d_diff.old_quantity.as_option().unwrap().value, 500.0);
    assert_eq!(d_diff.old_quantity.as_option().unwrap().unit, "ps");
    assert_eq!(d_diff.new_quantity.as_option().unwrap().value, 300.0);
    assert_eq!(d_diff.new_quantity.as_option().unwrap().unit, "ps");
}

#[test]
fn cross_repository_import_resolved_from_descriptor_set() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("cross_repo");
    let t = tmp.path();

    let ext_root = t.join("external_repo");
    std::fs::create_dir_all(ext_root.join("ext_mod")).unwrap();
    std::fs::write(
        ext_root.join("ext_mod/shared.proto"),
        "syntax = \"proto3\";\npackage ext_mod;\nmessage SharedConfig { int32 factor = 1; }\n",
    )
    .unwrap();
    let ext_ds = t.join("ext.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&ext_root.to_string_lossy()],
        &["ext_mod/shared.proto"],
        &ext_ds,
        &[],
    );

    let local_root = t.join("local_repo");
    std::fs::create_dir_all(local_root.join("blk")).unwrap();
    std::fs::write(
        local_root.join("blk/local.proto"),
        "syntax = \"proto3\";\npackage blk;\nimport \"ext_mod/shared.proto\";\n\
         // Local parameters importing an external schema.\n\
         message LocalParams {\n  // Imported factor block.\n  ext_mod.SharedConfig cfg = 1;\n}\n",
    )
    .unwrap();
    let local_ds = t.join("local.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&local_root.to_string_lossy()],
        &["blk/local.proto"],
        &local_ds,
        &[&ext_ds],
    );

    let params_bin = write_binpb(
        &binary_proto,
        &[&ext_ds, &local_ds],
        "blk.LocalParams",
        "cfg { factor: 7 }\n",
        &t.join("local_params.binpb"),
    );

    let manifest = CollectManifest {
        root: "//blk:demo".into(),
        pdk: "pdkA".into(),
        nodes: vec![CollectNode {
            block: "//blk:demo".into(),
            name: "demo".into(),
            parameters_binary: params_bin.to_string_lossy().into_owned(),
            parameters_type: "blk.LocalParams".into(),
            ..Default::default()
        }],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![
                ext_ds.to_string_lossy().into_owned(),
                local_ds.to_string_lossy().into_owned(),
            ],
            proto_roots: vec![local_root.to_string_lossy().into_owned()],
            proto_files: vec!["blk/local.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    let params = data.parameters.as_option().unwrap();
    assert!(
        params
            .doc
            .contains("Local parameters importing an external schema")
    );
    let cfg = by_name(&params.fields)["cfg"];
    assert!(cfg.doc.contains("Imported factor block"));
}

#[test]
fn disambiguates_repos_preserves_large_inline_map_and_empty_override_origin() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("origins");
    let t = tmp.path();

    let root = t.join("protos");
    std::fs::create_dir_all(root.join("pkg")).unwrap();
    std::fs::write(
        root.join("pkg/p.proto"),
        "edition = \"2023\";\npackage pkg;\n\
         message Sub { int32 x = 1; }\n\
         message Child { int32 width = 1; }\n\
         message Root {\n\
           map<string, int32> big_map = 1;\n\
           int32 sibling = 2;\n\
           Sub sub = 3;\n\
           Child c1 = 4;\n\
           Child c2 = 5;\n\
         }\n",
    )
    .unwrap();
    let ds = t.join("p.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&root.to_string_lossy()],
        &["pkg/p.proto"],
        &ds,
        &[],
    );

    let c1_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "pkg.Child",
        "width: 10\n",
        &t.join("c1.binpb"),
    );
    let c2_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "pkg.Child",
        "width: 20\n",
        &t.join("c2.binpb"),
    );
    let base_raw = write_binpb(
        &binary_proto,
        &[&ds],
        "pkg.Root",
        "sub { x: 5 }\n",
        &t.join("base_raw.binpb"),
    );
    let base_merged = write_binpb(
        &binary_proto,
        &[&ds],
        "pkg.Root",
        "sub { x: 5 }\nc1 { width: 10 }\nc2 { width: 20 }\n",
        &t.join("base_merged.binpb"),
    );
    let var_merged = write_binpb(
        &binary_proto,
        &[&ds],
        "pkg.Root",
        "big_map { key: \"k0\" value: 0 }\nsibling: 9\nsub { x: 5 }\nc1 { width: 10 }\nc2 { width: 20 }\n",
        &t.join("var_merged.binpb"),
    );

    let mut big_map = serde_json::Map::new();
    for i in 0..250 {
        big_map.insert(format!("k{i}"), serde_json::Value::from(i));
    }
    let inline_json = serde_json::json!({
        "big_map": big_map,
        "sibling": 9,
        "sub": {}
    })
    .to_string();

    let manifest = CollectManifest {
        root: "@@//pkg:var".into(),
        pdk: "pdkA".into(),
        nodes: vec![
            CollectNode {
                id: "@@//pkg:child".into(),
                block: "//pkg:child".into(),
                name: "child".into(),
                parameters_binary: c1_bin.to_string_lossy().into_owned(),
                parameters_type: "pkg.Child".into(),
                ..Default::default()
            },
            CollectNode {
                id: "@@ext+//pkg:child".into(),
                block: "//pkg:child".into(),
                name: "child".into(),
                parameters_binary: c2_bin.to_string_lossy().into_owned(),
                parameters_type: "pkg.Child".into(),
                ..Default::default()
            },
            CollectNode {
                id: "@@//pkg:base".into(),
                block: "//pkg:base".into(),
                name: "base".into(),
                parameters_binary: base_merged.to_string_lossy().into_owned(),
                parameters_type: "pkg.Root".into(),
                raw_parameters_binary: base_raw.to_string_lossy().into_owned(),
                raw_parameters_short: "pkg/base.txtpb".into(),
                children: vec![
                    CollectChildRef {
                        field: "c1".into(),
                        block: "@@//pkg:child".into(),
                        ..Default::default()
                    },
                    CollectChildRef {
                        field: "c2".into(),
                        block: "@@ext+//pkg:child".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            CollectNode {
                id: "@@//pkg:var".into(),
                block: "//pkg:var".into(),
                name: "var".into(),
                parameters_binary: var_merged.to_string_lossy().into_owned(),
                parameters_type: "pkg.Root".into(),
                raw_parameters_json: inline_json,
                variant_of: "@@//pkg:base".into(),
                children: vec![
                    CollectChildRef {
                        field: "c1".into(),
                        block: "@@//pkg:child".into(),
                        ..Default::default()
                    },
                    CollectChildRef {
                        field: "c2".into(),
                        block: "@@ext+//pkg:child".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![ds.to_string_lossy().into_owned()],
            proto_roots: vec![root.to_string_lossy().into_owned()],
            proto_files: vec!["pkg/p.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    let fields = by_name(&data.parameters.as_option().unwrap().fields);

    // Large inline map must not drop sibling provenance.
    assert_eq!(
        fields["sibling"]
            .origin
            .as_option()
            .unwrap()
            .kind
            .as_known(),
        Some(OriginKind::ORIGIN_VARIANT_BUILD)
    );
    // Empty inline `sub: {}` over inherited `sub { x: 5 }` retains inherited file origin.
    assert_eq!(
        fields["sub"].origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_FILE)
    );
    // Same-named child blocks across repositories disambiguate display target while keeping probe_block.
    let Some(field_view::Value::ChildBlock(c1)) = &fields["c1"].value else {
        panic!("expected ChildBlock c1");
    };
    let Some(field_view::Value::ChildBlock(c2)) = &fields["c2"].value else {
        panic!("expected ChildBlock c2");
    };
    assert_eq!(c1.target, "//pkg:child");
    assert_eq!(c2.target, "@@ext+//pkg:child");
    assert_eq!(c2.probe_block, "//pkg:child");
}

#[test]
fn isolates_conflicting_schemas_sharing_import_path_or_symbol() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("isolate");
    let t = tmp.path();

    let root_a = t.join("root_a");
    let root_b = t.join("root_b");
    std::fs::create_dir_all(&root_a).unwrap();
    std::fs::create_dir_all(&root_b).unwrap();
    std::fs::write(
        root_a.join("common.proto"),
        "syntax = \"proto3\";\npackage dup;\n// Param doc A.\nmessage Params { int32 a = 1; }\n",
    )
    .unwrap();
    std::fs::write(
        root_b.join("common.proto"),
        "syntax = \"proto3\";\npackage dup;\n// Req doc B.\nmessage Reqs { int32 b = 1; }\n",
    )
    .unwrap();
    let ds_a = t.join("a.binpb");
    let ds_b = t.join("b.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&root_a.to_string_lossy()],
        &["common.proto"],
        &ds_a,
        &[],
    );
    run_protoc_descriptor_set(
        &protoc,
        &[&root_b.to_string_lossy()],
        &["common.proto"],
        &ds_b,
        &[],
    );

    let p_bin = write_binpb(
        &binary_proto,
        &[&ds_a],
        "dup.Params",
        "a: 3\n",
        &t.join("p.binpb"),
    );
    let r_bin = write_binpb(
        &binary_proto,
        &[&ds_b],
        "dup.Reqs",
        "b: 5\n",
        &t.join("r.binpb"),
    );

    let schema_a = CollectSchema {
        descriptor_sets: vec![ds_a.to_string_lossy().into_owned()],
        proto_roots: vec![root_a.to_string_lossy().into_owned()],
        proto_files: vec!["common.proto".into()],
        ..Default::default()
    };
    let schema_b = CollectSchema {
        descriptor_sets: vec![ds_b.to_string_lossy().into_owned()],
        proto_roots: vec![root_b.to_string_lossy().into_owned()],
        proto_files: vec!["common.proto".into()],
        ..Default::default()
    };

    let manifest = CollectManifest {
        root: "//dup:blk".into(),
        pdk: "pdkA".into(),
        nodes: vec![CollectNode {
            block: "//dup:blk".into(),
            name: "blk".into(),
            parameters_binary: p_bin.to_string_lossy().into_owned(),
            parameters_type: "dup.Params".into(),
            requirements_binary: r_bin.to_string_lossy().into_owned(),
            requirements_type: "dup.Reqs".into(),
            ..Default::default()
        }],
        parameter_schemas: vec![schema_a.clone(), schema_b.clone()],
        requirement_schemas: vec![schema_a, schema_b],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    assert_eq!(data.parameters.as_option().unwrap().doc, "Param doc A.");
    assert_eq!(data.requirements.as_option().unwrap().doc, "Req doc B.");
}

#[test]
fn handles_oneof_restoration_and_proto3_implicit_presence_provenance() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("oneof_proto3");
    let t = tmp.path();

    let root = t.join("protos");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("p3.proto"),
        "syntax = \"proto3\";\npackage p3;\n\
         message Arm { int32 leaf = 1; }\n\
         message Msg {\n\
           int32 implicit_default = 1;\n\
           int32 explicit_zero = 2;\n\
           oneof kind {\n\
             Arm arm = 3;\n\
             int32 other = 4;\n\
           }\n\
         }\n",
    )
    .unwrap();
    let ds = t.join("p3.binpb");
    run_protoc_descriptor_set(&protoc, &[&root.to_string_lossy()], &["p3.proto"], &ds, &[]);

    let base_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "p3.Msg",
        "explicit_zero: 5\narm { leaf: 7 }\n",
        &t.join("base.binpb"),
    );
    let mid_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "p3.Msg",
        "explicit_zero: 5\nother: 1\n",
        &t.join("mid.binpb"),
    );
    let top_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "p3.Msg",
        "arm {}\n",
        &t.join("top.binpb"),
    );

    let manifest = CollectManifest {
        root: "//p3:top".into(),
        pdk: "pdkA".into(),
        nodes: vec![
            CollectNode {
                block: "//p3:base".into(),
                name: "base".into(),
                parameters_binary: base_bin.to_string_lossy().into_owned(),
                parameters_type: "p3.Msg".into(),
                raw_parameters_binary: base_bin.to_string_lossy().into_owned(),
                raw_parameters_short: "p3/base.txtpb".into(),
                ..Default::default()
            },
            CollectNode {
                block: "//p3:mid".into(),
                name: "mid".into(),
                parameters_binary: mid_bin.to_string_lossy().into_owned(),
                parameters_type: "p3.Msg".into(),
                raw_parameters_json: r#"{"other": 1}"#.into(),
                variant_of: "//p3:base".into(),
                ..Default::default()
            },
            CollectNode {
                block: "//p3:top".into(),
                name: "top".into(),
                parameters_binary: top_bin.to_string_lossy().into_owned(),
                parameters_type: "p3.Msg".into(),
                raw_parameters_json: r#"{"explicit_zero": 0, "arm": {}}"#.into(),
                variant_of: "//p3:mid".into(),
                ..Default::default()
            },
        ],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![ds.to_string_lossy().into_owned()],
            proto_roots: vec![root.to_string_lossy().into_owned()],
            proto_files: vec!["p3.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    let fields = by_name(&data.parameters.as_option().unwrap().fields);

    // Omitted proto3 implicit-presence scalar uses proto default provenance.
    let imp = fields["implicit_default"];
    assert!(!imp.is_set);
    assert!(imp.is_active);
    assert_eq!(
        imp.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_DEFAULT)
    );

    // Inline zero override on proto3 implicit-presence scalar keeps variant BUILD provenance.
    let ez = fields["explicit_zero"];
    assert!(!ez.is_set);
    assert!(ez.is_active);
    assert_eq!(
        ez.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_BUILD)
    );
    assert!(ez.diff.is_set());

    // Restoring empty `arm {}` after `mid` displaced `arm.leaf`: `arm.leaf`
    // has no diff against `mid` (which had no `arm`), so it must NOT inherit
    // a stale `cleared` origin from `mid`; it uses `ORIGIN_DEFAULT`.
    let Some(field_view::Value::NestedMessage(arm_nm)) = &fields["arm"].value else {
        panic!("expected NestedMessage for arm");
    };
    let leaf = by_name(&arm_nm.message.as_option().unwrap().fields)["leaf"];
    assert!(!leaf.diff.is_set());
    assert_eq!(
        leaf.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_DEFAULT)
    );
}

#[test]
fn variant_dict_empty_list_keeps_the_base_origin() {
    // A variant's dict reaches it as an overlay that `ledare_values` wrote,
    // over the variant's own file, of the fields that they set: `"weights":
    // []` and `"gains": {}` clear the file's and set nothing, so the block's
    // list and map stay, and so does their origin, the block's file, where
    // the variant's file states others too; the dict's other key is the
    // variant's.
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("overlay_empty_list");
    let t = tmp.path();

    let root = t.join("protos");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("ov.proto"),
        "edition = \"2023\";\npackage ov;\n\
         message Msg {\n\
           repeated int32 weights = 1;\n\
           int32 n = 2;\n\
           map<string, int32> gains = 3;\n\
         }\n",
    )
    .unwrap();
    let ds = t.join("ov.binpb");
    run_protoc_descriptor_set(&protoc, &[&root.to_string_lossy()], &["ov.proto"], &ds, &[]);

    let base_text = "weights: 1\nn: 1\ngains { key: \"a\" value: 1 }\n";
    let base_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ov.Msg",
        base_text,
        &t.join("base.binpb"),
    );
    // The variant's own file, which its dict merges over.
    let own_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ov.Msg",
        "weights: 2\ngains { key: \"b\" value: 2 }\n",
        &t.join("own.binpb"),
    );
    let variant_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ov.Msg",
        "weights: 1\nn: 3\ngains { key: \"a\" value: 1 }\n",
        &t.join("variant.binpb"),
    );

    for (case, own) in [
        ("without its own file", None),
        ("over its own file", Some(&own_bin)),
    ] {
        let manifest = CollectManifest {
            root: "//ov:variant".into(),
            pdk: "pdkA".into(),
            nodes: vec![
                CollectNode {
                    block: "//ov:base".into(),
                    name: "base".into(),
                    parameters_binary: base_bin.to_string_lossy().into_owned(),
                    parameters_type: "ov.Msg".into(),
                    raw_parameters_binary: base_bin.to_string_lossy().into_owned(),
                    raw_parameters_short: "ov/base.txtpb".into(),
                    ..Default::default()
                },
                CollectNode {
                    block: "//ov:variant".into(),
                    name: "variant".into(),
                    parameters_binary: variant_bin.to_string_lossy().into_owned(),
                    parameters_type: "ov.Msg".into(),
                    raw_parameters_binary: own
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    raw_parameters_short: own
                        .map(|_| String::from("ov/own.txtpb"))
                        .unwrap_or_default(),
                    raw_parameters_json: r#"{"weights": [], "gains": {}, "n": 3}"#.into(),
                    variant_of: "//ov:base".into(),
                    ..Default::default()
                },
            ],
            parameter_schemas: vec![CollectSchema {
                descriptor_sets: vec![ds.to_string_lossy().into_owned()],
                proto_roots: vec![root.to_string_lossy().into_owned()],
                proto_files: vec!["ov.proto".into()],
                ..Default::default()
            }],
            ..Default::default()
        };

        let data =
            build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
        let fields = by_name(&data.parameters.as_option().unwrap().fields);
        for name in ["weights", "gains"] {
            assert_eq!(
                fields[name].origin.as_option().unwrap().kind.as_known(),
                Some(OriginKind::ORIGIN_FILE),
                "{case}: {name} keeps the block's file's origin",
            );
        }
        assert_eq!(
            fields["n"].origin.as_option().unwrap().kind.as_known(),
            Some(OriginKind::ORIGIN_VARIANT_BUILD),
            "{case}",
        );
    }
}

#[test]
fn preserves_negative_zero_in_drawer_and_canonical_txtpb() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("neg_zero");
    let t = tmp.path();

    let root = t.join("protos");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("neg.proto"),
        "edition = \"2023\";\npackage neg;\n\
         message NegParams {\n\
           double double_field = 1;\n\
           float float_field = 2;\n\
         }\n",
    )
    .unwrap();
    let ds = t.join("neg.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&root.to_string_lossy()],
        &["neg.proto"],
        &ds,
        &[],
    );

    let bin = write_binpb(
        &binary_proto,
        &[&ds],
        "neg.NegParams",
        "double_field: -0\nfloat_field: -0\n",
        &t.join("neg_params.binpb"),
    );

    let manifest = CollectManifest {
        root: "//neg:blk".into(),
        pdk: "pdkA".into(),
        nodes: vec![CollectNode {
            block: "//neg:blk".into(),
            name: "blk".into(),
            parameters_binary: bin.to_string_lossy().into_owned(),
            parameters_type: "neg.NegParams".into(),
            ..Default::default()
        }],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![ds.to_string_lossy().into_owned()],
            proto_roots: vec![root.to_string_lossy().into_owned()],
            proto_files: vec!["neg.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    let fields = by_name(&data.parameters.as_option().unwrap().fields);
    assert_eq!(fields["double_field"].raw_text, "double_field: -0");
    assert_eq!(fields["float_field"].raw_text, "float_field: -0");
    let raw = data.parameters_raw.as_option().unwrap();
    assert!(
        raw.content.contains("double_field: -0\n"),
        "{}",
        raw.content
    );
    assert!(raw.content.contains("float_field: -0\n"), "{}", raw.content);
}

#[test]
fn handles_messageset_extensions_including_high_numbers_diffs_and_roundtrip() {
    let protoc = rlocation("PROTOC_BIN");
    let binary_proto = rlocation("BINARY_PROTO");
    let tmp = TestTempDir::new("messageset");
    let t = tmp.path();

    let root = t.join("protos");
    std::fs::create_dir_all(root.join("ms")).unwrap();
    std::fs::write(
        root.join("ms/set.proto"),
        "syntax = \"proto2\";\n\
         package ms;\n\
         message Holder {\n\
           option message_set_wire_format = true;\n\
           extensions 4 to max;\n\
         }\n\
         message LowPayload {\n\
           optional int32 code = 1;\n\
         }\n\
         extend Holder {\n\
           // Low-numbered file-level MessageSet extension.\n\
           optional LowPayload low_ext = 128;\n\
         }\n\
         // High-numbered MessageSet payload.\n\
         message HighPayload {\n\
           extend Holder {\n\
             // High-numbered nested MessageSet extension.\n\
             optional HighPayload message_set_extension = 600000000;\n\
           }\n\
           optional int32 count = 1;\n\
           optional Holder nested_holder = 2;\n\
         }\n\
         message RootParams {\n\
           optional int32 plain = 1;\n\
           optional Holder holder = 2;\n\
         }\n",
    )
    .unwrap();
    let ds = t.join("ms.binpb");
    run_protoc_descriptor_set(
        &protoc,
        &[&root.to_string_lossy()],
        &["ms/set.proto"],
        &ds,
        &[],
    );

    // 1. Ordinary field alone must succeed even when a 600000000 MessageSet
    // extension lives in the same descriptor set.
    let plain_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ms.RootParams",
        "plain: 7\n",
        &t.join("plain.binpb"),
    );
    let plain_manifest = CollectManifest {
        root: "//ms:plain".into(),
        pdk: "pdkA".into(),
        nodes: vec![CollectNode {
            block: "//ms:plain".into(),
            name: "plain".into(),
            parameters_binary: plain_bin.to_string_lossy().into_owned(),
            parameters_type: "ms.RootParams".into(),
            ..Default::default()
        }],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![ds.to_string_lossy().into_owned()],
            proto_roots: vec![root.to_string_lossy().into_owned()],
            proto_files: vec!["ms/set.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let plain_data =
        build_view_data(&plain_manifest, &[], Some(&protoc), &[], &[]).expect("plain with MS");
    let plain_fields = by_name(&plain_data.parameters.as_option().unwrap().fields);
    assert_eq!(plain_fields["plain"].raw_text, "plain: 7");

    // 2. Populated low (128), high (600000000), and nested MessageSet
    // extensions survive compilation -> collect_data with origins, docstrings,
    // variant diffs, and round-trippable canonical textproto.
    let base_txt = "\
plain: 1
holder {
  [ms.low_ext] { code: 10 }
  [ms.HighPayload] {
    count: 2
    nested_holder {
      [ms.low_ext] { code: 99 }
    }
  }
}
";
    let var_txt = "\
plain: 1
holder {
  [ms.HighPayload] {
    count: 5
    nested_holder {
      [ms.low_ext] { code: 100 }
    }
  }
}
";
    let var_raw_txt = "\
holder {
  [ms.HighPayload] {
    count: 5
    nested_holder {
      [ms.low_ext] { code: 100 }
    }
  }
}
";
    let base_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ms.RootParams",
        base_txt,
        &t.join("base.binpb"),
    );
    let var_raw_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ms.RootParams",
        var_raw_txt,
        &t.join("var_raw.binpb"),
    );
    let var_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ms.RootParams",
        var_txt,
        &t.join("var.binpb"),
    );

    let manifest = CollectManifest {
        root: "//ms:var".into(),
        pdk: "pdkA".into(),
        nodes: vec![
            CollectNode {
                block: "//ms:base".into(),
                name: "base".into(),
                parameters_binary: base_bin.to_string_lossy().into_owned(),
                parameters_type: "ms.RootParams".into(),
                raw_parameters_binary: base_bin.to_string_lossy().into_owned(),
                raw_parameters_short: "ms/base.txtpb".into(),
                ..Default::default()
            },
            CollectNode {
                block: "//ms:var".into(),
                name: "var".into(),
                parameters_binary: var_bin.to_string_lossy().into_owned(),
                parameters_type: "ms.RootParams".into(),
                raw_parameters_binary: var_raw_bin.to_string_lossy().into_owned(),
                raw_parameters_short: "ms/var.txtpb".into(),
                variant_of: "//ms:base".into(),
                ..Default::default()
            },
        ],
        parameter_schemas: vec![CollectSchema {
            descriptor_sets: vec![ds.to_string_lossy().into_owned()],
            proto_roots: vec![root.to_string_lossy().into_owned()],
            proto_files: vec!["ms/set.proto".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let data = build_view_data(&manifest, &[], Some(&protoc), &[], &[]).expect("build_view_data");
    let root_fields = by_name(&data.parameters.as_option().unwrap().fields);
    let holder = root_fields["holder"];
    assert!(holder.is_set);
    assert!(holder.diff.is_set());
    assert!(
        holder.raw_text.contains("[ms.HighPayload]"),
        "holder raw_text must not drop MessageSet extension: {}",
        holder.raw_text
    );
    let Some(field_view::Value::NestedMessage(holder_nm)) = &holder.value else {
        panic!("expected NestedMessage for holder");
    };
    let holder_fields = by_name(&holder_nm.message.as_option().unwrap().fields);

    // Cleared low-numbered extension (128) is shown as cleared with diff + doc.
    let low = holder_fields["[ms.low_ext]"];
    assert_eq!(low.number, 128);
    assert!(!low.is_set);
    assert!(low.is_active);
    assert!(low.value.is_none());
    assert!(
        low.doc
            .contains("Low-numbered file-level MessageSet extension")
    );
    let low_diff = low.diff.as_option().expect("low_ext diff");
    assert_eq!(low_diff.old_summary, "code: 10");
    assert_eq!(low_diff.new_summary, "(unset)");

    // Populated high-numbered extension (600000000) shows value, origin, doc, diff, and nested MessageSet.
    let high = holder_fields["[ms.HighPayload]"];
    assert_eq!(high.number, 600_000_000);
    assert!(high.is_set);
    assert!(
        high.doc
            .contains("High-numbered nested MessageSet extension")
    );
    assert_eq!(
        high.origin.as_option().unwrap().kind.as_known(),
        Some(OriginKind::ORIGIN_VARIANT_FILE)
    );
    assert!(high.diff.is_set());
    let Some(field_view::Value::NestedMessage(high_nm)) = &high.value else {
        panic!("expected NestedMessage for HighPayload");
    };
    let high_fields = by_name(&high_nm.message.as_option().unwrap().fields);
    assert_eq!(
        high_fields["count"].diff.as_option().unwrap().old_summary,
        "2"
    );
    assert_eq!(
        high_fields["count"].diff.as_option().unwrap().new_summary,
        "5"
    );
    let Some(field_view::Value::NestedMessage(nested_holder_nm)) =
        &high_fields["nested_holder"].value
    else {
        panic!("expected NestedMessage for nested_holder");
    };
    let nested_low = by_name(&nested_holder_nm.message.as_option().unwrap().fields)["[ms.low_ext]"];
    assert_eq!(nested_low.number, 128);
    assert!(nested_low.is_set);
    assert_eq!(nested_low.diff.as_option().unwrap().old_summary, "code: 99");
    assert_eq!(
        nested_low.diff.as_option().unwrap().new_summary,
        "code: 100"
    );

    // Canonical textproto retains the populated extensions and round-trips cleanly through binary_proto.
    let raw = data.parameters_raw.as_option().unwrap();
    assert!(
        raw.content.contains("[ms.HighPayload] {"),
        "canonical textproto dropped MessageSet extension:\n{}",
        raw.content
    );
    assert!(
        raw.content.contains("count: 5"),
        "canonical textproto missing payload field:\n{}",
        raw.content
    );
    assert!(
        raw.content.contains("[ms.low_ext] {"),
        "canonical textproto dropped nested MessageSet extension:\n{}",
        raw.content
    );
    let roundtrip_bin = write_binpb(
        &binary_proto,
        &[&ds],
        "ms.RootParams",
        &raw.content,
        &t.join("roundtrip.binpb"),
    );
    assert_eq!(
        std::fs::read(&roundtrip_bin).unwrap(),
        std::fs::read(&var_bin).unwrap(),
        "canonical textproto must round-trip back to identical binary proto bytes"
    );
}
