// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the guard rings' findings, by gf180mcuD's
//! list: the report that the sign-off program wrote of rings whose n-ring
//! leaves room within it for another row of contacts, on gf180mcuD
//! (guard_rings_fixtures.py, `gap`). It fails, but where the block declines
//! the room; a decline of a room that doesn't fall short is refused. The
//! judge judges the guard rings' entry alone, so the fixture's other
//! hazards' shortfalls, its rows' unbutted sources and the Us of its rings'
//! outlines, are other entries', which these runs skip. The check's own
//! tests are guard_rings_fixtures_test.rs's, on the fixtures, and the
//! program's reports of them are the golden test's.

use report_rust_proto::ledare::SignoffReport;
use signoff_verdicts::{Item, Judge, Verdict};

const PACKAGE: &str = "ledare/signoff/guard_rings";
const HAZARD: &str = "guard_rings";

fn report() -> SignoffReport {
    signoff_fixtures::report(PACKAGE, "gap_gf180mcuD")
}

/// The guard rings' shortfalls of the fixture that aren't the subject, its
/// rings' metal at its least, each with no `at_most`, as the check's items
/// of its other shortfalls are listed.
fn widths(found: &SignoffReport) -> Vec<String> {
    let mut items: Vec<String> = found
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD && f.item.ends_with(" width"))
        .filter(|f| answers_reading::falls_short(f))
        .map(|f| f.item.clone())
        .collect();
    items.sort();
    items.dedup();
    items
}

/// The judge of the fixture's guard rings, the target listing its widths'
/// shortfalls and `rooms`.
fn judged(test: &str, rooms: &[Item<'_>]) -> Verdict {
    let judge = Judge::new(test, "gf180mcuD");
    let found = report();
    let widths = widths(&found);
    let mut items: Vec<Item<'_>> = widths
        .iter()
        .map(|item| (item.as_str(), None, "not the subject"))
        .collect();
    items.extend_from_slice(rooms);
    let listed = judge.listed(HAZARD, &items);
    judge.judge_one(&found, HAZARD, &[listed])
}

#[test]
fn an_undeclined_room_fails() {
    let verdict = judged("undeclined", &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(words.contains("guard_rings: nring: top room"), "{words}");
}

#[test]
fn a_declined_room_passes() {
    let verdict = judged("declined", &[("nring: top room", None, "a test's")]);
    assert_eq!(verdict.status, 0, "{}", verdict.words());
    assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.words());
}

#[test]
fn a_stale_decline_is_refused() {
    let verdict = judged(
        "stale",
        &[
            ("nring: top room", None, "a test's"),
            ("nring: left room", None, "a stale one"),
        ],
    );
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(words.contains("guard_rings's nring: left room"), "{words}");
    assert!(words.contains("doesn't fall short"), "{words}");
}
