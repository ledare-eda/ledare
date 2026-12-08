// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the tap contacts' findings, by
//! gf180mcuD's list, which gives the check a guideline's basis: the report
//! that the sign-off program wrote of the inverter of Ledare's layout tests
//! on gf180mcuD, held to 99 % of its channels' area, where both its regions
//! fall short (tap_contacts_fixtures.py, `lu7`). It passes exactly where the
//! target lists both within their `at_most`, the worst ratio of the figure
//! to the value that it accepts. The judge judges the tap contacts' entry
//! alone, so the fixture's single cuts are the redundant cuts' entry's,
//! which these runs skip. The check's own tests are
//! tap_contacts_fixtures_test.rs's, on the fixtures, and the program's
//! reports of them are the golden test's.

use std::collections::BTreeMap;

use report_rust_proto::ledare::SignoffReport;
use signoff_verdicts::{Judge, Verdict};

const PACKAGE: &str = "ledare/signoff/tap_contacts";
const HAZARD: &str = "tap_contacts";

fn report() -> SignoffReport {
    signoff_fixtures::report(PACKAGE, "lu7_gf180mcuD")
}

/// Each region's ratio of the figure to its value.
fn ratios(found: &SignoffReport) -> BTreeMap<String, f64> {
    found
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .map(|f| (f.item.clone(), f.ratio))
        .collect()
}

/// The judge of the fixture's tap contacts, the target listing each region
/// of `listed` with an `at_most` of its ratio and `more`, to three decimals.
fn judged(test: &str, listed: &[(&str, f64)]) -> Verdict {
    let judge = Judge::new(test, "gf180mcuD");
    let found = report();
    let ratios = ratios(&found);
    let items: Vec<_> = listed
        .iter()
        .map(|&(item, more)| {
            let at_most: f64 = format!("{:.3}", ratios[item] + more).parse().unwrap();
            (item, Some(at_most), "a test's")
        })
        .collect();
    let listed = judge.listed(HAZARD, &items);
    judge.judge_one(&found, HAZARD, &[listed])
}

/// The fixture is what the verdicts below read: both regions fall short of
/// 99 %.
#[test]
fn both_regions_fall_short() {
    let ratios = ratios(&report());
    assert_eq!(
        ratios.keys().collect::<Vec<_>>(),
        ["n-well of MP", "substrate"]
    );
    assert!(ratios.values().all(|ratio| *ratio > 1.0), "{ratios:?}");
}

#[test]
fn it_passes_when_each_is_listed_within_its_at_most() {
    let verdict = judged("within", &[("n-well of MP", 0.01), ("substrate", 0.01)]);
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(words.contains("of at least 99 %, the figure"), "{words}");
    assert!(
        words.contains("(GF180MCU design manual, 14.3.1 (LU.7), a guideline)"),
        "{words}"
    );
}

#[test]
fn an_unlisted_shortfall_fails() {
    let verdict = judged("unlisted", &[("substrate", 0.01)]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(words.contains("tap_contacts: n-well of MP: "), "{words}");
    assert!(
        words.contains("which guideline_declines doesn't list on gf180mcuD"),
        "{words}"
    );
}

#[test]
fn one_beyond_its_at_most_fails() {
    let verdict = judged("beyond", &[("substrate", -0.01), ("n-well of MP", 0.01)]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("that guideline_declines accepts on gf180mcuD"),
        "{words}"
    );
}
