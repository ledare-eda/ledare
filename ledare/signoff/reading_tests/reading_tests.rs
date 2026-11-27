//! The program's command line before its checks: its files of arguments
//! as ledare/arguments.py's `parse` reads them, and what it refuses.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use super::*;

fn ran(argv: &[&str]) -> Ended {
    let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
    run(&argv)
}

fn said(ended: &Ended) -> (i32, String) {
    (
        ended.status,
        String::from_utf8_lossy(&ended.stderr).into_owned(),
    )
}

/// The main parser's refusal's last line.
fn refusal(ended: &Ended) -> String {
    let (status, words) = said(ended);
    assert_eq!(status, 2, "{words}");
    words.lines().last().unwrap_or_default().to_string()
}

#[test]
fn a_bare_at_names_no_file() {
    // Refused before any file is found, as arguments.py's `parse` refuses
    // it, whatever its place.
    assert_eq!(
        refusal(&ran(&["@_main/no/such/file", "@"])),
        "reading: error: @ names no file of arguments: give its path, @<rlocation>"
    );
}

#[test]
fn a_file_of_arguments_that_the_runfiles_dont_hold_is_raised() {
    assert_eq!(
        said(&ran(&["lvs", "@_main/no/such/file"])),
        (
            1,
            "FileNotFoundError: _main/no/such/file is not in the runfiles\n".to_string()
        )
    );
    assert_eq!(
        said(&ran(&["@_main/a/../b"])),
        (
            1,
            "ValueError: path is not normalized: \"_main/a/../b\"\n".to_string()
        )
    );
}

#[test]
fn what_the_program_refuses() {
    let argv = vec![OsString::from_vec(b"lvs\xff".to_vec())];
    assert_eq!(
        refusal(&run(&argv)),
        "reading: error: an argument isn't UTF-8: lvs\\udcff"
    );
    assert!(
        refusal(&ran(&["voltages", "--report=r", "--block=b"])).ends_with(
            "voltages's test runs ledare/signoff/reading.py, not this program, until \
             proposals/layout_in_rust.md's step 16i-11 ports it"
        )
    );
    assert_eq!(
        refusal(&ran(&["lvs"])),
        "reading lvs: error: the following arguments are required: --report, --netgen_report"
    );
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> std::path::PathBuf {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A file of arguments whose first line names another, refused.
#[test]
fn a_file_of_arguments_names_no_other() {
    let at = directory("nested");
    let file = at.join("arguments");
    std::fs::write(&file, "@nested\nlvs\n").unwrap();
    assert_eq!(
        refusal(&ran(&[&format!("@{}", file.display())])),
        "reading: error: @nested: a file of arguments names no other in this program"
    );
}

/// A test that fails exits 1, saying why, after its report; one that
/// passes exits 0.
#[test]
fn a_failing_test_exits_one() {
    use buffa::Message;
    let at = directory("failing");
    let netgen = at.join("lvs.report");
    std::fs::write(&netgen, b"netgen\n").unwrap();
    for (matching, status) in [(false, 1), (true, 0)] {
        let report = lvs_report_rust_proto::ledare::LvsReport {
            cell: "inv".to_string(),
            pdk: "sky130A".to_string(),
            result: "Netlists do not match.".to_string(),
            netlists_match: matching,
            properties_match: true,
            ..Default::default()
        };
        let path = at.join("lvs_report.binpb");
        std::fs::write(&path, report.encode_to_vec()).unwrap();
        let file = at.join("arguments");
        std::fs::write(
            &file,
            format!(
                "lvs\n--report={}\n--netgen_report={}\n",
                path.display(),
                netgen.display()
            ),
        )
        .unwrap();
        let ended = ran(&[&format!("@{}", file.display())]);
        assert_eq!(ended.status, status);
        let said = String::from_utf8(ended.stdout).unwrap();
        assert!(said.starts_with("Report: "), "{said}");
        let lines: Vec<&str> = said.lines().skip(1).collect();
        let mut expected = vec!["LVS of inv on sky130A: Netlists do not match."];
        if !matching {
            expected.push("See netgen's report, lvs.report in the test's outputs");
        }
        assert_eq!(lines, expected);
    }
}

/// Each of the commands of step 16i-11b judged by its own check: its report
/// written by its own name.
#[test]
fn symmetry_and_matching_are_judged_by_their_checks() {
    use buffa::Message;
    let at = directory("judged");
    let symmetry = at.join("symmetry.binpb");
    let report = symmetry_report_rust_proto::ledare::SymmetryReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        ..Default::default()
    };
    std::fs::write(&symmetry, report.encode_to_vec()).unwrap();
    let matching = at.join("matching.binpb");
    let report = matching_report_rust_proto::ledare::MatchingReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        ..Default::default()
    };
    std::fs::write(&matching, report.encode_to_vec()).unwrap();
    for (command, report) in [("symmetry", &symmetry), ("matching", &matching)] {
        let ended = ran(&[command, &format!("--report={}", report.display())]);
        let (status, stdout) = (ended.status, String::from_utf8(ended.stdout).unwrap());
        let first = stdout.lines().next().unwrap_or_default();
        assert!(
            first.starts_with("Report: ") && first.ends_with(&format!("/{command}_report.txtpb")),
            "{command}: {status} {stdout}"
        );
    }
}
