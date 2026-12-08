// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge's judgement, by gf180mcuD's list, of the U-shaped
//! diffusion's finding of two Us on one net, and of one, which a block's
//! decline pins: the reports that the sign-off program wrote of them
//! (u_shaped_diffusion_fixtures.py, `hand_one` and `hand_two`), the check's
//! findings of them. The check's own tests are
//! u_shaped_diffusion_fixtures_test.rs's, on the fixtures, and the program's
//! reports of them are the golden test's.

use report_rust_proto::ledare::{SignoffFinding, SignoffReport};
use signoff_verdicts::Judge;

const PACKAGE: &str = "ledare/signoff/u_shaped_diffusion";
const HAZARD: &str = "u_shaped_diffusion";

/// The check's findings in the report of `fixture` on gf180mcuD.
fn findings(fixture: &str) -> Vec<SignoffFinding> {
    signoff_fixtures::report(PACKAGE, &format!("{fixture}_gf180mcuD"))
        .findings
        .into_iter()
        .filter(|f| f.hazard == HAZARD)
        .collect()
}

/// Two Us on one net, each named by it, are one finding of two Us, which a
/// decline of one U refuses and one of two accepts; one U more under a
/// declined item fails the decline.
#[test]
fn a_decline_is_of_as_many_us_as_it_states() {
    for (fixture, count) in [("hand_one", 1), ("hand_two", 2)] {
        let found = findings(fixture);
        let held: Vec<(&str, f64)> = found.iter().map(|f| (f.item.as_str(), f.value)).collect();
        assert_eq!(held, [("n", f64::from(count))], "{fixture}");
        let report = SignoffReport {
            cell: "hand".into(),
            pdk: "gf180mcuD".into(),
            checked: vec![HAZARD.into()],
            findings: found,
            ..Default::default()
        };
        for pinned in [1, 2] {
            let judge = Judge::new(&format!("{fixture}_{pinned}"), "gf180mcuD");
            // A float, as the exceptions file's `at_most` is.
            let listed = judge.listed(HAZARD, &[("n", Some(f64::from(pinned)), "a test's")]);
            let verdict = judge.judge_one(&report, HAZARD, &[listed]);
            let problems = verdict.problems(HAZARD);
            if pinned == count {
                assert_eq!((verdict.status, problems), (0, Vec::<&str>::new()));
                assert_eq!(verdict.outcome(HAZARD), "passed", "{}", verdict.said);
            } else {
                assert_eq!(verdict.status, 1, "{problems:?}");
                assert_eq!(verdict.outcome(HAZARD), "failure", "{problems:?}");
                let [problem] = problems[..] else {
                    panic!("{fixture} pinned at {pinned}: {problems:?}");
                };
                let us = if count > 1 { "Us" } else { "U" };
                assert!(
                    problem.contains(&format!(
                        "has {count} {us}, not the {pinned} that its guideline_decline pins"
                    )),
                    "{problem}"
                );
            }
        }
    }
}
