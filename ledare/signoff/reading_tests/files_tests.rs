// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A tests' program's files and failures as reading.py's: what a report's
//! file and a listing's raise, of their Python classes and words, and
//! netgen's report copied as `shutil.copyfile` copies it.

use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use lvs_report_rust_proto::ledare::LvsReport;

use super::*;

/// The descriptors of LVS's report, which the tests read and write, of the
/// test's data.
fn descriptors() -> Vec<u8> {
    let path = std::env::var("TESTS_PROGRAM_TEST_DESCRIPTORS").expect("the test's descriptors");
    std::fs::read(path).expect("the test's descriptors read")
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

#[test]
fn a_raised_error_is_its_traceback_s_last_line() {
    assert_eq!(
        Raised::new("ValueError", "x").line(),
        "ValueError: x".to_string()
    );
    assert_eq!(Raised::new("ValueError", "").line(), "ValueError");
}

/// Which classes listing.py takes as OSErrors, its reader's words kept.
#[test]
fn an_os_error_is_python_s() {
    for class in [
        "OSError",
        "FileNotFoundError",
        "PermissionError",
        "IsADirectoryError",
    ] {
        assert!(an_os_error(class), "{class}");
    }
    for class in ["ValueError", "UnicodeDecodeError", "TypeError"] {
        assert!(!an_os_error(class), "{class}");
    }
}

/// A listing's refusals as listing.py raised them: its ValueError's words,
/// of a refusal, of a file that couldn't be read and of one that doesn't
/// decode, and what its reader raised else, as it is.
#[test]
fn a_listing_s_failure_is_listing_py_s() {
    let raised = Raised::new("ValueError", "path is not normalized: \"a/../b\"");
    assert_eq!(listing_failure(Failure::Raised(raised.clone())), raised);
    assert_eq!(
        listing_failure(Failure::Value("--listed names x twice".to_string())),
        Raised::new("ValueError", "--listed names x twice")
    );
    assert_eq!(
        listing_failure(Failure::Unreadable {
            words: "cannot read".to_string(),
            cause: raised.clone(),
            check: "c".to_string(),
            rlocation: "r".to_string(),
        }),
        Raised::new("ValueError", "cannot read")
    );
    assert_eq!(
        listing_failure(Failure::Corrupt {
            words: "corrupt".to_string(),
            decode: String::new(),
            check: "c".to_string(),
            path: "p".to_string(),
        }),
        Raised::new("ValueError", "corrupt")
    );
}

/// A listing's file read by its reader: an OSError's words kept, as
/// listing.py takes them; another error let through.
#[test]
fn a_listing_s_file_is_read_as_listing_py_reads_it() {
    let mut read = reader();
    let Err(unread) = read("_main/no/such/listing") else {
        panic!("a file that isn't there");
    };
    assert_eq!(
        unread.cause,
        Raised::new(
            "FileNotFoundError",
            "_main/no/such/listing is not in the runfiles"
        )
    );
    assert_eq!(
        unread.words,
        Some("_main/no/such/listing is not in the runfiles".to_string())
    );
    let Err(unread) = read("_main/a/../b") else {
        panic!("a path that isn't normalized");
    };
    assert_eq!(unread.cause.class, "ValueError");
    assert_eq!(unread.words, None);
}

/// A report that isn't there, isn't one, or names no cell, as
/// report_files.py's `read_report` raised it.
#[test]
fn a_report_is_read_as_read_report_reads_it() {
    fn cell(r: &LvsReport) -> &str {
        r.cell.as_str()
    }
    let refused = |rlocation: &str| {
        read_report::<LvsReport>(&descriptors(), rlocation, "LvsReport", cell)
            .map(|_| ())
            .unwrap_err()
    };
    assert_eq!(
        refused("_main/no/report"),
        Raised::new(
            "FileNotFoundError",
            "_main/no/report is not in the runfiles"
        )
    );
    let at = directory("reports");
    let corrupt = at.join("corrupt");
    std::fs::write(&corrupt, b"\xff\xff").unwrap();
    let empty = at.join("empty");
    std::fs::write(&empty, b"").unwrap();
    let corrupt = corrupt.to_str().unwrap().to_string();
    let empty = empty.to_str().unwrap().to_string();
    assert_eq!(
        refused(&corrupt),
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.LvsReport'"
        )
    );
    assert_eq!(
        refused(&empty),
        Raised::new(
            "ValueError",
            format!("{empty} is no LvsReport: it names no cell")
        )
    );
    let directory = at.to_str().unwrap().to_string();
    assert_eq!(
        refused(&directory),
        Raised::new(
            "IsADirectoryError",
            format!("{directory}: Is a directory (os error 21)")
        )
    );
}

