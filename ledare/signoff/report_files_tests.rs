// Tests of the crate `report_files`: a report as text by its own
// descriptors, its refusals, the runfiles and the undeclared outputs.
// report_files_test.py and the parity probe hold the text to Python's
// protobuf on every report of every kind.

use std::ffi::OsString;

use super::*;
use buffa::Message;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FieldDescriptorProto, FileDescriptorProto, FileDescriptorSet,
    field_descriptor_proto::{Label, Type},
};

/// The descriptors of a file of one message, `t.Report`, of a cell and a
/// repeated double.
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
                ],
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
