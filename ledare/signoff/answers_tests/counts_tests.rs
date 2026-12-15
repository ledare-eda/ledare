// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off report's shortfalls as a sweep counts them.

use std::ffi::OsString;

use buffa::DecodeOptions;
use report_rust_proto::ledare::SignoffFinding;

use super::*;

fn finding(hazard: &str, item: &str, limit: f64, ratio: f64) -> SignoffFinding {
    SignoffFinding {
        hazard: hazard.into(),
        item: item.into(),
        limit,
        ratio,
        ..Default::default()
    }
}

/// Each finding that falls short, by its hazard and item, once, in the
/// order first found: over its figure; of a figure that the value must
/// reach, at it too, unless the value may be at it; of a rule that states
/// no figure, any.
#[test]
fn the_findings_that_fall_short_once_each() {
    let report = SignoffReport {
        findings: vec![
            finding("tap_distance", "M3", 1.0, 1.5),
            finding("tap_distance", "M4", 1.0, 1.0),
            finding("tap_distance", "M3", 1.0, 2.0),
            SignoffFinding {
                at_least: true,
                ..finding("guard_rings", "M1", 1.0, 1.0)
            },
            SignoffFinding {
                at_least: true,
                may_equal: true,
                ..finding("guard_rings", "M2", 1.0, 1.0)
            },
            finding("well_bias", "X1", 0.0, 0.0),
            finding("well_bias", "X2", 1.0, 0.5),
        ],
        ..Default::default()
    };
    assert_eq!(
        keys(&report),
        ["tap_distance: M3", "guard_rings: M1", "well_bias: X1"]
    );
}

/// The mode writes the keys of the report at `--report` to `--out`,
/// printing nothing; a check that isn't the sign-off checks' refused.
#[test]
fn the_mode_writes_its_file() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let report = root.join("signoff_report.binpb");
    let out = root.join("shortfalls.binpb");
    let given = SignoffReport {
        findings: vec![finding("tap_distance", "M3", 1.0, 1.5)],
        ..Default::default()
    };
    std::fs::write(&report, given.encode_to_vec()).unwrap();
    let run = |check: &str| {
        let argv: Vec<OsString> = [
            "counts".to_string(),
            format!("--check={check}"),
            format!("--report={}", report.display()),
            format!("--out={}", out.display()),
        ]
        .iter()
        .map(OsString::from)
        .collect();
        crate::run(&argv)
    };
    let ended = run("signoff");
    assert_eq!((ended.status, ended.stdout.len()), (0, 0));
    let found: Shortfalls = DecodeOptions::new()
        .decode_from_slice(&std::fs::read(&out).unwrap())
        .unwrap();
    assert_eq!(found.keys, ["tap_distance: M3"]);
    let ended = run("voltages");
    assert_eq!(ended.status, 1);
    assert_eq!(
        String::from_utf8(ended.stderr).unwrap(),
        "ValueError: --check=voltages: not one of the checks whose shortfalls a sweep counts: \
         signoff\n"
    );
}
