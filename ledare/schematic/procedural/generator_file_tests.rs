// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit and CLI tests for `generator_file` (generator mode and identity mode).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

use block_rust_proto::ledare::generator_identity::Generator as IdentityRecord;
use block_rust_proto::ledare::schematic_generator::{Child, Generator as GeneratorRecord};
use block_rust_proto::ledare::{GeneratorIdentity, SchematicGenerator};
use buffa::Message as _;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};

use super::{GeneratorInputs, generator, identity, normalize_newlines, proto_file};

const HOST: &str = "_main/ledare/schematic/procedural/script_declarations";
const FINISH: &str = "_main/ledare/schematic/procedural/script_circuit";

/// A script's text, with a character beyond ASCII.
const TEXT: &str = "\"\"\"A script's docstring, 1 µm.\"\"\"\n\nports([inp(\"a\")])\n";

fn runfile(env_var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let key = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    rf.rlocation(&key)
        .unwrap_or_else(|| panic!("{key} not found in runfiles"))
}

fn descriptors_bytes() -> Vec<u8> {
    std::fs::read(runfile("PROCEDURAL_TEST_DESCRIPTORS")).expect("read descriptors")
}

struct Options<'a> {
    package: &'a str,
    script: &'a str,
    text: &'a str,
    message: &'a str,
    parameters_proto: &'a str,
    children: BTreeMap<String, SchematicGenerator>,
    host: &'a str,
    finish: &'a str,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            package: "//blocks/cdac",
            script: "blocks/cdac/cdac.schi.star",
            text: TEXT,
            message: "blocks.cdac.CdacParameters",
            parameters_proto: "blocks/cdac/cdac.proto",
            children: BTreeMap::new(),
            host: HOST,
            finish: FINISH,
        }
    }
}

fn make(opts: Options<'_>) -> SchematicGenerator {
    generator(&GeneratorInputs {
        package: opts.package,
        script: opts.script,
        text: opts.text,
        message: opts.message,
        parameters_proto: opts.parameters_proto,
        children: &opts.children,
        host: opts.host,
        finish: opts.finish,
    })
    .expect("generator succeeds")
}

