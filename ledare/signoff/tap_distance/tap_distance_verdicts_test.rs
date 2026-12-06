// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the tap distance's findings, by sky130A's
//! list, which gives the check a rule's basis: the report that the sign-off
//! program wrote of an inverter on sky130A held to 0.5 um, where both its
//! devices fall short (tap_distance_fixtures.py, `at_500`). It passes
//! exactly where the target lists both within their `at_most`. Each run
//! judges the well bias's entry too, which the report holds to the PDK
//! package's estimate. The check's own tests are
//! tap_distance_fixtures_test.rs's, on the fixtures, and the program's reports
//! of them are the golden test's.

use std::collections::BTreeMap;

use report_rust_proto::ledare::SignoffReport;
use signoff_verdicts::{Item, Judge, Verdict};

const PACKAGE: &str = "ledare/signoff/tap_distance";
const HAZARD: &str = "tap_distance";

fn report() -> SignoffReport {
    signoff_fixtures::report(PACKAGE, "at_500_sky130A")
}

/// Each device's ratio of its tap distance to the figure.
fn ratios(found: &SignoffReport) -> BTreeMap<String, f64> {
    found
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .map(|f| (f.item.clone(), f.ratio))
        .collect()
}

/// The judge of the fixture's tap distance and well bias, the target
/// listing under the tap distance each device of `listed` with an `at_most`
/// of its ratio and `more`, to three decimals, and `others`.
fn judged(test: &str, listed: &[(&str, f64)], others: &[Item<'_>]) -> Verdict {
    let judge = Judge::new(test, "sky130A");
    let found = report();
    let ratios = ratios(&found);
    let mut items: Vec<Item<'_>> = listed
        .iter()
        .map(|&(item, more)| {
            let at_most: f64 = format!("{:.3}", ratios[item] + more).parse().unwrap();
            (item, Some(at_most), "a test's")
        })
        .collect();
    items.extend_from_slice(others);
    let listed = judge.listed(HAZARD, &items);
    judge.judge(&found, &[(HAZARD, vec![listed]), ("well_bias", Vec::new())])
}

/// The fixture is what the verdicts below read: the findings are both
/// devices' tap distances, each beyond 0.5 um.
#[test]
fn both_devices_fall_short() {
    let ratios = ratios(&report());
    assert_eq!(ratios.keys().collect::<Vec<_>>(), ["MN", "MP"]);
    assert!(ratios.values().all(|ratio| *ratio > 1.0), "{ratios:?}");
}

#[test]
fn it_passes_when_each_is_listed_within_its_at_most() {
    let verdict = judged("within", &[("MN", 0.01), ("MP", 0.01)], &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert_eq!(verdict.outcome("well_bias"), "passed", "{words}");
    assert!(words.contains("known, at most"), "{words}");
    assert!(words.contains("well_bias: none falls short"), "{words}");
    assert!(
        words.contains("well_bias: against the PDK package's rough estimate"),
        "{words}"
    );
    assert!(verdict.outputs.join("signoff_report.txtpb").exists());
}

#[test]
fn an_unlisted_shortfall_fails() {
    let verdict = judged("unlisted", &[("MN", 0.01)], &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(words.contains("tap_distance: MP: "), "{words}");
    assert!(
        words.contains("which known_violations doesn't list on sky130A"),
        "{words}"
    );
}

#[test]
fn one_beyond_its_at_most_fails() {
    let verdict = judged("beyond", &[("MN", -0.01), ("MP", 0.01)], &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("that known_violations accepts on sky130A"),
        "{words}"
    );
}

#[test]
fn an_entry_that_falls_short_of_nothing_fails() {
    let verdict = judged(
        "stale",
        &[("MN", 0.01), ("MP", 0.01)],
        &[("M9", Some(1.5), "misspelt")],
    );
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains(
            "known_violations lists tap_distance's M9 on sky130A, which doesn't fall short"
        ),
        "{words}"
    );
}