/// A report written as textproto, said; the OSError of a place that can't
/// hold it.
#[test]
fn a_report_is_written_as_write_report_writes_it() {
    let at = directory("written");
    let report = LvsReport {
        cell: "inv".to_string(),
        ..LvsReport::default()
    };
    let mut out = Vec::new();
    let path = at.join("lvs_report.txtpb");
    write_report(&descriptors(), &report, "LvsReport", &path, &mut out).expect("written");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "cell: \"inv\"\n");
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("Report: {}\n", path.display())
    );
    let raised =
        write_report(&descriptors(), &report, "LvsReport", &at, &mut Vec::new()).unwrap_err();
    assert_eq!(raised.class, "IsADirectoryError");
}

/// netgen's report copied as `shutil.copyfile` copies it: the same file,
/// a named pipe, and a source that can't be read refused in its words.
#[test]
fn a_file_is_copied_as_copyfile_copies_it() {
    let at = directory("copies");
    let source = at.join("lvs.report");
    std::fs::write(&source, b"netgen\n").unwrap();
    let copy = at.join("copy");
    copyfile(&source, &copy).expect("copied");
    assert_eq!(std::fs::read(&copy).unwrap(), b"netgen\n");
    assert_eq!(
        copyfile(&source, &source),
        Err(Raised::new(
            "shutil.SameFileError",
            format!("{0} and {0} are the same file", source.display())
        ))
    );
    let pipe = at.join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    if made.is_ok_and(|status| status.success()) {
        assert_eq!(
            copyfile(&pipe, &copy),
            Err(Raised::new(
                "shutil.SpecialFileError",
                format!("`{}` is a named pipe", pipe.display())
            ))
        );
    }
    assert_eq!(
        copyfile(&at.join("missing"), &copy),
        Err(Raised::new(
            "FileNotFoundError",
            format!(
                "{}: No such file or directory (os error 2)",
                at.join("missing").display()
            )
        ))
    );
}

/// `undeclared_outputs` returns `TEST_UNDECLARED_OUTPUTS_DIR` as given without
/// `pathlib` normalization (no stripping `//./`).
#[test]
fn undeclared_outputs_keeps_path_as_given() {
    let at = directory("outputs_raw");
    let raw = format!("{}//./", at.display());
    let previous = std::env::var_os("TEST_UNDECLARED_OUTPUTS_DIR");
    // SAFETY: tests_program_rust_test runs with `--test-threads=1`.
    unsafe { std::env::set_var("TEST_UNDECLARED_OUTPUTS_DIR", &raw) };
    let found = undeclared_outputs();
    // SAFETY: tests_program_rust_test runs with `--test-threads=1`.
    unsafe {
        match previous {
            Some(value) => std::env::set_var("TEST_UNDECLARED_OUTPUTS_DIR", value),
            None => std::env::remove_var("TEST_UNDECLARED_OUTPUTS_DIR"),
        }
    }
    assert_eq!(
        found.as_ref().map(|p| p.as_os_str().as_bytes()),
        Ok(raw.as_bytes())
    );
}
