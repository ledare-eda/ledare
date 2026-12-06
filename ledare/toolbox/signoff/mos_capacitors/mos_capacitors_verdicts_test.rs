// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the MOS capacitors' findings, by
//! gf180mcuD's list, which gives the check a guideline's basis: the report
//! that the sign-off program wrote of the circuit alone of two capacitors,
//! together a tenth over the estimate's figure on gf180mcuD
//! (mos_capacitors_fixtures.py, `two_caps`). It fails, but where the target
//! lists the item, or declines the estimate, which leaves the hazard
//! unjudged. Each PDK's filled answer and the judge of a finding against
//! the tests' own figure are mos_capacitors_test.py's; the check's own
//! tests are mos_capacitors_fixtures_test.rs's, on the fixtures, and the
//! program's reports of them are the golden test's.

use report_rust_proto::ledare::SignoffReport;
use signoff_verdicts::{Judge, Verdict};

const PACKAGE: &str = "ledare/toolbox/signoff/mos_capacitors";
const HAZARD: &str = "mos_capacitor_area";

fn report() -> SignoffReport {
    signoff_fixtures::circuit_report(PACKAGE, "two_caps_gf180mcuD")
}

/// The judge of the MOS capacitors of the report, the judge's arguments of
/// the entry given by `arguments` of the test's runs.
fn judged(test: &str, arguments: impl FnOnce(&Judge) -> Vec<String>) -> Verdict {
    let judge = Judge::new(test, "gf180mcuD");
    let arguments = arguments(&judge);
    judge.judge_one(&report(), HAZARD, &arguments)
}

/// The fixture is what the verdicts below read: one finding, a tenth over
/// the estimate's figure.
#[test]
fn the_two_exceed_the_estimate() {
    let found = report();
    let ratios: Vec<f64> = found
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .map(|f| f.ratio)
        .collect();
    let [ratio] = ratios[..] else {
        panic!("{ratios:?}");
    };
    assert!((ratio - 1.1).abs() < 0.005, "{ratio}");
}

#[test]
fn an_unlisted_shortfall_fails() {
    let verdict = judged("unlisted", |_| Vec::new());
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("mos_capacitor_area: MOS capacitors:"),
        "{words}"
    );
    assert!(
        words.contains("which guideline_declines doesn't list on gf180mcuD"),
        "{words}"
    );
}

#[test]
fn a_listed_one_passes() {
    let verdict = judged("listed", |judge| {
        vec![judge.listed(HAZARD, &[("MOS capacitors", Some(1.2), "a test's")])]
    });
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(words.contains("known, at most 1.2: a test's"), "{words}");
}

#[test]
fn a_decline_leaves_it_unjudged() {
    let verdict = judged("declined", |judge| {
        vec![judge.declined("estimated_mos_capacitor_area", "a test's decline")]
    });
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(words.contains("mos_capacitor_area: declined"), "{words}");
    assert!(words.contains("declined: a test's decline"), "{words}");
}
