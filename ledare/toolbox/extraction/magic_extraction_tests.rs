// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the crate `magic_extraction`: the feedback of a run of a fake
//! Magic, read as Magic saves it. Magic's own is in the tests of layouts
//! that it warns of (//ledare/layout/stick/cases:dummy_switches_check_test_*).

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Two entries as Magic 8.3.703 saved them, one's words over two lines, one
/// with quotes; and one that says nothing of the netlist.
const FEEDBACK: &str = "\
box 200 -1000 260 1400
feedback add \"device missing 1 terminal;
 connecting remainder to node vss\" pale
box 953 11399 955 11401
feedback add \"Label \\\"clkb\\\" attached to more than one unconnected node: m3_954_11400#\" pale
box -100 185 100 200
feedback add \"Could not determine device boundary\" pale
";

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A run in `at` of a Magic that runs `body`.
fn run(at: &Path, body: &str) -> Result<Extracted, Failure> {
    let magic = at.join("magic");
    std::fs::write(&magic, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&magic, std::fs::Permissions::from_mode(0o755)).unwrap();
    extract(
        &magic,
        &[],
        Path::new("/pdk"),
        "m.rc",
        b"extract all",
        Path::new("/g.gds"),
        at,
    )
}

/// What stopped a run, its words.
fn stopped(found: Result<Extracted, Failure>) -> String {
    match found.expect_err("stopped") {
        Failure::Tool(error) => error.0,
        Failure::Raised(raised) => panic!("{raised}"),
    }
}

/// A Magic that loads a cell, prints that it has `count` entries at 5 nm a
/// unit, less what its scale's float leaves out, and saves `feedback`.
fn saving(at: &Path, count: usize, feedback: &str) -> String {
    let source = at.join("source");
    std::fs::write(&source, feedback).unwrap();
    format!(
        "echo 'LEDARE CELL top'\necho 'LEDARE SCALE 0.005'\n\
         echo 'LEDARE FEEDBACK {count} 0.004999999888241291'\ncat {} > feedback.txt",
        source.display()
    )
}

#[test]
fn each_entry_is_a_warning_at_its_place_but_the_harmless() {
    let at = directory("warnings");
    let found = run(&at, &saving(&at, 3, FEEDBACK)).expect("extracted");
    assert_eq!(found.cell, "top");
    assert_eq!(found.lines[1], "SCALE 0.005");
    assert_eq!(
        found.warnings,
        [
            Warning {
                text: "device missing 1 terminal; connecting remainder to node vss".to_string(),
                box_nm: [1000, -5000, 1300, 7000],
            },
            Warning {
                text: "Label \"clkb\" attached to more than one unconnected node: m3_954_11400#"
                    .to_string(),
                box_nm: [4765, 56995, 4775, 57005],
            },
        ]
    );
    assert_eq!(
        found.warnings[0].to_string(),
        "device missing 1 terminal; connecting remainder to node vss, at (1, -5) to (1.3, 7) um"
    );
    // The feedback is saved after the caller's script.
    let script = std::fs::read_to_string(at.join("script.tcl")).unwrap();
    assert_eq!(
        script,
        "extract all\nputs \"LEDARE FEEDBACK [feedback count] [cif scale out]\"\n\
         feedback save feedback.txt\n\nquit -noprompt\n"
    );
    // No entry, an empty file.
    let none = run(&at, &saving(&at, 0, "")).expect("extracted");
    assert_eq!(none.warnings, []);
}

#[test]
fn feedback_that_magic_did_not_save_is_no_absence_of_warnings() {
    let at = directory("unsaved");
    let log = at.join("magic.log");
    // An earlier run's file, which a script that stops before its end leaves.
    std::fs::write(at.join("feedback.txt"), "").unwrap();
    for body in [
        "echo 'LEDARE CELL top'",
        "echo 'LEDARE CELL top'; echo 'LEDARE FEEDBACK 0 0.005'",
    ] {
        assert_eq!(
            stopped(run(&at, body)),
            format!("magic did not extract /g.gds; see {}", log.display())
        );
    }
    // Fewer entries than Magic counted, and text that isn't its own.
    for (count, feedback) in [
        (4, FEEDBACK),
        (1, "box 1 2 3\nfeedback add \"x\" pale\n"),
        (1, "box 1 2 3 4\nfeedback add \"x\n"),
        (1, "?"),
    ] {
        assert_eq!(
            stopped(run(&at, &saving(&at, count, feedback))),
            format!(
                "magic saved unreadable feedback of its extraction of /g.gds; see {}",
                log.display()
            )
        );
    }
    // A GDS of two top cells, which the script leaves at once.
    assert_eq!(
        stopped(run(&at, "echo 'LEDARE TOPS a b'")),
        "/g.gds must have one top cell, not 'a b'"
    );
}
