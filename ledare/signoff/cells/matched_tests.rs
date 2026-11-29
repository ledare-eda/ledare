// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched cuts' answers given as data, as the matched cuts' Python tests
//! gave them its own held cuts, which the modules' Python path held alone until
//! the Rust path read them: the statements' counts of the cuts that they waive,
//! the device that holds a cut, a finding's words, and a strip's error.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn cut(owners: &[&str], x: i64) -> MatchedCut {
    MatchedCut {
        device: owners[0].to_string(),
        layer: "via1".to_string(),
        rect: rect(x, 0, x + 260, 260),
        net: "rail".to_string(),
        owners: owners.iter().map(|o| o.to_string()).collect(),
    }
}

fn declined(devices: &[&str]) -> Declined {
    Declined {
        path: String::new(),
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: "a test's".to_string(),
    }
}

/// The rail's via1, served by M1 and M3, declined by two statements, M1
/// and M2's and M3 and M4's: waived only as both stand, it counts for each
/// (as the matched cuts' Python test
/// `test_a_cut_that_two_statements_waive_counts_for_both` held the via alone).
/// A cut that meets its figure counts for none, nor one served by a device
/// that no statement declines, nor a cut twice where two conductors fall
/// short of it.
#[test]
fn a_cut_that_two_statements_waive_counts_for_both() {
    let statements = [declined(&["M1", "M2"]), declined(&["M3", "M4"])];
    let measured: Vec<Measured> = vec![
        (cut(&["M1", "M3"], 0), "m1".to_string(), 60, 20),
        (cut(&["M1", "M3"], 0), "m2".to_string(), 60, 10),
        (cut(&["M1"], 1000), "m1".to_string(), 60, 60),
        (cut(&["M2", "M5"], 2000), "m1".to_string(), 60, 0),
    ];
    assert_eq!(stated_counts(&statements, &measured), [1, 1]);
}

/// The device that holds a cut: the first of its owners that no statement
/// declines, and a cut waived only where every owner is declined.
#[test]
fn a_cut_is_held_by_its_first_undeclined_owner() {
    let excluded: HashSet<String> = ["M1".to_string()].into();
    let shared = cut(&["M1", "M3"], 0);
    assert_eq!(held_by(&shared, &excluded), "M3");
    assert!(!waived(&shared, &excluded));
    assert!(waived(&cut(&["M1"], 0), &excluded));
}

/// A finding's words and place: an enclosure in um as Python's `:g` writes
/// it, or a conductor that doesn't cover the cut; the centre rounded down.
#[test]
fn a_finding_says_its_enclosure() {
    let hazard = MatchedCuts::default();
    let found = finding(
        "M1: via1".to_string(),
        3.0,
        20,
        60,
        "m1",
        &cut(&["M1"], 1),
        &hazard,
    );
    assert_eq!(
        found.context,
        "m1 reaches 0.02 um past a via1 on its narrowest side"
    );
    assert_eq!((found.x_um, found.y_um), (Some(0.131), Some(0.13)));
    assert_eq!((found.value, found.limit), (0.02, 0.06));
    let none = finding(
        "M1: via1".to_string(),
        f64::INFINITY,
        -1,
        60,
        "m2",
        &cut(&["M1"], 0),
        &hazard,
    );
    assert_eq!(none.context, "m2 doesn't cover a via1");
    assert_eq!(none.value, 0.0);
}

#[test]
fn a_strip_error_names_each_missing_strip() {
    let error = StripError {
        cell: "top".to_string(),
        problems: vec![
            "R1: no rpoly strip".to_string(),
            "R2: no rpoly strip".to_string(),
        ],
    };
    assert_eq!(
        error.to_string(),
        "top: its matched resistors' strips aren't found:\n  R1: no rpoly strip\n  R2: no rpoly strip"
    );
    // A ValueError in Python's words, as the deleted StripError was one.
    let words = error.to_string();
    assert_eq!(Failure::Strips(error).python(), ("ValueError", words));
}
