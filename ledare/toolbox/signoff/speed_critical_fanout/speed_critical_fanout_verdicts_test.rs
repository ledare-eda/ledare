// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's verdict on the speed-critical fanout's findings, by
//! each PDK's list, which gives the check a guideline's basis, a block's
//! decline of them and of Ledare's estimate among them: the reports that the
//! sign-off program wrote of the circuit alone of a block whose stated net
//! drives 11 devices, on gf180mcuD, held to its figure, 10, and on sky130A,
//! to Ledare's estimate (speed_critical_fanout_fixtures.py, `gates_11`), and
//! on gf180mcuD of one that drives 10, at the figure. The judge of a finding
//! against gf180mcuD's figure is speed_critical_fanout_test.py's; the
//! check's own tests are speed_critical_fanout_fixtures_test.rs's, on the
//! fixtures, and the program's reports of them are the golden test's.

use signoff_verdicts::{Judge, Verdict};

const PACKAGE: &str = "ledare/toolbox/signoff/speed_critical_fanout";
const HAZARD: &str = "speed_critical_fanout";

/// The judge of the speed-critical fanout of the report of `fixture`,
/// "<case>_<pdk>", the judge's arguments of the entry given by `arguments`
/// of the test's runs.
fn judged(
    test: &str,
    fixture: &str,
    pdk: &str,
    arguments: impl FnOnce(&Judge) -> Vec<String>,
) -> Verdict {
    let report = signoff_fixtures::circuit_report(PACKAGE, &format!("{fixture}_{pdk}"));
    let judge = Judge::new(test, pdk);
    let arguments = arguments(&judge);
    judge.judge_one(&report, HAZARD, &arguments)
}

/// A net at gf180mcuD's figure, 10 devices, passes unlisted.
#[test]
fn a_net_at_the_figure_passes_the_sign_off_test() {
    let verdict = judged("at_figure", "gates_10", "gf180mcuD", |_| Vec::new());
    assert_eq!(verdict.status, 0, "{}", verdict.words());
    assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.words());
}

#[test]
fn an_undeclined_shortfall_fails() {
    let verdict = judged("undeclined", "gates_11", "gf180mcuD", |_| Vec::new());
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(
        words.contains("speed_critical_fanout: clk: 11.000 devices, 1.10 of 10"),
        "{words}"
    );
}

/// The block's decline of the finding (`guideline_declines`, which reaches
/// the judge as `--listed` beside `known_violations`) passes within its
/// pinned ratio, and fails beyond it.
#[test]
fn a_decline_is_honoured_within_its_ratio() {
    let verdict = judged("accept", "gates_11", "gf180mcuD", |judge| {
        vec![judge.listed(HAZARD, &[("clk", Some(1.1), "a test's decline")])]
    });
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(
        words.contains("known, at most 1.1: a test's decline"),
        "{words}"
    );
    let verdict = judged("tight", "gates_11", "gf180mcuD", |judge| {
        vec![judge.listed(HAZARD, &[("clk", Some(1.05), "a test's decline")])]
    });
    let words = verdict.words();
    assert_eq!(verdict.status, 1, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "failure", "{words}");
    assert!(words.contains("beyond the 1.05"), "{words}");
}

/// On sky130A, a decline of Ledare's estimate leaves the hazard unjudged.
#[test]
fn a_declined_estimate_leaves_it_unjudged() {
    let verdict = judged("declined", "gates_11", "sky130A", |judge| {
        vec![judge.declined("estimated_speed_critical_fanout", "a test's decline")]
    });
    let words = verdict.words();
    assert_eq!(verdict.status, 0, "{words}");
    assert_eq!(verdict.outcome(HAZARD), "passed", "{words}");
    assert!(words.contains("speed_critical_fanout: declined"), "{words}");
}
