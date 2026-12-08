// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the matched cuts' statements, by each
//! PDK's list: the reports that the sign-off program wrote of a matched pair
//! whose least enclosures the block states, named or as every matched
//! device, on sky130A, and of two matched groups declined in two statements,
//! whose shared via1 counts for both, on gf180mcuD (matched_cuts_fixtures.py,
//! `declined_named`, `declined_all` and `quad_both`), which pass; and
//! statements that waive nothing, which fail. The check's own tests are
//! matched_cuts_fixtures_test.rs's, on the fixtures, and the program's reports
//! of them are the golden test's.

use report_rust_proto::ledare::{SignoffReport, StatedMatchedCuts};
use signoff_verdicts::{Judge, Verdict};

const PACKAGE: &str = "ledare/signoff/matched_cuts";
const HAZARD: &str = "matched_cuts";

/// The report that the program wrote of `fixture`, "<case>_<pdk>".
fn report(fixture: &str) -> SignoffReport {
    signoff_fixtures::report(PACKAGE, fixture)
}

/// The judge of the matched cuts of `report`, nothing listed.
fn judged(test: &str, report: &SignoffReport) -> Verdict {
    Judge::new(test, &report.pdk).judge_one(report, HAZARD, &[])
}

/// A report of the toy cell `cell` on `pdk` whose check ran, of the
/// statements `stated` alone.
fn stated(cell: &str, pdk: &str, stated: Vec<StatedMatchedCuts>) -> SignoffReport {
    SignoffReport {
        cell: cell.into(),
        pdk: pdk.into(),
        checked: vec![HAZARD.into()],
        stated_matched_cuts: stated,
        ..Default::default()
    }
}

/// A statement of `devices`, placed at `path`, that waives `cuts`.
fn statement(path: &str, devices: &[&str], cuts: i32, why: &str) -> StatedMatchedCuts {
    StatedMatchedCuts {
        path: path.into(),
        devices: devices.iter().map(|d| (*d).into()).collect(),
        cuts,
        why: why.into(),
        ..Default::default()
    }
}

/// The pair that the block states keeps its least enclosures, named or as
/// every matched device: the report states its cuts, which the judge takes
/// as the block's answer.
#[test]
fn a_declined_pair_is_the_block_s_answer() {
    for fixture in ["declined_named_sky130A", "declined_all_sky130A"] {
        let found = report(fixture);
        let [record] = &found.stated_matched_cuts[..] else {
            panic!("{fixture}: {:?}", found.stated_matched_cuts);
        };
        assert!(record.cuts > 0, "{fixture}");
        let verdict = judged(fixture, &found);
        assert_eq!(verdict.problems(HAZARD), Vec::<&str>::new(), "{fixture}");
        assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.said);
    }
}

/// The judge refuses each statement on its own that waives no cut, as a
/// listing that names nothing that falls short: of two with the same
/// reason, in two placed blocks, the one that waives none though the other
/// waives three; and one that names no device.
#[test]
fn a_statement_that_declines_nothing_fails() {
    let found = stated(
        "toy",
        "sky130A",
        vec![
            statement("X1", &["X1:M1", "X1:M2"], 0, "a test's"),
            statement("X2", &["X2:M1", "X2:M2"], 3, "a test's"),
            statement("", &[], 0, "nothing named"),
        ],
    );
    let verdict = judged("nothing", &found);
    let problems = verdict.problems(HAZARD);
    assert_eq!(verdict.status, 1, "{problems:?}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{problems:?}");
    let [stale, empty] = problems[..] else {
        panic!("{problems:?}");
    };
    assert!(
        stale.contains("no_matched_enclosures of X1 (X1:M1, X1:M2) waives no"),
        "{stale}"
    );
    assert!(
        empty.contains("(no matched device) waives no cut"),
        "{empty}"
    );
}

/// Two groups whose sources a rail joins, declined in two statements: the
/// via1 on the rail, waived only as both stand, counts for each, one cut
/// each where it is the only cut that falls short, which the check's tests
/// hold of the program's statements (matched_cuts_fixtures_test.rs): the
/// judge refuses neither; nor the program's statements of the groups, each
/// its own cuts and the via.
#[test]
fn a_cut_that_two_statements_waive_counts_for_both() {
    let alone = stated(
        "quad",
        "gf180mcuD",
        vec![
            statement("", &["M1", "M2"], 1, "a test's"),
            statement("", &["M3", "M4"], 1, "a test's"),
        ],
    );
    let verdict = judged("alone", &alone);
    assert_eq!(
        verdict.problems(HAZARD),
        Vec::<&str>::new(),
        "{}",
        verdict.said
    );
    assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.said);
    let found = report("quad_both_gf180mcuD");
    let devices: Vec<&[String]> = found
        .stated_matched_cuts
        .iter()
        .map(|s| s.devices.as_slice())
        .collect();
    assert_eq!(devices, [["M1", "M2"], ["M3", "M4"]]);
    let verdict = judged("quad_both", &found);
    assert_eq!(
        verdict.problems(HAZARD),
        Vec::<&str>::new(),
        "{}",
        verdict.said
    );
    assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.said);
}
