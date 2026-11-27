//! The checks' files and failures as reading.py's: what a report's file
//! and a listing's raise, of their Python classes and words, and netgen's
//! report copied as `shutil.copyfile` copies it.

use std::path::PathBuf;

use super::*;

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
        listing_failure(Failure::Value(b"--listed names x twice".to_vec())),
        Raised::new("ValueError", "--listed names x twice")
    );
    assert_eq!(
        listing_failure(Failure::Unreadable {
            words: b"cannot read".to_vec(),
            cause: raised.clone(),
            check: b"c".to_vec(),
            rlocation: b"r".to_vec(),
        }),
        Raised::new("ValueError", "cannot read")
    );
    assert_eq!(
        listing_failure(Failure::Corrupt {
            words: b"corrupt".to_vec(),
            decode: String::new(),
            check: b"c".to_vec(),
            path: b"p".to_vec(),
        }),
        Raised::new("ValueError", "corrupt")
    );
}

/// A listing's file read by its reader: an OSError's words kept, as
/// listing.py takes them; another error let through.
#[test]
fn a_listing_s_file_is_read_as_listing_py_reads_it() {
    let mut read = reader();
    let Err(unread) = read(b"_main/no/such/listing") else {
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
        Some(b"_main/no/such/listing is not in the runfiles".to_vec())
    );
    let Err(unread) = read(b"_main/a/../b") else {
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
        read_report::<LvsReport>(rlocation, "LvsReport", cell)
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
            format!("[Errno 21] Is a directory: '{directory}'")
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
    write_report(&report, "LvsReport", &path, &mut out).expect("written");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "cell: \"inv\"\n");
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("Report: {}\n", path.display())
    );
    let raised = write_report(&report, "LvsReport", &at, &mut Vec::new()).unwrap_err();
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
            format!(
                "PosixPath('{0}') and PosixPath('{0}') are the same file",
                source.display()
            )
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
                "[Errno 2] No such file or directory: '{}'",
                at.join("missing").display()
            )
        ))
    );
}

/// The hot carrier test of a report whose findings are over their figure
/// and listed nowhere: its problems after a blank line, then what the
/// target would list, scoped to the target's own name, of its label.
#[test]
fn a_failing_hot_carrier_test_says_what_to_list() {
    use buffa::Message;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarrierPoint,
    };
    let found = |item: &str, value: f64| HotCarrierFinding {
        item: item.into(),
        value,
        beyond_v: value - 0.003,
        limit: 1.815,
        ratio: value / 1.815,
        over: true,
        current_ua: 50.0,
        estimates: vec!["estimated_hot_carriers".into()],
        ..Default::default()
    };
    let mut device = HotCarrierDevice {
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        length_um: 0.28,
        width_um: 1.0,
        forward: vec![HotCarrierPoint {
            current_ua: 50.0,
            volts: 3.0,
            beyond_v: 2.997,
            state: "cycling".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    *device.drain.get_or_insert_default() = found("M1: V_DS", 3.0);
    let report = HotCarriersReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the activity cycling".into()],
        guideline: true,
        activities: vec!["cycling".into()],
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 1,
        devices: vec![device],
        estimated: vec![EstimatedFigure {
            hazard: "hot_carriers".into(),
            field: "drain".into(),
            estimate: "estimated_hot_carriers".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = directory("hot_carriers");
    let path = at.join("report.binpb");
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let args = crate::command::parse(
        "reading",
        &[
            "hot_carriers".to_string(),
            format!("--report={}", path.display()),
            "--block=//blocks/toy:target".to_string(),
        ],
    )
    .expect("parsed");
    let mut out = Vec::new();
    assert_eq!(hot_carriers(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    assert!(
        said.contains("\n\nThe hot carrier check fails:\n  "),
        "{said}"
    );
    assert!(said.contains("target: \"target\""), "{said}");
    assert!(!said.contains("//blocks/toy"), "{said}");
}