fn shared_hierarchy(depth: usize, customize: impl Fn(&mut Options<'_>)) -> SchematicGenerator {
    let mut leaf_opts = Options {
        script: "blocks/x/level_0.schi.star",
        ..Default::default()
    };
    customize(&mut leaf_opts);
    let mut below = make(leaf_opts);
    for level in 1..depth {
        let bytes = below.encode_to_vec();
        let child = build_decode::options()
            .decode_from_slice::<SchematicGenerator>(&bytes)
            .expect("decode child");
        let script = format!("blocks/x/level_{level}.schi.star");
        let mut opts = Options {
            script: &script,
            children: BTreeMap::from([
                ("left".to_owned(), child.clone()),
                ("right".to_owned(), child),
            ]),
            ..Default::default()
        };
        customize(&mut opts);
        below = make(opts);
    }
    below
}

fn unique_tmp_dir(tag: &str) -> PathBuf {
    let base = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let dir = base.join(format!("generator_file_test_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn proto_file_finds_defining_proto() {
    assert_eq!(
        proto_file(
            &descriptors_bytes(),
            "ledare.procedural_test.ProceduralTestParameters",
        )
        .expect("proto found"),
        "ledare/schematic/procedural/procedural_test.proto",
    );
}

#[test]
fn proto_file_refuses_missing_message() {
    let err = proto_file(&descriptors_bytes(), "ledare.procedural_test.Missing")
        .expect_err("missing message must fail");
    assert!(
        err.to_string().contains(
            "the descriptor set of the block's protos has no message ledare.procedural_test.Missing"
        ),
        "unexpected error: {err}"
    );
}

#[test]
fn proto_file_refuses_nested_message() {
    let inner = DescriptorProto {
        name: Some("Inner".to_owned()),
        ..Default::default()
    };
    let middle = DescriptorProto {
        name: Some("Middle".to_owned()),
        nested_type: vec![inner],
        ..Default::default()
    };
    let outer = DescriptorProto {
        name: Some("Outer".to_owned()),
        nested_type: vec![middle],
        ..Default::default()
    };
    let file = FileDescriptorProto {
        name: Some("blocks/x/x.proto".to_owned()),
        package: Some("blocks.x".to_owned()),
        message_type: vec![outer],
        ..Default::default()
    };
    let set = FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    };
    let data = set.encode_to_vec();

    assert_eq!(
        proto_file(&data, "blocks.x.Outer").expect("top-level message"),
        "blocks/x/x.proto"
    );

    let err_inner = proto_file(&data, "blocks.x.Outer.Middle.Inner")
        .expect_err("deeply nested message must fail");
    assert!(
        err_inner
            .to_string()
            .contains("blocks.x.Outer.Middle.Inner is a message that blocks.x.Outer.Middle holds"),
        "unexpected error: {err_inner}"
    );

    let err_middle =
        proto_file(&data, "blocks.x.Outer.Middle").expect_err("nested message must fail");
    assert!(
        err_middle.to_string().contains("that blocks.x.Outer holds"),
        "unexpected error: {err_middle}"
    );
}

#[test]
fn proto_file_supports_empty_package() {
    let set = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("top.proto".to_owned()),
            message_type: vec![DescriptorProto {
                name: Some("TopParams".to_owned()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        proto_file(&set.encode_to_vec(), "TopParams").expect("empty package"),
        "top.proto"
    );
}

#[test]
fn leafs_generator() {
    let expected = SchematicGenerator {
        generators: vec![GeneratorRecord {
            package: "//blocks/cdac".to_owned(),
            script: "blocks/cdac/cdac.schi.star".to_owned(),
            text: TEXT.to_owned(),
            parameters_message: "blocks.cdac.CdacParameters".to_owned(),
            parameters_proto: "blocks/cdac/cdac.proto".to_owned(),
            host: HOST.to_owned(),
            finish: FINISH.to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(make(Options::default()), expected);
}

#[test]
fn parents_table_holds_childrens_by_field() {
    let dac = make(Options::default());
    let comparator = make(Options {
        package: "//blocks/strongarm",
        script: "blocks/strongarm/strongarm.schi",
        message: "blocks.strongarm.StrongArmParameters",
        parameters_proto: "blocks/strongarm/strongarm.proto",
        ..Default::default()
    });
    let parent = make(Options {
        package: "//blocks/dac_comparator",
        script: "blocks/dac_comparator/dac_comparator.schi.star",
        children: BTreeMap::from([
            ("dac".to_owned(), dac.clone()),
            ("comparator".to_owned(), comparator.clone()),
        ]),
        ..Default::default()
    });

    assert_eq!(parent.generators.len(), 3);
    let own = &parent.generators[0];
    assert_eq!(own.script, "blocks/dac_comparator/dac_comparator.schi.star");
    let fields: Vec<&str> = own.children.iter().map(|c| c.field.as_str()).collect();
    assert_eq!(fields, vec!["comparator", "dac"]);
    let found: BTreeMap<&str, &GeneratorRecord> = own
        .children
        .iter()
        .map(|c| (c.field.as_str(), &parent.generators[c.generator as usize]))
        .collect();
    assert_eq!(found["comparator"], &comparator.generators[0]);
    assert_eq!(found["dac"], &dac.generators[0]);
}

#[test]
fn shared_generator_and_grandchild_stored_once() {
    let leaf = make(Options {
        script: "blocks/x/leaf.schi.star",
        ..Default::default()
    });
    let left = make(Options {
        script: "blocks/x/left.schi.star",
        children: BTreeMap::from([("leaf".to_owned(), leaf.clone())]),
        ..Default::default()
    });
    let right = make(Options {
        script: "blocks/x/right.schi.star",
        children: BTreeMap::from([("leaf".to_owned(), leaf)]),
        ..Default::default()
    });
    let parent = make(Options {
        script: "blocks/x/parent.schi.star",
        children: BTreeMap::from([
            ("a".to_owned(), left.clone()),
            ("b".to_owned(), left),
            ("c".to_owned(), right),
        ]),
        ..Default::default()
    });

    let scripts: Vec<&str> = parent
        .generators
        .iter()
        .map(|r| r.script.as_str())
        .collect();
    assert_eq!(scripts.len(), 4);
    assert_eq!(
        scripts
            .iter()
            .filter(|&&s| s == "blocks/x/leaf.schi.star")
            .count(),
        1
    );
    let own = &parent.generators[0];
    let a = own.children[0].generator;
    let b = own.children[1].generator;
    let c = own.children[2].generator;
    assert_eq!(a, b);
    let leaves: HashSet<u32> = [a, c]
        .into_iter()
        .map(|idx| parent.generators[idx as usize].children[0].generator)
        .collect();
    assert_eq!(leaves.len(), 1);
}

#[test]
fn every_records_children_come_after_it() {
    let leaf = make(Options {
        script: "blocks/x/leaf.schi.star",
        ..Default::default()
    });
    let left = make(Options {
        script: "blocks/x/left.schi.star",
        children: BTreeMap::from([("leaf".to_owned(), leaf.clone())]),
        ..Default::default()
    });
    let parent = make(Options {
        script: "blocks/x/parent.schi.star",
        children: BTreeMap::from([("a".to_owned(), leaf), ("b".to_owned(), left)]),
        ..Default::default()
    });

    for (index, record) in parent.generators.iter().enumerate() {
        for child in &record.children {
            assert!(
                (child.generator as usize) > index,
                "{}: child {} at {} not after {}",
                record.script,
                child.field,
                child.generator,
                index
            );
        }
    }
}

#[test]
fn deep_chain_is_one_flat_table() {
    let depth = 150_usize;
    let mut below = make(Options {
        script: "blocks/x/stage_0.schi.star",
        ..Default::default()
    });
    for level in 1..depth {
        let data = below.encode_to_vec();
        let child = build_decode::options()
            .decode_from_slice::<SchematicGenerator>(&data)
            .expect("decode");
        let script = format!("blocks/x/stage_{level}.schi.star");
        below = make(Options {
            script: &script,
            children: BTreeMap::from([("below".to_owned(), child)]),
            ..Default::default()
        });
    }
    let read = build_decode::options()
        .decode_from_slice::<SchematicGenerator>(&below.encode_to_vec())
        .expect("decode final");
    assert_eq!(read.generators.len(), depth);
    let mut index: Option<usize> = Some(0);
    for level in (0..depth).rev() {
        let cur = index.expect("valid chain index");
        let record = &read.generators[cur];
        assert_eq!(record.script, format!("blocks/x/stage_{level}.schi.star"));
        index = record.children.first().map(|c| c.generator as usize);
    }
    assert_eq!(index, None);
}

#[test]
fn childs_table_out_of_order_is_refused() {
    let mut child = make(Options {
        script: "blocks/x/child.schi.star",
        children: BTreeMap::from([("leaf".to_owned(), make(Options::default()))]),
        ..Default::default()
    });
    child.generators[0].children[0].generator = 0;
    let children = BTreeMap::from([("child".to_owned(), child)]);
    let err = generator(&GeneratorInputs {
        package: "//blocks/cdac",
        script: "blocks/cdac/cdac.schi.star",
        text: TEXT,
        message: "blocks.cdac.CdacParameters",
        parameters_proto: "blocks/cdac/cdac.proto",
        children: &children,
        host: HOST,
        finish: FINISH,
    })
    .expect_err("out-of-order child table must fail");
    assert!(
        err.to_string().contains("isn't after it in its table"),
        "unexpected error: {err}"
    );
}

#[test]
fn file_of_no_schematic_kind_is_refused() {
    let empty = BTreeMap::new();
    for script in [
        "blocks/x/x.py",
        "blocks/x/x.stk",
        "blocks/x/x.star",
        "blocks/x/x.stk.star",
    ] {
        let err = generator(&GeneratorInputs {
            package: "//blocks/cdac",
            script,
            text: TEXT,
            message: "blocks.cdac.CdacParameters",
            parameters_proto: "blocks/cdac/cdac.proto",
            children: &empty,
            host: HOST,
            finish: FINISH,
        })
        .expect_err("non-schematic file must fail");
        assert!(
            err.to_string().contains("is no schematic file"),
            "{script}: unexpected error: {err}"
        );
    }
}

#[test]
fn identity_is_package_script_message_and_children() {
    let leaf = make(Options {
        script: "blocks/x/leaf.schi.star",
        ..Default::default()
    });
    let parent = make(Options {
        children: BTreeMap::from([("a".to_owned(), leaf)]),
        ..Default::default()
    });
    let expected = GeneratorIdentity {
        generators: vec![
            IdentityRecord {
                package: "//blocks/cdac".to_owned(),
                script: "blocks/cdac/cdac.schi.star".to_owned(),
                parameters_message: "blocks.cdac.CdacParameters".to_owned(),
                children: vec![Child {
                    field: "a".to_owned(),
                    generator: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
            IdentityRecord {
                package: "//blocks/cdac".to_owned(),
                script: "blocks/x/leaf.schi.star".to_owned(),
                parameters_message: "blocks.cdac.CdacParameters".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(identity(&parent).expect("identity"), expected);
}

#[test]
fn deep_shared_hierarchy_has_linear_identity() {
    let found = identity(&shared_hierarchy(40, |_| {})).expect("identity 40");
    assert_eq!(found.generators.len(), 40);
    for (index, record) in found.generators[..39].iter().enumerate() {
        let next = u32::try_from(index + 1).expect("index fits u32");
        let got: Vec<(&str, u32)> = record
            .children
            .iter()
            .map(|c| (c.field.as_str(), c.generator))
            .collect();
        assert_eq!(got, vec![("left", next), ("right", next)]);
    }
    let size = found.encode_to_vec().len();
    let half = identity(&shared_hierarchy(20, |_| {}))
        .expect("identity 20")
        .encode_to_vec()
        .len();
    assert!(size < 3 * half, "size={size} half={half}");
    assert!(size < 4000, "size={size}");
}

#[test]
fn text_host_finish_and_proto_do_not_change_identity() {
    let first = shared_hierarchy(5, |_| {});
    let second = shared_hierarchy(5, |opts| {
        opts.text = "ports([])\n";
        opts.host = "_main/x/host";
        opts.finish = "";
        opts.parameters_proto = "elsewhere/cdac.proto";
    });
    assert_ne!(first, second);
    assert_eq!(
        identity(&first).expect("first").encode_to_vec(),
        identity(&second).expect("second").encode_to_vec(),
    );
}

#[test]
fn package_script_message_or_children_change_identity() {
    let base = identity(&shared_hierarchy(3, |_| {})).expect("base");
    let other_pkg = identity(&shared_hierarchy(3, |opts| {
        opts.package = "//blocks/other";
    }))
    .expect("other_pkg");
    assert_ne!(base, other_pkg);

    let other_msg = identity(&shared_hierarchy(3, |opts| {
        opts.message = "blocks.cdac.Other";
    }))
    .expect("other_msg");
    assert_ne!(base, other_msg);

    let sub = shared_hierarchy(2, |_| {});
    let other_children = identity(&make(Options {
        children: BTreeMap::from([("a".to_owned(), sub.clone()), ("b".to_owned(), sub)]),
        ..Default::default()
    }))
    .expect("other_children");
    assert_ne!(base, other_children);
}

#[test]
fn records_of_one_identity_collapse_to_one() {
    let parent = make(Options {
        children: BTreeMap::from([
            (
                "a".to_owned(),
                make(Options {
                    script: "blocks/x/leaf.schi.star",
                    ..Default::default()
                }),
            ),
            (
                "b".to_owned(),
                make(Options {
                    script: "blocks/x/leaf.schi.star",
                    text: "ports([])\n",
                    ..Default::default()
                }),
            ),
        ]),
        ..Default::default()
    });
    assert_eq!(parent.generators.len(), 3);
    let found = identity(&parent).expect("identity");
    assert_eq!(found.generators.len(), 2);
    let children: Vec<(&str, u32)> = found.generators[0]
        .children
        .iter()
        .map(|c| (c.field.as_str(), c.generator))
        .collect();
    assert_eq!(children, vec![("a", 1), ("b", 1)]);
}

#[test]
fn order_of_children_does_not_change_identity() {
    let parent = make(Options {
        children: BTreeMap::from([
            (
                "a".to_owned(),
                make(Options {
                    script: "blocks/x/a.schi.star",
                    ..Default::default()
                }),
            ),
            (
                "b".to_owned(),
                make(Options {
                    script: "blocks/x/b.schi.star",
                    ..Default::default()
                }),
            ),
        ]),
        ..Default::default()
    });
    let mut reversed_parent = parent.clone();
    reversed_parent.generators[0].children.reverse();
    assert_ne!(
        parent.generators[0]
            .children
            .iter()
            .map(|c| c.field.as_str())
            .collect::<Vec<_>>(),
        reversed_parent.generators[0]
            .children
            .iter()
            .map(|c| c.field.as_str())
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        identity(&parent).expect("parent").encode_to_vec(),
        identity(&reversed_parent)
            .expect("reversed")
            .encode_to_vec(),
    );
}

#[test]
fn identity_refuses_table_out_of_order_and_empty() {
    let mut table = shared_hierarchy(3, |_| {});
    table.generators[0].children[0].generator = 0;
    let err = identity(&table).expect_err("out of order must fail");
    assert!(
        err.to_string().contains("isn't after it in its table"),
        "unexpected error: {err}"
    );

    let empty = SchematicGenerator::default();
    let err_empty = identity(&empty).expect_err("empty must fail");
    assert!(
        err_empty
            .to_string()
            .contains("a generator file without a generator"),
        "unexpected error: {err_empty}"
    );
}

fn run_binary(args: &[String]) -> std::process::Output {
    let bin = runfile("GENERATOR_FILE");
    ProcessCommand::new(&bin)
        .args(args)
        .output()
        .expect("run generator_file")
}

fn write_via_cli(dir: &Path, extra: &[String]) -> (std::process::Output, PathBuf) {
    let script = dir.join("procedural.schi.star");
    std::fs::write(&script, TEXT).expect("write script");
    let descriptors = dir.join("descriptors.binpb");
    std::fs::write(&descriptors, descriptors_bytes()).expect("write descriptors");
    let output = dir.join("procedural_generator.binpb");
    let mut args = vec![
        format!("--script={}", script.display()),
        "--name=ledare/schematic/procedural/procedural.schi.star".to_owned(),
        "--package=//ledare/schematic/procedural".to_owned(),
        format!("--descriptors={}", descriptors.display()),
        format!("--host={HOST}"),
        format!("--finish={FINISH}"),
        format!("--output={}", output.display()),
    ];
    args.extend(extra.iter().cloned());
    (run_binary(&args), output)
}

#[test]
fn cli_writes_generator_with_children() {
    let dir = unique_tmp_dir("cli_gen");
    let child = make(Options::default());
    let child_path = dir.join("child_generator.binpb");
    std::fs::write(&child_path, child.encode_to_vec()).expect("write child");

    let (result, output) = write_via_cli(
        &dir,
        &[
            "--message=ledare.procedural_test.ProceduralTestParameters".to_owned(),
            format!("--child=right={}", child_path.display()),
            format!("--child=left={}", child_path.display()),
        ],
    );
    assert_eq!(
        result.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let expected = make(Options {
        package: "//ledare/schematic/procedural",
        script: "ledare/schematic/procedural/procedural.schi.star",
        text: TEXT,
        message: "ledare.procedural_test.ProceduralTestParameters",
        parameters_proto: "ledare/schematic/procedural/procedural_test.proto",
        children: BTreeMap::from([
            ("left".to_owned(), child.clone()),
            ("right".to_owned(), child),
        ]),
        host: HOST,
        finish: FINISH,
    })
    .encode_to_vec();
    assert_eq!(std::fs::read(&output).expect("read output"), expected);
}

#[test]
fn cli_fails_on_missing_message_and_writes_nothing() {
    let dir = unique_tmp_dir("cli_missing");
    let (result, output) = write_via_cli(
        &dir,
        &["--message=ledare.procedural_test.Missing".to_owned()],
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("has no message"),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!output.exists());
}

#[test]
fn cli_identity_mode_writes_identity() {
    let dir = unique_tmp_dir("cli_identity");
    let written = dir.join("x_generator.binpb");
    let output = dir.join("x_generator_identity.binpb");
    let shared = shared_hierarchy(12, |_| {});
    std::fs::write(&written, shared.encode_to_vec()).expect("write generator");

    let result = run_binary(&[
        format!("--generator={}", written.display()),
        format!("--output={}", output.display()),
    ]);
    assert_eq!(
        result.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        std::fs::read(&output).expect("read identity"),
        identity(&shared).expect("identity").encode_to_vec(),
    );
}

#[test]
fn normalize_newlines_matches_python_text_read() {
    assert_eq!(normalize_newlines("a\nb\n"), "a\nb\n");
    assert_eq!(normalize_newlines("a\r\nb\r\n"), "a\nb\n");
    assert_eq!(normalize_newlines("a\rb\r"), "a\nb\n");
    assert_eq!(normalize_newlines("a\r\r\nb\n\rc"), "a\n\nb\n\nc");
    assert_eq!(
        normalize_newlines("\u{feff}a\r\nb\rc\n"),
        "\u{feff}a\nb\nc\n"
    );
}

#[test]
fn cli_normalizes_crlf_and_bare_cr_line_endings() {
    let dir = unique_tmp_dir("cli_newlines");
    let descriptors = dir.join("descriptors.binpb");
    std::fs::write(&descriptors, descriptors_bytes()).expect("write descriptors");

    for (tag, raw, expected) in [
        (
            "crlf",
            "\"\"\"doc\"\"\"\r\n\r\nports([inp(\"a\")])\r\n",
            "\"\"\"doc\"\"\"\n\nports([inp(\"a\")])\n",
        ),
        (
            "bare_cr",
            "\"\"\"doc\"\"\"\r\rports([inp(\"a\")])\r",
            "\"\"\"doc\"\"\"\n\nports([inp(\"a\")])\n",
        ),
        ("bom_mixed", "\u{feff}a\r\nb\rc\n", "\u{feff}a\nb\nc\n"),
    ] {
        let script = dir.join(format!("{tag}.schi.star"));
        std::fs::write(&script, raw.as_bytes()).expect("write script");
        let output = dir.join(format!("{tag}_generator.binpb"));
        let result = run_binary(&[
            format!("--script={}", script.display()),
            format!("--name=ledare/schematic/procedural/{tag}.schi.star"),
            "--package=//ledare/schematic/procedural".to_owned(),
            format!("--descriptors={}", descriptors.display()),
            "--message=ledare.procedural_test.ProceduralTestParameters".to_owned(),
            format!("--host={HOST}"),
            format!("--finish={FINISH}"),
            format!("--output={}", output.display()),
        ]);
        assert_eq!(
            result.status.code(),
            Some(0),
            "{tag}: stderr: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let written = build_decode::options()
            .decode_from_slice::<SchematicGenerator>(&std::fs::read(&output).expect("read output"))
            .expect("decode generator");
        assert_eq!(written.generators[0].text, expected, "case {tag}");
    }
}

#[test]
fn cli_accepts_space_separated_flags() {
    let dir = unique_tmp_dir("cli_space_flags");
    let script = dir.join("procedural.schi.star");
    std::fs::write(&script, TEXT).expect("write script");
    let descriptors = dir.join("descriptors.binpb");
    std::fs::write(&descriptors, descriptors_bytes()).expect("write descriptors");
    let child = make(Options::default());
    let child_path = dir.join("child_generator.binpb");
    std::fs::write(&child_path, child.encode_to_vec()).expect("write child");
    let output = dir.join("procedural_generator.binpb");
    let id_output = dir.join("procedural_generator_identity.binpb");

    let gen_result = run_binary(&[
        "--script".to_owned(),
        script.display().to_string(),
        "--name".to_owned(),
        "ledare/schematic/procedural/procedural.schi.star".to_owned(),
        "--package".to_owned(),
        "//ledare/schematic/procedural".to_owned(),
        "--descriptors".to_owned(),
        descriptors.display().to_string(),
        "--message".to_owned(),
        "ledare.procedural_test.ProceduralTestParameters".to_owned(),
        "--child".to_owned(),
        format!("right={}", child_path.display()),
        "--child".to_owned(),
        format!("left={}", child_path.display()),
        "--host".to_owned(),
        HOST.to_owned(),
        "--finish".to_owned(),
        FINISH.to_owned(),
        "--output".to_owned(),
        output.display().to_string(),
    ]);
    assert_eq!(
        gen_result.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&gen_result.stderr)
    );
    let expected = make(Options {
        package: "//ledare/schematic/procedural",
        script: "ledare/schematic/procedural/procedural.schi.star",
        text: TEXT,
        message: "ledare.procedural_test.ProceduralTestParameters",
        parameters_proto: "ledare/schematic/procedural/procedural_test.proto",
        children: BTreeMap::from([
            ("left".to_owned(), child.clone()),
            ("right".to_owned(), child),
        ]),
        host: HOST,
        finish: FINISH,
    });
    assert_eq!(
        std::fs::read(&output).expect("read output"),
        expected.encode_to_vec()
    );

    let id_result = run_binary(&[
        "--generator".to_owned(),
        output.display().to_string(),
        "--output".to_owned(),
        id_output.display().to_string(),
    ]);
    assert_eq!(
        id_result.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&id_result.stderr)
    );
    assert_eq!(
        std::fs::read(&id_output).expect("read identity"),
        identity(&expected).expect("identity").encode_to_vec()
    );
}

#[test]
fn cli_rejects_bad_arguments() {
    let dir = unique_tmp_dir("cli_bad_args");
    let output = dir.join("out.binpb");
    for (args, expected) in [
        (
            vec![
                "--generator=a.binpb".to_owned(),
                "--script=b.schi".to_owned(),
                format!("--output={}", output.display()),
            ],
            "cannot be combined with --generator",
        ),
        (
            vec![
                "--unknown=1".to_owned(),
                format!("--output={}", output.display()),
            ],
            "is no flag of generator_file",
        ),
        (vec!["--output".to_owned()], "--output requires a value"),
        (
            vec![
                "--generator".to_owned(),
                "--unknown".to_owned(),
                "--output".to_owned(),
                output.display().to_string(),
            ],
            "--generator requires a value",
        ),
        (
            vec![
                "--child=missing_equals".to_owned(),
                format!("--output={}", output.display()),
            ],
            "a child is <field>=<its generator file>",
        ),
        (
            vec![
                "--child=a=x".to_owned(),
                "--child=a=y".to_owned(),
                format!("--output={}", output.display()),
            ],
            "a child's field is given twice: `a`",
        ),
        (
            vec![
                "--child".to_owned(),
                "a=x".to_owned(),
                "--child".to_owned(),
                "a=y".to_owned(),
                "--output".to_owned(),
                output.display().to_string(),
            ],
            "a child's field is given twice: `a`",
        ),
    ] {
        let result = run_binary(&args);
        assert_eq!(result.status.code(), Some(2), "args: {args:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains(expected),
            "args={args:?} expected={expected:?} stderr={stderr:?}"
        );
        assert!(!output.exists());
    }
}
