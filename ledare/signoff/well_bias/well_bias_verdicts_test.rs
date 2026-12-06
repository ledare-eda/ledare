// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the well bias's findings, by gf180mcuD's
//! list, which gives the check a guideline's basis: the reports that the
//! sign-off program wrote of the circuit alone of an inverter on gf180mcuD
//! whose PMOS is in a well of its own, on its source, and of one whose
//! bodies are on its supply and ground (well_bias_fixtures.py, `tied` and
//! `inverter`). The check's own tests are well_bias_fixtures_test.rs's, on
//! the fixtures, and the program's reports of them are the golden test's.

use report_rust_proto::ledare::SignoffReport;
use signoff_verdicts::{Judge, Verdict};

const PACKAGE: &str = "ledare/signoff/well_bias";
const HAZARD: &str = "well_bias";

/// The report of the circuit of `fixture` on gf180mcuD.
fn report(fixture: &str) -> SignoffReport {
    signoff_fixtures::circuit_report(PACKAGE, &format!("{fixture}_gf180mcuD"))
}

/// The judge of the well bias of `fixture`'s report, the target listing
/// `listed` under it, each with no `at_most`, as the rule states no figure.
fn judged(test: &str, fixture: &str, listed: &[(&str, &str)]) -> Verdict {
    let judge = Judge::new(test, "gf180mcuD");
    let items: Vec<_> = listed
        .iter()
        .map(|&(item, why)| (item, None, why))
        .collect();
    let arguments: Vec<String> = if items.is_empty() {
        Vec::new()
    } else {
        vec![judge.listed(HAZARD, &items)]
    };
    judge.judge_one(&report(fixture), HAZARD, &arguments)
}

/// The fixtures are what the verdicts below read: the tied inverter's PMOS
/// falls short, and the check ran on both.
#[test]
fn the_tied_pmos_falls_short_and_ran() {
    let ran = |found: &SignoffReport| -> Vec<String> {
        found
            .checked
            .iter()
            .filter(|h| h.as_str() == HAZARD)
            .cloned()
            .collect()
    };
    let items = |found: &SignoffReport| -> Vec<String> {
        found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .map(|f| f.item.clone())
            .collect()
    };
    let (tied, inverter) = (report("tied"), report("inverter"));
    assert_eq!(items(&tied), ["MP"]);
    assert_eq!(ran(&tied), [HAZARD]);
    assert!(items(&inverter).is_empty());
    assert_eq!(ran(&inverter), [HAZARD]);
}

#[test]
fn it_passes_where_the_device_is_listed() {
    let verdict = judged("listed", "tied", &[("MP", "a test's")]);
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(
        words.contains("well_bias: MP: breaks the rule; its body, an n-well"),
        "{words}"
    );
    assert!(words.contains("known: a test's"), "{words}");
    assert!(
        words.contains("(GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a guideline)"),
        "{words}"
    );
}

#[test]
fn an_unlisted_one_fails() {
    let verdict = judged("unlisted", "tied", &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("which guideline_declines doesn't list on gf180mcuD"),
        "{words}"
    );
}

#[test]
fn a_check_that_finds_nothing_says_so() {
    let verdict = judged("nothing", "inverter", &[]);
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(
        words.contains(
            "well_bias: none falls short (GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a \
             guideline)"
        ),
        "{words}"
    );
}

#[test]
fn an_entry_that_breaks_nothing_fails() {
    let verdict = judged("stale", "tied", &[("MP", "a test's"), ("MN", "misread")]);
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("guideline_declines lists well_bias's MN on gf180mcuD"),
        "{words}"
    );
}
