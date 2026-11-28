// Tests of the crate `report_files`: a report as text by its own
// descriptors, its refusals, the runfiles and the undeclared outputs.
// report_files_test.py held the text to Python's protobuf through the
// binding, and the parity probe on every report of every kind; what it held
// of every report is here.

use std::ffi::OsString;

use report_text_cases_rust_proto::ledare::ReportTextCases;

use super::*;
use buffa::Message;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FieldDescriptorProto, FileDescriptorProto, FileDescriptorSet, MessageOptions,
    field_descriptor_proto::{Label, Type},
};

/// The descriptors of a file of one message, `t.Report`, of a cell, a
/// repeated double, a report within it, a count, a map of strs, a repeated
/// int, a flag and a map of strs by bools.
fn descriptors() -> Vec<u8> {
    let field = |name: &str, number: i32, kind: Type, label: Label| FieldDescriptorProto {
        name: Some(name.to_string()),
        number: Some(number),
        r#type: Some(kind),
        label: Some(label),
        ..Default::default()
    };
    FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("t.proto".to_string()),
            package: Some("t".to_string()),
            syntax: Some("proto3".to_string()),
            message_type: vec![DescriptorProto {
                name: Some("Report".to_string()),
                field: vec![
                    field("cell", 1, Type::TYPE_STRING, Label::LABEL_OPTIONAL),
                    field("ratio", 2, Type::TYPE_DOUBLE, Label::LABEL_REPEATED),
                    FieldDescriptorProto {
                        type_name: Some(".t.Report".to_string()),
                        ..field("inner", 3, Type::TYPE_MESSAGE, Label::LABEL_OPTIONAL)
                    },
                    field("count", 4, Type::TYPE_INT32, Label::LABEL_OPTIONAL),
                    FieldDescriptorProto {
                        type_name: Some(".t.Report.NamesEntry".to_string()),
                        ..field("names", 5, Type::TYPE_MESSAGE, Label::LABEL_REPEATED)
                    },
                    field("counts", 6, Type::TYPE_INT32, Label::LABEL_REPEATED),
                    field("flag", 7, Type::TYPE_BOOL, Label::LABEL_OPTIONAL),
                    FieldDescriptorProto {
                        type_name: Some(".t.Report.FlagsEntry".to_string()),
                        ..field("flags", 8, Type::TYPE_MESSAGE, Label::LABEL_REPEATED)
                    },
                ],
                nested_type: [
                    ("NamesEntry", Type::TYPE_STRING),
                    ("FlagsEntry", Type::TYPE_BOOL),
                ]
                .into_iter()
                .map(|(name, key)| DescriptorProto {
                    name: Some(name.to_string()),
                    field: vec![
                        field("key", 1, key, Label::LABEL_OPTIONAL),
                        field("value", 2, Type::TYPE_STRING, Label::LABEL_OPTIONAL),
                    ],
                    options: buffa::MessageField::some(MessageOptions {
                        map_entry: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

#[test]
fn a_report_is_written_by_its_own_descriptors() {
    // cell: "inv", ratio: [0.5, -0.0, nan], as Python writes them.
    let mut bytes = vec![0x0a, 3, b'i', b'n', b'v', 0x12, 24];
    for value in [0.5_f64, -0.0, f64::NAN] {
        bytes.extend(value.to_le_bytes());
    }
    assert_eq!(
        text(&descriptors(), "t.Report", &bytes).expect("written"),
        "cell: \"inv\"\nratio: 0.5\nratio: -0.0\nratio: nan\n"
    );
    assert_eq!(text(&descriptors(), "t.Report", b"").expect("written"), "");
}

#[test]
fn what_cant_be_read_is_refused() {
    assert!(text(b"\xff", "t.Report", b"").is_err());
    assert_eq!(
        text(&descriptors(), "t.Other", b""),
        Err("the descriptors hold no message t.Other".to_string())
    );
    assert!(
        text(&descriptors(), "t.Report", b"\x0a\x05")
            .expect_err("truncated")
            .starts_with("the bytes aren't a t.Report: ")
    );
}

#[test]
fn a_report_of_no_cell_is_refused_in_the_pythons_words() {
    assert_eq!(
        unnamed("_main/b/r.binpb", "LvsReport"),
        "_main/b/r.binpb is no LvsReport: it names no cell"
    );
    // Of a path's lone surrogate's code points, as the binding takes them.
    assert_eq!(
        unnamed_of(b"_main/b/\xed\xb3\xbf.binpb", b"LvsReport"),
        b"_main/b/\xed\xb3\xbf.binpb is no LvsReport: it names no cell"
    );
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A file by rules_python's lookup, of a manifest that names its
/// directory alone; what the lookup raised, in Python's class and words;
/// and the FileNotFoundError of a file that the runfiles don't hold.
#[test]
fn a_file_of_the_runfiles_is_found_as_report_files_py_finds_it() {
    let at = directory("runfiles");
    let scratch = at.join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("review_report_manifest"), b"x").unwrap();
    let manifest = at.join("MANIFEST");
    std::fs::write(&manifest, format!("_main/dir {}\n", scratch.display())).unwrap();
    let listed = Runfiles::Manifest(manifest.into_os_string());
    assert_eq!(
        runfile_of(&listed, "_main/dir/review_report_manifest"),
        Ok(scratch.join("review_report_manifest"))
    );
    assert_eq!(
        runfile_of(&listed, "_main/dir/missing"),
        Err((
            "FileNotFoundError",
            "_main/dir/missing is not in the runfiles".to_string()
        ))
    );
    let gone = at.join("gone");
    assert_eq!(
        runfile_of(
            &Runfiles::Manifest(gone.clone().into_os_string()),
            "_main/x"
        ),
        Err((
            "FileNotFoundError",
            format!("[Errno 2] No such file or directory: '{}'", gone.display())
        ))
    );
    // Of a directory, what isn't normalized refused, not joined.
    let directory = Runfiles::Directory(at.clone().into_os_string());
    assert_eq!(
        runfile_of(&directory, "scratch/./review_report_manifest"),
        Err((
            "ValueError",
            "path is not normalized: \"scratch/./review_report_manifest\"".to_string()
        ))
    );
    assert_eq!(
        runfile_of(&directory, "scratch/review_report_manifest"),
        Ok(scratch.join("review_report_manifest"))
    );
    assert_eq!(
        runfile("_main/no/such/file"),
        Err((
            "FileNotFoundError",
            "_main/no/such/file is not in the runfiles".to_string()
        ))
    );
}

/// The test's undeclared outputs as a `Path` keeps them, else a new
/// directory of the temporary ones, `TEMP`'s where no `TMPDIR` is, that
/// its maker alone may use; and a report written there, said.
#[test]
fn the_undeclared_outputs_are_the_tests() {
    use std::os::unix::fs::PermissionsExt;
    let at = directory("outputs");
    let cwd = || Ok(at.clone());
    let given = |set: Vec<(&'static str, OsString)>| {
        move |name: &str| set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
    };
    let mut slashed = at.clone().into_os_string();
    slashed.push("//./");
    // As bytes, which a `Path`'s comparison by its parts wouldn't tell.
    assert_eq!(
        undeclared_outputs_of(&given(vec![("TEST_UNDECLARED_OUTPUTS_DIR", slashed)]), &cwd)
            .map(PathBuf::into_os_string),
        Ok(at.clone().into_os_string())
    );
    // As `os.environ.get(...)`'s truth reads it: "" is no directory.
    let temp = at.join("temp");
    std::fs::create_dir_all(&temp).unwrap();
    let made = undeclared_outputs_of(
        &given(vec![
            ("TEST_UNDECLARED_OUTPUTS_DIR", "".into()),
            ("TMPDIR", at.join("missing").into_os_string()),
            ("TEMP", temp.clone().into_os_string()),
        ]),
        &cwd,
    )
    .expect("made");
    assert_eq!(made.parent(), Some(temp.as_path()));
    let mode = std::fs::metadata(&made).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700, "{mode:o}");
    let path = made.join("report.txtpb");
    let mut said = Vec::new();
    write_report_saying("cell: \"inv\"\n", &path, &mut said).expect("written");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "cell: \"inv\"\n"
    );
    assert_eq!(
        String::from_utf8(said).expect("words"),
        format!("Report: {}\n", path.display())
    );
    // The test's own.
    let outputs = undeclared_outputs().expect("a directory");
    assert!(outputs.is_dir());
}

/// With no runfiles named, none, as `runfiles.Create` gives none, even of
/// a file that is there.
#[test]
fn no_runfiles_hold_nothing() {
    let at = directory("no_runfiles");
    let there = at.join("report");
    std::fs::write(&there, b"x").unwrap();
    let named = there.to_str().unwrap().to_string();
    assert_eq!(
        runfile_of(&Runfiles::Found, &named),
        Err((
            "FileNotFoundError",
            format!("{named} is not in the runfiles")
        ))
    );
}

/// A manifest's target of a trailing slash: the path that a `Path` keeps,
/// as report_files.py's `runfile` gives it.
#[test]
fn a_file_is_the_path_that_a_path_keeps() {
    let at = directory("slashed");
    let there = at.join("report.bin");
    std::fs::write(&there, b"x").unwrap();
    let manifest = at.join("MANIFEST");
    std::fs::write(&manifest, format!("_main/report {}/\n", there.display())).unwrap();
    let listed = Runfiles::Manifest(manifest.into_os_string());
    assert_eq!(
        runfile_of(&listed, "_main/report").map(PathBuf::into_os_string),
        Ok(there.into_os_string())
    );
}

/// A report's known fields, as Python's protobuf reads it: a field of a
/// number that the message doesn't know, or of another wire type than its
/// own, left out, within a message too; a repeated number's either form
/// kept; bytes that aren't one refused.
#[test]
fn a_report_s_known_fields_are_python_s() {
    let mut bytes = vec![0x0a, 3, b'i', b'n', b'v'];
    // `ratio`, packed, then one alone.
    bytes.extend([0x12, 8]);
    bytes.extend(0.5_f64.to_le_bytes());
    bytes.push(0x11);
    bytes.extend((-0.0_f64).to_le_bytes());
    // `cell` as a varint, an unknown number, and `count` as a length.
    let dropped = [0x08, 5, 0x48, 1, 0x22, 1, 0];
    bytes.extend(dropped);
    // `inner`, of a cell and an unknown number, and a varint `count`.
    bytes.extend([0x1a, 5, 0x0a, 1, b'x', 0x48, 2, 0x20, 7]);
    let mut kept = vec![0x0a, 3, b'i', b'n', b'v', 0x12, 8];
    kept.extend(0.5_f64.to_le_bytes());
    kept.push(0x11);
    kept.extend((-0.0_f64).to_le_bytes());
    kept.extend([0x1a, 3, 0x0a, 1, b'x', 0x20, 7]);
    assert_eq!(known_fields(&descriptors(), "t.Report", &bytes), Ok(kept));
    // A map's entry kept, and one of another wire type left out.
    let entry = [0x2a, 6, 0x0a, 1, b'k', 0x12, 1, b'v'];
    let mut mapped = entry.to_vec();
    mapped.extend([0x28, 1]);
    assert_eq!(
        known_fields(&descriptors(), "t.Report", &mapped),
        Ok(entry.to_vec())
    );
    // Groups, which no proto3 field reads, left out.
    assert_eq!(
        known_fields(&descriptors(), "t.Report", &[0x4b, 0x08, 1, 0x4c, 0x20, 1]),
        Ok(vec![0x20, 1])
    );
    for refused in [&b"\x0a\x05in"[..], b"\x0a\x01\xff", b"\x80", b"\x0c"] {
        assert!(
            known_fields(&descriptors(), "t.Report", refused).is_err(),
            "{refused:?}"
        );
    }
    assert_eq!(
        known_fields(&descriptors(), "t.Other", b""),
        Err("the descriptors hold no message t.Other".to_string())
    );
}

/// Each case as upb reads it of this schema, refused or its known fields,
/// as Python's protobuf 6.33 gave them (`FromString`, then
/// `DiscardUnknownFields` of a copy, written by `text_format`): malformed
/// tags, varints, lengths and groups, strs that aren't UTF-8, packed
/// lists, and maps' entries, which upb keeps whole as unknown where they
/// hold any field but their key and value in their own wire types.
#[test]
fn a_report_s_bytes_are_read_as_upb_reads_them() {
    let cases: &[(&str, &str, Option<&str>)] = &[
        ("tag of six bytes", "0a0463656c6c200188808080800000", None),
        (
            "tag of five bytes",
            "0a0463656c6c2001f8ffffff0f01",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        ("tag past 32 bits", "0a0463656c6c200180808080100000", None),
        (
            "tag past 32 bits of a number",
            "0a0463656c6c2001888080801001",
            None,
        ),
        (
            "tag of 32 bits",
            "0a0463656c6c2001888080800f01",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        ("field number 0", "0a0463656c6c20010001", None),
        ("wire type 6", "0a0463656c6c20010e", None),
        ("wire type 7", "0a0463656c6c20010f", None),
        ("end group alone", "0a0463656c6c20014c", None),
        ("end group of field 0", "0a0463656c6c200104", None),
        (
            "group",
            "0a0463656c6c20014b48014c",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        (
            "group of a group",
            "0a0463656c6c20014b5b50015c4c",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        ("group mismatched", "0a0463656c6c20014b480154", None),
        ("group open", "0a0463656c6c20014b4801", None),
        ("length past the end", "0a0463656c6c20014a0561", None),
        ("length of 32 bits", "0a0463656c6c20014affffffff0f", None),
        (
            "varint of 10 bytes",
            "0a0463656c6c200148ffffffffffffffffff01",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        (
            "varint of 10 bytes, high",
            "0a0463656c6c200148ffffffffffffffffff7f",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        (
            "varint of 11 bytes",
            "0a0463656c6c200148ffffffffffffffffffff01",
            None,
        ),
        ("varint cut", "0a0463656c6c200148ff", None),
        (
            "unknown length of garbage",
            "0a0463656c6c20014a02ffff",
            Some("cell: \"cell\"\ncount: 1\n"),
        ),
        ("a str not UTF-8", "0a01ff", None),
        (
            "a str not UTF-8 in a mismatched wire",
            "0901ff00000000000000",
            None,
        ),
        ("inner of tag 0", "0a0463656c6c20011a020001", None),
        (
            "inner of an unknown field",
            "0a0463656c6c20011a024801",
            Some("cell: \"cell\"\ninner {\n}\ncount: 1\n"),
        ),
        (
            "inner of a mismatched field",
            "0a0463656c6c20011a020801",
            Some("cell: \"cell\"\ninner {\n}\ncount: 1\n"),
        ),
        ("inner not UTF-8", "0a0463656c6c20011a030a01ff", None),
        (
            "packed ratio",
            "120800000000000000c0",
            Some("ratio: -2.0\n"),
        ),
        ("packed ratio cut", "120700000000000000", None),
        ("ratio alone", "1100000000000000c0", Some("ratio: -2.0\n")),
        ("count packed", "220101", Some("")),
        (
            "map entry",
            "2a060a016b120176",
            Some("names {\n  key: \"k\"\n  value: \"v\"\n}\n"),
        ),
        (
            "map entry of an unknown field",
            "2a080a016b1201761803",
            Some(""),
        ),
        ("map entry of a wrong value", "2a050a016b1003", Some("")),
        ("map entry of a wrong key", "2a050801120176", Some("")),
        (
            "map entry of a key alone",
            "2a030a016b",
            Some("names {\n  key: \"k\"\n}\n"),
        ),
        (
            "map entry of a key twice",
            "2a090a016b0a016a120176",
            Some("names {\n  key: \"j\"\n  value: \"v\"\n}\n"),
        ),
        ("map entry not UTF-8", "2a060a01ff120176", None),
        (
            "map entry not UTF-8 and unknown",
            "2a080a01ff1201761803",
            None,
        ),
        ("map entry of a group", "2a080a016b1201761b1c", Some("")),
        ("map entry malformed", "2a030a016b0e", None),
        ("map entry as a group", "2b0a016b2c", Some("")),
        ("map entry as a varint", "2801", Some("")),
        // Varints of ten bytes whose tenth is past 1, which upb reads as
        // their 64 bits, and buffa only in their shortest encodings.
        (
            "count of ten bytes, high",
            "20ffffffffffffffffff7f",
            Some("count: -1\n"),
        ),
        (
            "count of ten bytes, its tenth 2",
            "2080808080808080808002",
            Some(""),
        ),
        (
            "flag of ten bytes, high",
            "38ffffffffffffffffff7f",
            Some("flag: true\n"),
        ),
        (
            "flag of ten bytes, its tenth 2",
            "3880808080808080808002",
            Some(""),
        ),
        (
            "a cell's length of ten bytes",
            "0a8180808080808080800261",
            Some("cell: \"a\"\n"),
        ),
        (
            "an inner's length of ten bytes",
            "1a80808080808080808002",
            Some("inner {\n}\n"),
        ),
        (
            "counts packed, of ten bytes",
            "320bffffffffffffffffff7f01",
            Some("counts: -1\ncounts: 1\n"),
        ),
        (
            "counts alone, of ten bytes",
            "30ffffffffffffffffff7f",
            Some("counts: -1\n"),
        ),
        (
            "a map's bool key of ten bytes",
            "420e0880808080808080808002120176",
            Some("flags {\n  value: \"v\"\n}\n"),
        ),
        (
            "a map's bool key of ten bytes, high",
            "420e08ffffffffffffffffff7f120176",
            Some("flags {\n  key: true\n  value: \"v\"\n}\n"),
        ),
        (
            "a map's value's length of ten bytes",
            "420e0801128180808080808080800276",
            Some("flags {\n  key: true\n  value: \"v\"\n}\n"),
        ),
        ("a tag of two bytes", "8a000161", Some("cell: \"a\"\n")),
    ];
    for (name, hex, expected) in cases {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let found = known_fields(&descriptors(), "t.Report", &bytes);
        match expected {
            None => assert!(found.is_err(), "{name}: {found:?}"),
            Some(text_of) => {
                let kept = found.unwrap_or_else(|why| panic!("{name}: {why}"));
                assert_eq!(
                    text(&descriptors(), "t.Report", &kept).as_deref(),
                    Ok(*text_of),
                    "{name}"
                );
            }
        }
    }
}

/// A report of messages within messages, or of groups within groups, read
/// to upb's limit, 100 of them, and refused past it, as upb refused 101.
#[test]
fn a_report_is_read_to_upb_s_depth() {
    let nested = |n: usize| {
        let mut bytes: Vec<u8> = Vec::new();
        for _ in 0..n {
            let mut outer = vec![0x1a];
            encoded_varint(bytes.len() as u64, &mut outer);
            outer.extend_from_slice(&bytes);
            bytes = outer;
        }
        bytes
    };
    let grouped = |n: usize| [vec![0x4b; n], vec![0x4c; n]].concat();
    let wrapped = |n: usize, inner: &[u8]| {
        let mut bytes = inner.to_vec();
        for _ in 0..n {
            let mut outer = vec![0x1a];
            encoded_varint(bytes.len() as u64, &mut outer);
            outer.extend_from_slice(&bytes);
            bytes = outer;
        }
        bytes
    };
    for (n, read) in [(99, true), (100, true), (101, false)] {
        assert_eq!(
            known_fields(&descriptors(), "t.Report", &nested(n)).is_ok(),
            read,
            "{n} nested"
        );
        // A map's entry a message among them, empty, of a key and value,
        // of an unknown field, by a bool.
        for entry in [
            &b"\x2a\x00"[..],
            b"\x2a\x06\x0a\x01k\x12\x01v",
            b"\x2a\x02\x48\x01",
            b"\x42\x02\x08\x01",
        ] {
            assert_eq!(
                known_fields(&descriptors(), "t.Report", &wrapped(n - 1, entry)).is_ok(),
                read,
                "{n} nested, an entry the last: {entry:?}"
            );
        }
        assert_eq!(
            known_fields(&descriptors(), "t.Report", &grouped(n)).is_ok(),
            read,
            "{n} grouped"
        );
    }
}

// The cases that report_files_test.py held through the binding, each as it
// held it, moved here before 16i-15k's second MR deleted the binding.

/// The descriptors of the eight reports that the tests read, as data.
fn report_descriptors() -> Vec<u8> {
    let path = std::env::var("REPORT_FILES_TEST_DESCRIPTORS").expect("the reports' descriptors");
    std::fs::read(path).expect("the reports' descriptors read")
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    while value >= 0x80 {
        bytes.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
    bytes
}

/// The bytes of the report `name` of the cell "inv" alone, as Python's
/// protobuf writes `kind(cell="inv")`, by the number that its descriptors
/// give its field `cell`.
fn of_cell(descriptors: &[u8], name: &str) -> Vec<u8> {
    let pool = DescriptorPool::decode(descriptors).expect("the descriptors decode");
    let index = pool
        .message_index(name)
        .expect("a report of the descriptors");
    let number = pool
        .message(index)
        .fields()
        .iter()
        .find(|field| field.name() == "cell")
        .expect("a report names its cell")
        .number();
    let mut bytes = varint((u64::from(number) << 3) | 2);
    bytes.push(3);
    bytes.extend(b"inv");
    bytes
}

/// Every report that a test reads, an edition's messages among them
/// (units.proto's `Quantity`), written whole as Python's protobuf writes a
/// report of its cell alone, as report_files_test.py held each.
#[test]
fn every_report_is_written_as_python_writes_it() {
    let descriptors = report_descriptors();
    for name in [
        "ledare.LvsReport",
        "ledare.DrcReport",
        "ledare.SymmetryReport",
        "ledare.MatchingReport",
        "ledare.ElectromigrationReport",
        "ledare.VoltagesReport",
        "ledare.HighVoltageWellsReport",
        "ledare.SignoffReport",
    ] {
        assert_eq!(
            text(&descriptors, name, &of_cell(&descriptors, name)),
            Ok("cell: \"inv\"\n".to_string()),
            "{name}"
        );
    }
}

/// A report's field of no number that its message knows, and one of a known
/// number, `pdk`'s, in another wire type, which Python keeps as unknown,
/// left out of its text, as report_files_test.py held them.
#[test]
fn a_report_s_unknown_fields_are_left_out_of_its_text() {
    let descriptors = report_descriptors();
    let name = "ledare.ElectromigrationReport";
    let pool = DescriptorPool::decode(&descriptors[..]).expect("the descriptors decode");
    let index = pool.message_index(name).expect("the report");
    let pdk = pool
        .message(index)
        .fields()
        .iter()
        .find(|field| field.number() == 2)
        .expect("a field of number 2");
    assert_eq!(pdk.name(), "pdk");
    let mut bytes = of_cell(&descriptors, name);
    bytes.extend(b"\xf8\xff\x7f\x01");
    bytes.extend(b"\x15\x00\x00\x00\x00");
    assert_eq!(
        text(&descriptors, name, &bytes),
        Ok("cell: \"inv\"\n".to_string())
    );
}

/// The field `number` of `payload`, length-delimited.
fn delimited(number: u64, payload: &[u8]) -> Vec<u8> {
    let mut bytes = varint((number << 3) | 2);
    bytes.extend(varint(payload.len() as u64));
    bytes.extend_from_slice(payload);
    bytes
}

/// The field `number` of the double `value`.
fn double(number: u64, value: f64) -> Vec<u8> {
    let mut bytes = varint((number << 3) | 1);
    bytes.extend(value.to_le_bytes());
    bytes
}

/// The reports that report_files_test.py wrote, each one's bytes and text
/// as CPython's protobuf gave them at build time (report_text_cases.py).
fn report_text_cases() -> ReportTextCases {
    let path = std::env::var("REPORT_TEXT_CASES").expect("the reports' text cases");
    ReportTextCases::decode_from_slice(&std::fs::read(path).expect("the text cases read"))
        .expect("the text cases decode")
}

/// report_files_test.py's reports, by the reports' own descriptors, each
/// written whole as Python's protobuf's `text_format.MessageToString`
/// writes it, of the bytes that protobuf's serializer writes of it, both as
/// report_text_cases.py gives them: a nested electromigration report at its
/// fields' edges, a net's amperes of -0.0, its layer's known why of a
/// non-ASCII letter, quotes and a newline and its at_most NaN, the layer's
/// worst wire of an infinite current and a judged one of 0.0 set, which its
/// presence writes, and an over wire's shapes, one of a NUL and U+2028; a
/// voltage report of its cell; a sign-off report whose checked hazard holds
/// a tab; and an empty LVS report. The fields here build each report's
/// bytes, which are the generator's, so that the case is what it says.
#[test]
fn the_python_s_reports_are_written_as_python_writes_them() {
    let worst = [double(1, f64::INFINITY), double(19, 0.0)].concat();
    let over = [
        delimited(12, b"(0, 0)-(1, 1) um"),
        delimited(12, "\0\u{2028}".as_bytes()),
    ]
    .concat();
    let layer = [
        delimited(1, b"m1"),
        delimited(2, &worst),
        delimited(3, &over),
        delimited(4, "\u{e9} \"quoted\"\n".as_bytes()),
        double(5, f64::from_bits(0x7ff8_0000_0000_0000)),
    ]
    .concat();
    let net = [delimited(1, b"vdd"), double(2, -0.0), delimited(3, &layer)].concat();
    let built = [
        (
            "ledare.ElectromigrationReport",
            [
                delimited(1, b"inv"),
                delimited(2, b"gf180mcuD"),
                delimited(8, &net),
            ]
            .concat(),
        ),
        ("ledare.VoltagesReport", delimited(1, b"inv")),
        (
            "ledare.SignoffReport",
            [delimited(1, b"inv"), delimited(7, b"a\tb")].concat(),
        ),
        ("ledare.LvsReport", Vec::new()),
    ];
    let cases = report_text_cases().cases;
    assert_eq!(
        cases
            .iter()
            .map(|case| case.name.as_str())
            .collect::<Vec<_>>(),
        built.iter().map(|(name, _)| *name).collect::<Vec<_>>()
    );
    let descriptors = report_descriptors();
    for (case, (name, bytes)) in cases.iter().zip(built) {
        assert_eq!(bytes, case.report, "{name}");
        assert_eq!(
            text(&descriptors, name, &bytes),
            Ok(case.text.clone()),
            "{name}"
        );
    }
}
