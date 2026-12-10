// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests and byte-for-byte deterministic serialization parity tests
//! against `//tools/proto:binary_proto`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::Message as _;
use buffa_descriptor::generated::descriptor::{FileDescriptorProto, FileDescriptorSet};
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage as _, ValueRef};
use runfiles::Runfiles;

use crate::{
    ChildInput, ParamKey, ParamValue, Schema, VariantInput, check_fields, check_quantities,
    cleared, encode_deterministic, exposed_fields, extract_lifetime, find_initialization_errors,
    merge_parameters, merge_requirements, outside_ranges, replaced, with_values,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn runfile(env_var: &str) -> PathBuf {
    let r = Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    runfiles::rlocation!(r, &rel).expect("resolve runfile")
}

fn test_descriptors_bytes() -> Vec<u8> {
    fs::read(runfile("TEST_DESCRIPTORS")).expect("read TEST_DESCRIPTORS")
}

fn test_schema() -> Schema {
    let bytes = test_descriptors_bytes();
    Schema::from_descriptor_sets(&[&bytes]).expect("build test schema")
}

fn temp_dir(tag: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ledare_params_test_{}_{}_{}",
        std::process::id(),
        tag,
        id
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Compiles `textproto` to deterministic `.binpb` bytes using `//tools/proto:binary_proto`.
fn compile_via_binary_proto(message: &str, textproto: &str, allow_extensions: bool) -> Vec<u8> {
    let dir = temp_dir("binpb");
    let src = dir.join("in.txtpb");
    let out = dir.join("out.binpb");
    fs::write(&src, textproto).expect("write txtpb");

    let mut cmd = Command::new(runfile("BINARY_PROTO"));
    cmd.arg(format!("--message={message}"))
        .arg("--source=test.txtpb")
        .arg(format!(
            "--descriptor_set={}",
            runfile("TEST_DESCRIPTORS").display()
        ))
        .arg("--allow_partial");
    if allow_extensions {
        cmd.arg("--allow_extensions");
    }
    cmd.arg(&src).arg(&out);

    let output = cmd.output().expect("run binary_proto");
    assert!(
        output.status.success(),
        "binary_proto failed on {message}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(&out).expect("read binary_proto output");
    let _ = fs::remove_dir_all(&dir);
    bytes
}

fn decode_text(schema: &Schema, message: &str, textproto: &str) -> DynamicMessage {
    let bytes = compile_via_binary_proto(message, textproto, true);
    schema
        .decode_message(message, &bytes)
        .expect("decode compiled textproto")
}

fn json_val(s: &str) -> ParamValue {
    ParamValue::from_json_str(s).expect("parse JSON")
}

#[test]
fn descriptor_dedup_and_conflict_rejection() {
    let bytes = test_descriptors_bytes();
    // Same descriptor set twice deduplicates cleanly.
    let schema = Schema::from_descriptor_sets(&[&bytes, &bytes]).expect("dedup identical sets");
    assert!(
        schema
            .message_index("ledare.parameters_test.Parameters")
            .is_ok()
    );

    // Conflicting file definition for the same name is refused.
    let fds1 = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("dup.proto".to_owned()),
            package: Some("pkg".to_owned()),
            syntax: Some("proto3".to_owned()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let fds2 = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("dup.proto".to_owned()),
            package: Some("other".to_owned()),
            syntax: Some("proto3".to_owned()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let b1 = fds1.encode_to_vec();
    let b2 = fds2.encode_to_vec();
    let err = Schema::from_descriptor_sets(&[&b1, &b2]).unwrap_err();
    assert!(
        err.0.contains("dup.proto") && err.0.contains("differently"),
        "unexpected error: {err}"
    );
}

#[test]
fn required_fields_and_bounds_and_quantities() {
    let schema = test_schema();

    // Missing required field on MosfetSize.
    let partial = decode_text(&schema, "ledare.MosfetSize", "w { um: 2 }");
    let err = check_fields(&schema, &partial, "x.txtpb").unwrap_err();
    assert_eq!(err.0, "x.txtpb: required fields are not set: l");

    // Bounds: unset default valid vs invalid, nested/repeated, NaN, oneof, unsupported field.
    let ok_ranged = decode_text(&schema, "ledare.parameters_test.Ranged", "");
    check_fields(&schema, &ok_ranged, "r").expect("default units=2 is >= 1");

    let bad_unset = decode_text(&schema, "ledare.parameters_test.Unset", "");
    let err = check_fields(&schema, &bad_unset, "u").unwrap_err();
    assert_eq!(err.0, "u: legs is 0 (not set), but must be at least 1");

    let bad_nested = decode_text(
        &schema,
        "ledare.parameters_test.Ranged",
        "weights: [0, -1] count { n: 9 } counts { n: 2 } counts { n: 0 }",
    );
    let violations = outside_ranges(&schema, &bad_nested).expect("outside_ranges");
    assert_eq!(
        violations.join("; "),
        "weights[1] is -1, but must be at least 0; count.n is 9, but must be at most 8; counts[1].n is 0, but must be at least 1"
    );

    let nan_ranged = decode_text(&schema, "ledare.parameters_test.Ranged", "fraction: nan");
    let violations = outside_ranges(&schema, &nan_ranged).expect("outside_ranges nan");
    assert!(
        violations[0].contains("fraction is nan, but must be at least 0"),
        "got {violations:?}"
    );

    let ok_either = decode_text(&schema, "ledare.parameters_test.Either", "w { um: 2 }");
    assert!(outside_ranges(&schema, &ok_either).unwrap().is_empty());

    let bad_floating = decode_text(&schema, "ledare.parameters_test.Floating", "f: 0.1");
    let err = outside_ranges(&schema, &bad_floating).unwrap_err();
    assert!(err.0.contains("bound integer and double fields only"));

    // Undeclared dimension fails even on empty message, without source prefix.
    let empty_undeclared = schema
        .empty_message("ledare.quantity_test.Undeclared")
        .unwrap();
    let err = check_quantities(&schema, &empty_undeclared, "src", false).unwrap_err();
    assert!(
        err.0.starts_with(
            "ledare.quantity_test.Undeclared.load: a Quantity field states its dimension"
        ),
        "got: {err}"
    );

    // A dimension that the registry doesn't read rejected; a level is one.
    let empty_unread = schema
        .empty_message("ledare.quantity_test.UnreadDimension")
        .unwrap();
    let err = check_quantities(&schema, &empty_unread, "src", false).unwrap_err();
    assert!(
        err.0
            .starts_with("ledare.quantity_test.UnreadDimension.power: unit \"milliwatt\":"),
        "got: {err}"
    );
    let empty_level = schema
        .empty_message("ledare.quantity_test.LevelResult")
        .unwrap();
    check_quantities(&schema, &empty_level, "src", false).expect("a level is a dimension");

    // Quantity extension checked.
    let bad_ext = decode_text(
        &schema,
        "ledare.parameters_test.Quantities",
        "[ledare.parameters_test.capacitance] { value: 1 }",
    );
    let err = check_quantities(&schema, &bad_ext, "s", false).unwrap_err();
    assert_eq!(
        err.0,
        "s: [ledare.parameters_test.capacitance] is a quantity without its unit"
    );
    let err_override = check_quantities(&schema, &bad_ext, "s", true).unwrap_err();
    assert!(
        err_override
            .0
            .starts_with("s: [ledare.parameters_test.capacitance] is overridden without its unit")
    );
}

/// A field's dimension states its kind, and a quantity of another kind is
/// refused wherever it is read: a file, a BUILD file's dict (and a sweep's
/// variant or axis, which merge as one), and a variant's or a sweep's
/// snippet; within its kind a file chooses its unit.
#[test]
fn a_quantity_of_another_kind_is_refused_where_it_is_read() {
    let schema = test_schema();
    let message = "ledare.quantity_test.Kinds";
    let taken = decode_text(
        &schema,
        message,
        r#"
        gain { value: 100 unit: "mV/V" }
        loss { value: 3 unit: "dB" }
        power { value: -30 unit: "dBW" }
        noise { value: -144 unit: "dBm/kHz" }
        drift { value: 0.01 unit: "dB/mK" }
        "#,
    );
    check_quantities(&schema, &taken, "use.txtpb", false).expect("each of its field's kind");
    let empty = schema.empty_message(message).unwrap();
    for (field, unit, expected) in [
        (
            "gain",
            "dB",
            "gain: \"dB\" is no unit of dimension \"V/V\": a field of \"V/V\" takes linear \
             units, and \"dB\" is a ratio in dB",
        ),
        (
            "loss",
            "V/V",
            "loss: \"V/V\" is no unit of dimension \"dB\": a field of \"dB\" takes dB alone, and \
             \"V/V\" is a linear unit",
        ),
        (
            "power",
            "mW",
            "power: \"mW\" is no unit of dimension \"dBm\": a field of \"dBm\" takes levels, and \
             \"mW\" is a linear unit",
        ),
        (
            "noise",
            "W/Hz",
            "noise: \"W/Hz\" is no unit of dimension \"dBm/Hz\": a field of \"dBm/Hz\" takes \
             compound units with a logarithmic part, and \"W/Hz\" is a linear unit",
        ),
        (
            "drift",
            "1/K",
            "drift: \"1/K\" is no unit of dimension \"dB/K\": a field of \"dB/K\" takes compound \
             units with a logarithmic part, and \"1/K\" is a linear unit",
        ),
    ] {
        let text = format!("{field} {{ value: 1 unit: \"{unit}\" }}");
        // A file, as a block's or a variant's .txtpb is read.
        let file = decode_text(&schema, message, &text);
        let err = check_quantities(&schema, &file, "use.txtpb", false).unwrap_err();
        assert_eq!(err.0, format!("use.txtpb: {expected}"));
        // A snippet, a variant's file or a sweep's, merged over a base.
        let err = replaced(&schema, &empty, &file, "snippet").unwrap_err();
        assert_eq!(err.0, format!("snippet: {expected}"));
        // A BUILD file's dict, as a .bzl macro passes a requirement and
        // as a sweep's variant and axes set fields.
        let values = json_val(&format!(
            r#"{{"{field}": {{"value": 1, "unit": "{unit}"}}}}"#
        ));
        let err = with_values(&schema, &empty, &values, "BUILD.bazel").unwrap_err();
        assert_eq!(err.0, format!("BUILD.bazel: {expected}"));
    }
}

#[test]
fn strict_with_values_and_merges() {
    let schema = test_schema();
    let base = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"
        input { w { um: 2 } fingers: 2 }
        tail { w { um: 1 } }
        input_pair: PLAIN
        pins { port: "a" } pins { port: "b" }
        weights: 1 weights: 2
        gains { key: "a" value: 1 } gains { key: "b" value: 2 }
        "#,
    );

    // Merge nested submessage field-by-field, switching oneof arm.
    let m = with_values(
        &schema,
        &base,
        &json_val(r#"{"input": {"w": {"nm": 300}}, "gains": {}, "pins": []}"#),
        "src",
    )
    .expect("with_values");
    check_fields(&schema, &m, "src").expect("valid merged");

    // Reject camelCase JSON field name.
    let err =
        with_values(&schema, &base, &json_val(r#"{"inputPair": "QUAD"}"#), "src").unwrap_err();
    assert!(err.0.contains("inputPair") && err.0.contains("has no field"));

    // Reject two arms of the same oneof.
    let err = with_values(
        &schema,
        &base,
        &json_val(r#"{"input": {"w": {"um": 1, "nm": 300}}}"#),
        "//a:b on sky130A, parameters",
    )
    .unwrap_err();
    assert!(
        err.0.contains("oneof") && err.0.contains("input.w"),
        "got: {err}"
    );

    // Reject out-of-range BigInt for int32.
    let big = ParamValue::Map(vec![(
        ParamKey::Str("input".to_owned()),
        ParamValue::Map(vec![(
            ParamKey::Str("fingers".to_owned()),
            ParamValue::BigInt("1000000000000000000000000000000000000000".to_owned()),
        )]),
    )]);
    let err = with_values(&schema, &base, &big, "src").unwrap_err();
    assert!(err.0.contains("input.fingers") && err.0.contains("out of range"));

    // Reject bytes and google.protobuf.Any.
    let err = with_values(&schema, &base, &json_val(r#"{"blob": "eA=="}"#), "src").unwrap_err();
    assert!(err.0.contains("blob: bytes, which a dict doesn't set"));

    let empty_opt = schema.empty_message("google.protobuf.Option").unwrap();
    let err = with_values(&schema, &empty_opt, &json_val(r#"{"value": {}}"#), "s").unwrap_err();
    assert!(
        err.0
            .starts_with("s: value: a google.protobuf.Any, which a dict doesn't set")
    );
}

#[test]
fn cleared_and_exposed_and_variant_and_children() {
    let schema = test_schema();
    let base = decode_text(
        &schema,
        "ledare.parameters_test.ExposedOneof",
        r#"area { value: 2 unit: "m^2" }"#,
    );
    let after = cleared(&schema, &base, &["area"], "s").unwrap();
    let area_fd = after.message_descriptor().field_by_name("area").unwrap();
    assert!(!after.has(area_fd));

    let err = cleared(&schema, &base, &["area.unit"], "s").unwrap_err();
    assert!(err.0.contains("area is a quantity, which is cleared whole"));

    assert_eq!(
        exposed_fields(&schema, "ledare.parameters_test.Parameters").unwrap(),
        vec!["tail".to_owned(), "input_pair".to_owned()]
    );
    let err = exposed_fields(&schema, "ledare.parameters_test.MixedOneof").unwrap_err();
    assert!(err.0.contains("exposed unalike"));

    // Variant + child merge (including cross-package exposure on extensions).
    let base_params = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"input { w { um: 2 } } tail { w { um: 1 } }"#,
    );
    let child_size = decode_text(&schema, "ledare.parameters_test.Size", r#"w { um: 3 }"#);
    let own_ok = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"tail { w { um: 4 } } [ledare.parameters_test.widened]: 5"#,
    );
    let v = VariantInput {
        block: "//a:b",
        base_path: "base.txtpb",
        base_msg: &base_params,
        exposed_by: Some("//a:b"),
    };
    let children = [ChildInput {
        field: "input",
        target: "//c:in",
        reference: None,
        message_type: "ledare.parameters_test.Size",
        message: &child_size,
    }];
    let merged = merge_parameters(
        &schema,
        "ledare.parameters_test.Parameters",
        Some(&own_ok),
        Some("var.txtpb"),
        None,
        "//v:v",
        &children,
        Some(&v),
    )
    .expect("valid variant with exposed field and extension");
    let ext_fd = schema
        .pool()
        .extension_for(merged.message_index(), 101)
        .unwrap()
        .field();
    assert!(matches!(merged.get(ext_fd), ValueRef::I32(5)));

    // Unexposed extension `[ledare.parameters_test.tail]` refused cross-package.
    let own_bad_ext = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"[ledare.parameters_test.tail]: 7"#,
    );
    let err = merge_parameters(
        &schema,
        "ledare.parameters_test.Parameters",
        Some(&own_bad_ext),
        Some("var.txtpb"),
        None,
        "//v:v",
        &children,
        Some(&v),
    )
    .unwrap_err();
    assert!(
        err.0.contains("[ledare.parameters_test.tail]") && err.0.contains("doesn't expose it"),
        "got: {err}"
    );
}

#[test]
fn requirements_and_lifetime_validation() {
    let schema = test_schema();
    let base = decode_text(
        &schema,
        "ledare.requirements_test.Requirements",
        r#"load { value: 1 unit: "pF" } max_area { value: 10 unit: "um^2" }"#,
    );
    let changes = decode_text(
        &schema,
        "ledare.requirements_test.Requirements",
        r#"load { value: 2 unit: "pF" }"#,
    );
    let merged = merge_requirements(
        &schema,
        "ledare.requirements_test.Requirements",
        Some(&changes),
        "var.txtpb",
        Some(&json_val(r#"{"factor": 3}"#)),
        "var, requirements",
        Some((&base, Some("base.txtpb"))),
    )
    .expect("merge_requirements");
    check_fields(&schema, &merged, "final").expect("valid merged requirements");

    let use_msg = decode_text(
        &schema,
        "ledare.requirements_test.Use",
        r#"lifetime { temperature { value: 85 unit: "degC" } supply_scales: [0.9, 1.1] }"#,
    );
    let lt_bytes = extract_lifetime(&schema, &use_msg, "//a:b", "pdk").expect("extract_lifetime");
    assert!(!lt_bytes.is_empty());

    let dup_scale = decode_text(
        &schema,
        "ledare.requirements_test.Use",
        r#"lifetime { temperature { value: 85 unit: "degC" } supply_scales: [1.0, 1.0] }"#,
    );
    let err = extract_lifetime(&schema, &dup_scale, "//a:b", "pdk").unwrap_err();
    assert!(
        err.0.contains("states 1 twice: each supply once"),
        "got: {err}"
    );

    let bare = schema
        .empty_message("ledare.requirements_test.Bare")
        .unwrap();
    let err = extract_lifetime(&schema, &bare, "//a:b", "pdk").unwrap_err();
    assert!(err.0.contains("have no field of type ledare.Lifetime"));
    // The exceptions file refuses a voltages entry in unchecked, which
    // follows electromigration's opt-out, so the advice names
    // electromigration alone, in the exceptions file's syntax.
    assert!(
        err.0
            .contains(r#"unchecked { check: "electromigration" why: "<why>" }"#),
        "got: {err}"
    );
    assert!(!err.0.contains("voltages"), "got: {err}");
}

#[test]
fn byte_for_byte_parity_with_binary_proto() {
    let schema = test_schema();

    let cases: &[(&str, &str)] = &[
        (
            "ledare.parameters_test.Parameters",
            r#"
            input { w { um: 2.5 } fingers: 4 }
            tail { w { nm: 350 } fingers: 0 }
            input_pair: QUAD
            pins { port: "in_p" at { nm: -560 } }
            pins { port: "in_n" }
            weights: [0, 3, 1, 2]
            dummies: true
            ratio: 1.25
            name: "ota"
            gains { key: "z" value: 3.0 }
            gains { key: "" value: 0.0 }
            gains { key: "a" value: -1.5 }
            gains { key: "m" value: 2.0 }
            blob: "\x00\x01\xff"
            [ledare.parameters_test.widened]: 9
            [ledare.parameters_test.tail]: -4
            "#,
        ),
        (
            "ledare.parameters_test.Quantities",
            r#"
            area { value: 12.5 unit: "um^2" }
            areas { key: "b" value { value: 2 unit: "um^2" } }
            areas { key: "" value { value: 0 unit: "m^2" } }
            areas { key: "a" value { value: 1 unit: "mm^2" } }
            lifetime {
              temperature { value: 125 unit: "degC" }
              supply_scales: [0.9, 1.0, 1.1]
            }
            count: 7
            [ledare.parameters_test.capacitance] { value: 5 unit: "pF" }
            "#,
        ),
        (
            "ledare.params_test.MessageSetHolder",
            r#"
            [ledare.params_test.LargeIdItem.ext] { gain: 2.5 values: [3, 1, 2] }
            [ledare.params_test.SmallItem.ext] {
              count: 4
              label: "hi"
              cap { value: 10 unit: "fF" }
            }
            "#,
        ),
    ];

    for &(message, textproto) in cases {
        let expected = compile_via_binary_proto(message, textproto, true);
        let decoded = schema
            .decode_message(message, &expected)
            .unwrap_or_else(|e| panic!("decode {message}: {e}"));
        let actual = encode_deterministic(&schema, &decoded)
            .unwrap_or_else(|e| panic!("encode_deterministic {message}: {e}"));
        assert_eq!(
            actual, expected,
            "byte-for-byte mismatch for {message} vs binary_proto"
        );
    }

    // Also verify `replaced` + `with_values` output matches `binary_proto` on the
    // equivalent merged textproto byte-for-byte.
    let base = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"
        input { w { um: 2 } fingers: 2 }
        tail { w { um: 1 } }
        gains { key: "x" value: 9 }
        "#,
    );
    let patch = decode_text(
        &schema,
        "ledare.parameters_test.Parameters",
        r#"tail { fingers: 3 } [ledare.parameters_test.widened]: 11"#,
    );
    let after_replace = replaced(&schema, &base, &patch, "patch").unwrap();
    let after_values = with_values(
        &schema,
        &after_replace,
        &json_val(r#"{"gains": {"b": 2, "a": 1}, "input": {"w": {"nm": 500}}}"#),
        "values",
    )
    .unwrap();
    let merged_bytes = encode_deterministic(&schema, &after_values).unwrap();
    let expected_merged = compile_via_binary_proto(
        "ledare.parameters_test.Parameters",
        r#"
        input { w { nm: 500 } fingers: 2 }
        tail { w { um: 1 } fingers: 3 }
        gains { key: "a" value: 1 }
        gains { key: "b" value: 2 }
        [ledare.parameters_test.widened]: 11
        "#,
        true,
    );
    assert_eq!(merged_bytes, expected_merged);

    // Also verify MessageSet `replaced` merges items and preserves parity.
    let ms_base = decode_text(
        &schema,
        "ledare.params_test.MessageSetHolder",
        r#"[ledare.params_test.SmallItem.ext] { count: 1 label: "old" cap { value: 1 unit: "pF" } }"#,
    );
    let ms_changes = decode_text(
        &schema,
        "ledare.params_test.MessageSetHolder",
        r#"
        [ledare.params_test.LargeIdItem.ext] { gain: 4.0 }
        [ledare.params_test.SmallItem.ext] { count: 2 cap { value: 2 unit: "fF" } }
        "#,
    );
    let ms_merged = replaced(&schema, &ms_base, &ms_changes, "ms").unwrap();
    let ms_bytes = encode_deterministic(&schema, &ms_merged).unwrap();
    let expected_ms = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"
        [ledare.params_test.SmallItem.ext] { count: 2 label: "old" cap { value: 2 unit: "fF" } }
        [ledare.params_test.LargeIdItem.ext] { gain: 4.0 }
        "#,
        true,
    );
    assert_eq!(ms_bytes, expected_ms);
}

fn raw_messageset_item(type_id: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    buffa::encoding::Tag::new(1, buffa::encoding::WireType::StartGroup).encode(&mut out);
    buffa::encoding::Tag::new(2, buffa::encoding::WireType::Varint).encode(&mut out);
    buffa::encoding::encode_varint(u64::from(type_id), &mut out);
    buffa::encoding::Tag::new(3, buffa::encoding::WireType::LengthDelimited).encode(&mut out);
    buffa::encoding::encode_varint(payload.len() as u64, &mut out);
    out.extend_from_slice(payload);
    buffa::encoding::Tag::new(1, buffa::encoding::WireType::EndGroup).encode(&mut out);
    out
}

#[test]
fn json_exact_float_roundtrip_and_bigint_tokens() {
    let schema = test_schema();
    // 0.20609823213950174 must round-trip bit-for-bit without 1-ULP drift.
    let parsed = ParamValue::from_json_str("0.20609823213950174").unwrap();
    match parsed {
        ParamValue::Float(v) => assert_eq!(v.to_bits(), 0.206_098_232_139_501_74_f64.to_bits()),
        other => panic!("expected Float, got {other:?}"),
    }

    let empty = schema
        .empty_message("ledare.params_test.ReviewCases")
        .unwrap();
    let merged = with_values(
        &schema,
        &empty,
        &json_val(r#"{"exact_bound": 0.20609823213950174}"#),
        "src",
    )
    .expect("exact bound float accepted");
    check_fields(&schema, &merged, "src").expect("exact value right on at_most passes");

    // Integer token > u64::MAX must stay integer (not rounded to float) and be
    // rejected as out of range for uint64.
    assert_eq!(
        ParamValue::from_json_str("18446744073709551616").unwrap(),
        ParamValue::Int(18_446_744_073_709_551_616)
    );
    assert_eq!(
        ParamValue::from_json_str("1000000000000000000000000000000000000000").unwrap(),
        ParamValue::BigInt("1000000000000000000000000000000000000000".to_owned())
    );
    let err = with_values(
        &schema,
        &empty,
        &json_val(r#"{"big_u": 18446744073709551616}"#),
        "src",
    )
    .unwrap_err();
    assert!(
        err.0.contains("out of range for uint64"),
        "unexpected error: {err}"
    );
    let err = with_values(
        &schema,
        &empty,
        &json_val(r#"{"big_u": 1000000000000000000000000000000000000000}"#),
        "src",
    )
    .unwrap_err();
    assert!(
        err.0.contains("out of range for uint64"),
        "unexpected error: {err}"
    );

    // JSON escapes, surrogate pairs, and invalid inputs.
    assert_eq!(
        ParamValue::from_json_str(r#""a\nb\uD83D\uDE00""#).unwrap(),
        ParamValue::Str("a\nb\u{1F600}".to_owned())
    );
    assert!(ParamValue::from_json_str(r#""\uD800""#).is_err());
    assert!(ParamValue::from_json_str("01").is_err());
    assert!(ParamValue::from_json_str("[1,]").is_err());
    assert!(ParamValue::from_json_str("1 2").is_err());
}

#[test]
fn unknown_messageset_items_preserve_order_and_multiplicity() {
    let schema = test_schema();
    let mut raw_unknown_only = Vec::new();
    raw_unknown_only.extend_from_slice(&raw_messageset_item(200, &[0x08, 0x01]));
    raw_unknown_only.extend_from_slice(&raw_messageset_item(150, &[0x08, 0x02]));
    raw_unknown_only.extend_from_slice(&raw_messageset_item(200, &[0x08, 0x03]));

    let decoded = schema
        .decode_message("ledare.params_test.MessageSetHolder", &raw_unknown_only)
        .unwrap();
    let reencoded = encode_deterministic(&schema, &decoded).unwrap();
    assert_eq!(
        reencoded, raw_unknown_only,
        "unknown MessageSet items must preserve original order (200, 150, 200) and multiplicity"
    );

    // Mixed known and unknown items: known extensions emitted first in ascending
    // type_id order (100, 536870912), followed by unknown items in original order
    // (200, 150, 200).
    let known_small = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"[ledare.params_test.SmallItem.ext] { count: 7 }"#,
        true,
    );
    let known_large = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"[ledare.params_test.LargeIdItem.ext] { gain: 1.5 }"#,
        true,
    );
    let mut interleaved = Vec::new();
    interleaved.extend_from_slice(&raw_messageset_item(200, &[0x08, 0x01]));
    interleaved.extend_from_slice(&known_large);
    interleaved.extend_from_slice(&raw_messageset_item(150, &[0x08, 0x02]));
    interleaved.extend_from_slice(&known_small);
    interleaved.extend_from_slice(&raw_messageset_item(200, &[0x08, 0x03]));

    let decoded_mixed = schema
        .decode_message("ledare.params_test.MessageSetHolder", &interleaved)
        .unwrap();
    let encoded_mixed = encode_deterministic(&schema, &decoded_mixed).unwrap();

    let mut expected_mixed = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"
        [ledare.params_test.SmallItem.ext] { count: 7 }
        [ledare.params_test.LargeIdItem.ext] { gain: 1.5 }
        "#,
        true,
    );
    expected_mixed.extend_from_slice(&raw_unknown_only);
    assert_eq!(encoded_mixed, expected_mixed);

    // `replaced` must also preserve unknown MessageSet items' order and multiplicity.
    let patch = decode_text(
        &schema,
        "ledare.params_test.MessageSetHolder",
        r#"[ledare.params_test.SmallItem.ext] { label: "updated" }"#,
    );
    let merged = replaced(&schema, &decoded_mixed, &patch, "patch").unwrap();
    let encoded_merged = encode_deterministic(&schema, &merged).unwrap();
    let mut expected_after_replace = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"
        [ledare.params_test.SmallItem.ext] { count: 7 label: "updated" }
        [ledare.params_test.LargeIdItem.ext] { gain: 1.5 }
        "#,
        true,
    );
    expected_after_replace.extend_from_slice(&raw_unknown_only);
    assert_eq!(encoded_merged, expected_after_replace);
}

#[test]
fn map_key_conversions_aliasing_and_float32_bounds() {
    let schema = test_schema();
    let empty = schema
        .empty_message("ledare.params_test.ReviewCases")
        .unwrap();

    // 1. `"1e1"` accepted as int32 map key `10`; `"1.5"` and `" 1"` rejected.
    let m = with_values(
        &schema,
        &empty,
        &json_val(r#"{"by_int": {"1e1": {"a": 42}}}"#),
        "s",
    )
    .expect("1e1 parses as integer key 10");
    let expected = compile_via_binary_proto(
        "ledare.params_test.ReviewCases",
        r#"by_int { key: 10 value { a: 42 } }"#,
        true,
    );
    assert_eq!(encode_deterministic(&schema, &m).unwrap(), expected);

    assert!(
        with_values(
            &schema,
            &empty,
            &json_val(r#"{"by_int": {"1.5": {"a": 1}}}"#),
            "s"
        )
        .is_err()
    );
    assert!(
        with_values(
            &schema,
            &empty,
            &json_val(r#"{"by_int": {" 1": {"a": 1}}}"#),
            "s"
        )
        .is_err()
    );

    // 2. Aliased keys `"1"` and `"01"` merge into the same message entry.
    let aliased = with_values(
        &schema,
        &empty,
        &json_val(r#"{"by_int": {"1": {"a": 1}, "01": {"b": 2}}}"#),
        "s",
    )
    .expect("aliased int keys merge");
    let expected_aliased = compile_via_binary_proto(
        "ledare.params_test.ReviewCases",
        r#"by_int { key: 1 value { a: 1 b: 2 } }"#,
        true,
    );
    assert_eq!(
        encode_deterministic(&schema, &aliased).unwrap(),
        expected_aliased
    );

    // 3. Bool map keys accept `"true"`/`"false"` and reject Python `Bool(true)`.
    let ok_bool = with_values(
        &schema,
        &empty,
        &json_val(r#"{"by_bool": {"true": 1, "false": 2}}"#),
        "s",
    )
    .expect("string true/false bool map keys accepted");
    let expected_bool = compile_via_binary_proto(
        "ledare.params_test.ReviewCases",
        r#"by_bool { key: false value: 2 } by_bool { key: true value: 1 }"#,
        true,
    );
    assert_eq!(
        encode_deterministic(&schema, &ok_bool).unwrap(),
        expected_bool
    );

    let py_bool_key = ParamValue::Map(vec![(
        ParamKey::Str("by_bool".to_owned()),
        ParamValue::Map(vec![(ParamKey::Bool(true), ParamValue::Int(1))]),
    )]);
    assert!(
        with_values(&schema, &empty, &py_bool_key, "s").is_err(),
        "Python Bool key must be rejected on bool map"
    );

    // 4. Float32 rejects values strictly outside [-f32::MAX, f32::MAX] BEFORE narrowing.
    let err_hi = with_values(
        &schema,
        &empty,
        &json_val(r#"{"f32": 3.402823466385289e38}"#),
        "s",
    )
    .unwrap_err();
    assert!(err_hi.0.contains("Float value too large"), "got: {err_hi}");
    let err_lo = with_values(
        &schema,
        &empty,
        &json_val(r#"{"f32": -3.402823466385289e38}"#),
        "s",
    )
    .unwrap_err();
    assert!(err_lo.0.contains("Float value too small"), "got: {err_lo}");
    // Exact f32::MAX and -f32::MAX are accepted.
    with_values(
        &schema,
        &empty,
        &json_val(r#"{"f32": 3.4028234663852886e38}"#),
        "s",
    )
    .expect("exact f32::MAX accepted");
    with_values(
        &schema,
        &empty,
        &json_val(r#"{"f32": -3.4028234663852886e38}"#),
        "s",
    )
    .expect("exact -f32::MAX accepted");
}

#[test]
fn find_initialization_errors_formats_map_keys_and_extensions() {
    let schema = test_schema();
    let msg = decode_text(
        &schema,
        "ledare.params_test.ReviewCases",
        r#"
        by_str_req { key: "a" value {} }
        by_str_req { key: "q\"uote" value {} }
        by_int_req { key: 1 value {} }
        by_bool_req { key: true value {} }
        [ledare.params_test.ext_req] {}
        late_declared {}
        "#,
    );
    let errors = find_initialization_errors(&schema, &msg).unwrap();
    assert_eq!(
        errors,
        vec![
            r#"by_str_req["a"].y"#.to_owned(),
            r#"by_str_req["q\"uote"].y"#.to_owned(),
            "by_int_req[1].y".to_owned(),
            "by_bool_req[true].y".to_owned(),
            "late_declared.y".to_owned(),
            "ext_req.y".to_owned(),
        ]
    );
}

#[test]
fn malformed_unicode_json_escape_errors_without_panicking() {
    for bad in [
        r#"{"a":"\uéa"}"#,
        r#"{"a":"\u😀"}"#,
        r#"{"a":"\u00é"}"#,
        r#"{"a":"\u12"}"#,
    ] {
        let err = ParamValue::from_json_str(bad).unwrap_err();
        assert!(
            err.0.contains("escape"),
            "expected escape error for {bad:?}, got: {err}"
        );
    }
}

#[test]
fn messageset_group_without_payload_leaves_extension_absent() {
    use buffa::encoding::{Tag, WireType, encode_varint};
    let schema = test_schema();

    // Group { 2: 100 } with NO field 3 (`message` payload): extension 100 must
    // stay absent (unlike an explicit zero-length field 3 `\x1a\x00`).
    let mut no_payload = Vec::new();
    Tag::new(1, WireType::StartGroup).encode(&mut no_payload);
    Tag::new(2, WireType::Varint).encode(&mut no_payload);
    encode_varint(100, &mut no_payload);
    Tag::new(1, WireType::EndGroup).encode(&mut no_payload);

    let absent_msg = schema
        .decode_message("ledare.params_test.MessageSetHolder", &no_payload)
        .unwrap();
    assert!(
        schema
            .decode_messageset_extensions(&absent_msg)
            .unwrap()
            .is_empty(),
        "known type_id without field 3 must leave extension absent"
    );
    assert!(
        encode_deterministic(&schema, &absent_msg)
            .unwrap()
            .is_empty(),
        "re-encoding a payloadless MessageSet item must not invent extension presence"
    );

    // Explicit zero-length field 3 marks extension 100 present as empty message.
    let explicit_empty = raw_messageset_item(100, &[]);
    let present_msg = schema
        .decode_message("ledare.params_test.MessageSetHolder", &explicit_empty)
        .unwrap();
    assert_eq!(
        schema
            .decode_messageset_extensions(&present_msg)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        encode_deterministic(&schema, &present_msg).unwrap(),
        explicit_empty
    );

    // Varint `type_id` wider than 32 bits truncates to low 32 bits (`0x1_0000_0064` -> `100`),
    // matching C++ protobuf and upb (`0b 10 e4 80 80 80 10 1a 02 08 07 0c`).
    let wide_type_id: &[u8] = &[
        0x0b, 0x10, 0xe4, 0x80, 0x80, 0x80, 0x10, 0x1a, 0x02, 0x08, 0x07, 0x0c,
    ];
    let wide_msg = schema
        .decode_message("ledare.params_test.MessageSetHolder", wide_type_id)
        .unwrap();
    let expected_small = compile_via_binary_proto(
        "ledare.params_test.MessageSetHolder",
        r#"[ledare.params_test.SmallItem.ext] { count: 7 }"#,
        true,
    );
    assert_eq!(
        encode_deterministic(&schema, &wide_msg).unwrap(),
        expected_small
    );

    // Direct length-delimited extension encoding (`tag = (100 << 3) | 2 = a2 06`,
    // payload `1a 00` = `cap {}`) must reach validation, merge, and canonical
    // MessageSet re-encoding identically to a MessageSet `Item` group.
    let direct_ext: &[u8] = &[0xa2, 0x06, 0x02, 0x1a, 0x00];
    let direct_msg = schema
        .decode_message("ledare.params_test.MessageSetHolder", direct_ext)
        .unwrap();
    let err = check_quantities(&schema, &direct_msg, "src", false).unwrap_err();
    assert!(
        err.0.contains("[ledare.params_test.SmallItem.ext].cap"),
        "direct MessageSet extension encoding must fail quantity validation: {err}"
    );
    let direct_valid: &[u8] = &[0xa2, 0x06, 0x02, 0x08, 0x07];
    let direct_valid_msg = schema
        .decode_message("ledare.params_test.MessageSetHolder", direct_valid)
        .unwrap();
    assert_eq!(
        encode_deterministic(&schema, &direct_valid_msg).unwrap(),
        expected_small
    );
}

#[test]
fn int_map_keys_accept_python_underscores_and_unicode_decimal_digits() {
    let schema = test_schema();
    let empty = decode_text(&schema, "ledare.params_test.ReviewCases", "");
    let expected = compile_via_binary_proto(
        "ledare.params_test.ReviewCases",
        r#"by_int { key: 10 value { a: 1 } }"#,
        true,
    );
    for raw in [
        r#"{"by_int": {"1_0": {"a": 1}}}"#,
        "{\"by_int\": {\"１０\": {\"a\": 1}}}",
        r#"{"by_int": {"1.0_0e1": {"a": 1}}}"#,
        "{\"by_int\": {\"１_０\": {\"a\": 1}}}",
    ] {
        let merged = with_values(&schema, &empty, &json_val(raw), "s")
            .unwrap_or_else(|e| panic!("{raw} should parse as key 10: {e}"));
        assert_eq!(encode_deterministic(&schema, &merged).unwrap(), expected);
    }
    for bad in [
        r#"{"by_int": {"_10": {"a": 1}}}"#,
        r#"{"by_int": {"10_": {"a": 1}}}"#,
        r#"{"by_int": {"1__0": {"a": 1}}}"#,
        r#"{"by_int": {"1._0e1": {"a": 1}}}"#,
        r#"{"by_int": {"1_.0e1": {"a": 1}}}"#,
    ] {
        assert!(
            with_values(&schema, &empty, &json_val(bad), "s").is_err(),
            "{bad} must be rejected"
        );
    }
}
