// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `finish`'s order: each check where its facts hold, read in turn when it
//! is reached; the problems kept in their order; connectivity and the
//! metal's areas only where none was found before them; the refusal in `finish`'s words; the records
//! once every check has passed; a failure stopping the rest. The order
//! expected is written out here, apart from `CHECKS` and `RECORDS`, as
//! `Layout.finish` ran its checks and records, so that a change of the
//! tables' order fails these tests (commit 6e34e317f).

use super::*;

/// `finish`'s checks, in base's order, each with the facts that it runs on,
/// in the order read; connectivity and the metal's areas run where no
/// problem was found.
const EXPECTED_CHECKS: [(&str, &[&str]); 37] = [
    ("owned", &[]),
    ("cells", &[]),
    ("excluded_areas", &[]),
    ("crowded", &[]),
    ("fill_exclusion_limit", &["fill_exclusion_limit"]),
    ("unringed_junctions", &["forward_biased"]),
    ("latchup_marks", &["forward_biased", "latchup_mark"]),
    ("second_rings", &["forward_biased", "second_ring"]),
    ("near_taps", &["second_ring", "latchup_mark", "draws_mark"]),
    ("coincident_cuts", &[]),
    ("relax", &["relaxed"]),
    ("ports_pinned", &[]),
    ("instances_placed", &[]),
    ("fingers", &[]),
    ("pins_on_metal", &[]),
    ("off_grid", &[]),
    ("unexcluded", &[]),
    ("blocks_fill", &[]),
    ("intervening", &["intervening"]),
    ("plates", &["no_straddle"]),
    ("shared_plates", &["shared_plate"]),
    ("wide_stubs", &["wide_stubs"]),
    ("mos_markers", &["mos_markers"]),
    ("unfound_names", &[]),
    ("unreached", &["block"]),
    ("short_of_edges", &[]),
    ("misplaced", &["block"]),
    ("abutment", &["abutting"]),
    ("rows_techniques", &["native_rows"]),
    ("stated_techniques", &["native_rows", "stated"]),
    ("spaced", &["spaced"]),
    ("widened", &["widened"]),
    ("covered", &["same_metal"]),
    ("unstated_partials", &[]),
    ("dummy_switches", &["switches"]),
    ("connectivity", &[]),
    ("areas", &[]),
];

/// `finish`'s records, in base's order.
const EXPECTED_RECORDS: [&str; 19] = [
    "named_dummies",
    "turned",
    "units",
    "single_cuts",
    "guard_rings",
    "tap_rows",
    "transistor_rows",
    "least_widths",
    "no_matched_enclosures",
    "allow_unrelated_conductors",
    "partial_same_metal",
    "gaps_alike",
    "no_end_pads",
    "least_rows",
    "named_cuts",
    "abutting",
    "flatten",
    "well_nets",
    "freeze",
];

/// Every fact, as the expected checks name them.
const EVERY_FACT: [Fact; 19] = [
    Fact::FillExclusionLimit,
    Fact::ForwardBiased,
    Fact::LatchupMark,
    Fact::SecondRing,
    Fact::DrawsMark,
    Fact::Relaxed,
    Fact::Intervening,
    Fact::NoStraddle,
    Fact::SharedPlate,
    Fact::WideStubs,
    Fact::MosMarkers,
    Fact::Block,
    Fact::Abutting,
    Fact::NativeRows,
    Fact::Stated,
    Fact::Spaced,
    Fact::Widened,
    Fact::SameMetal,
    Fact::Switches,
];

/// A caller that logs each fact read and each step run, its facts holding
/// as `facts` says, each check finding the problems that `found` gives it,
/// and failing at `fails`.
#[derive(Default)]
struct Logged {
    facts: Vec<Fact>,
    found: Vec<(&'static str, Vec<String>)>,
    fails: Option<&'static str>,
    log: Vec<String>,
}

impl Finish for Logged {
    type Error = String;

    fn holds(&mut self, fact: Fact) -> Result<bool, String> {
        self.log.push(format!("has_{}", fact.name()));
        Ok(self.facts.contains(&fact))
    }

    fn run(&mut self, step: Step) -> Result<Vec<String>, String> {
        self.log.push(step.0.to_owned());
        if self.fails == Some(step.0) {
            return Err(format!("{step} failed"));
        }
        Ok(self
            .found
            .iter()
            .filter(|(name, _)| *name == step.0)
            .flat_map(|(_, problems)| problems.clone())
            .collect())
    }

    fn description(&mut self) -> Result<String, String> {
        self.log.push("description".into());
        Ok("rows here".to_string())
    }

    fn refuse(&mut self, text: String) -> String {
        text
    }
}

fn steps(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|s| !s.starts_with("has_"))
        .collect()
}

fn facts(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|s| s.starts_with("has_"))
        .collect()
}

/// The tables hold base's order, written out apart from them: each check
/// with its facts, and each record.
#[test]
fn the_tables_hold_finishs_order() {
    let checks: Vec<(&str, Vec<&str>)> = CHECKS
        .iter()
        .map(|(step, when)| {
            let facts = match when {
                When::All(facts) => facts.iter().map(|fact| fact.name()).collect(),
                When::Always | When::NoProblems => Vec::new(),
            };
            (step.0, facts)
        })
        .collect();
    let expected: Vec<(&str, Vec<&str>)> = EXPECTED_CHECKS
        .iter()
        .map(|(step, facts)| (*step, facts.to_vec()))
        .collect();
    assert_eq!(checks, expected);
    assert_eq!(
        CHECKS
            .iter()
            .map(|(_, when)| *when == When::NoProblems)
            .collect::<Vec<_>>(),
        EXPECTED_CHECKS
            .iter()
            .map(|(step, _)| *step == "connectivity" || *step == "areas")
            .collect::<Vec<_>>()
    );
    let records: Vec<&str> = RECORDS.iter().map(|step| step.0).collect();
    assert_eq!(records, EXPECTED_RECORDS);
}

/// No fact holding: the checks that run on none, then connectivity, then
/// every record; each condition's first fact read once, where its check
/// stands.
#[test]
fn with_no_facts_the_checks_that_always_run_then_the_records() {
    let mut logged = Logged::default();
    assert_eq!(finish("cell", &mut logged), Ok(()));
    let always: Vec<&str> = EXPECTED_CHECKS
        .iter()
        .filter(|(_, facts)| facts.is_empty())
        .map(|(step, _)| *step)
        .chain(EXPECTED_RECORDS)
        .collect();
    assert_eq!(steps(&logged.log), always);
    let firsts: Vec<String> = EXPECTED_CHECKS
        .iter()
        .filter(|(_, facts)| !facts.is_empty())
        .map(|(_, facts)| format!("has_{}", facts[0]))
        .collect();
    assert_eq!(facts(&logged.log), firsts);
}

/// Every fact holding: every check, each condition's facts read in turn
/// just before it, and every record, in base's order.
#[test]
fn with_every_fact_every_check() {
    let mut logged = Logged {
        facts: EVERY_FACT.to_vec(),
        ..Logged::default()
    };
    assert_eq!(finish("cell", &mut logged), Ok(()));
    let mut expected: Vec<String> = Vec::new();
    for (step, facts) in EXPECTED_CHECKS {
        expected.extend(facts.iter().map(|fact| format!("has_{fact}")));
        expected.push(step.to_owned());
    }
    expected.extend(EXPECTED_RECORDS.iter().map(|record| (*record).to_owned()));
    assert_eq!(logged.log, expected);
}

/// A condition's facts read in turn, the first that doesn't hold stopping
/// the rest: the near taps' check asks whether the cell draws the marker
/// only where the PDK has a second ring and a marker.
#[test]
fn a_conditions_facts_stop_at_the_first_that_fails() {
    let mut logged = Logged {
        facts: vec![Fact::SecondRing],
        ..Logged::default()
    };
    assert_eq!(finish("cell", &mut logged), Ok(()));
    assert!(!logged.log.iter().any(|s| s == "has_draws_mark"));
    assert!(!logged.log.iter().any(|s| s == "near_taps"));
}

/// Problems in the order found, connectivity skipped after any, the
/// description read, the refusal in `finish`'s words, and no record run;
/// a character past ASCII in a problem, the name or the description kept as
/// it is.
#[test]
fn problems_refuse_the_layout_in_finishs_words() {
    let mut logged = Logged {
        found: vec![
            (
                "fingers",
                vec!["M1 has 2 fingers".to_string(), "M2 has 1".to_string()],
            ),
            ("ports_pinned", vec!["port a has no pin".to_string()]),
        ],
        ..Logged::default()
    };
    let refused = finish("inv", &mut logged).expect_err("refused");
    assert_eq!(
        refused,
        "inv:\n  port a has no pin\n  M1 has 2 fingers\n  M2 has 1\n\nRows:\nrows here"
    );
    assert!(!logged.log.iter().any(|s| s == "connectivity"));
    assert!(!logged.log.iter().any(|s| s == "areas"));
    assert_eq!(logged.log.last().map(String::as_str), Some("description"));
    assert_eq!(refusal("inv", &["x".to_string()], ""), "inv:\n  x");
    // U+D7FF, the last character before the surrogates, kept as it is. A
    // lone surrogate, which Python's text held and its Python caller passed
    // through as `surrogatepass` writes it, reaches no refusal now: the
    // drawing program, the only caller, holds its text in `String`s.
    let edge = "\u{d7ff}";
    assert_eq!(
        refusal(&format!("in{edge}"), &[format!("pin a at m1{edge}")], edge),
        format!("in{edge}:\n  pin a at m1{edge}\n\nRows:\n{edge}")
    );
}

/// Connectivity's own problems refuse the layout too, and the metal's
/// areas aren't measured after them, as an open's pieces would be.
#[test]
fn connectivitys_problems_refuse_the_layout() {
    let mut logged = Logged {
        found: vec![("connectivity", vec!["a is open".to_string()])],
        ..Logged::default()
    };
    assert_eq!(
        finish("inv", &mut logged),
        Err("inv:\n  a is open\n\nRows:\nrows here".to_string())
    );
    assert!(!logged.log.iter().any(|s| s == "areas"));
}

/// The metal's areas, measured once connectivity holds, refuse the layout
/// with their own problems.
#[test]
fn the_metals_areas_refuse_the_layout() {
    let mut logged = Logged {
        found: vec![("areas", vec!["x's m1 is small".to_string()])],
        ..Logged::default()
    };
    assert_eq!(
        finish("inv", &mut logged),
        Err("inv:\n  x's m1 is small\n\nRows:\nrows here".to_string())
    );
}

/// A step that fails stops every step after it: each step that runs, in
/// turn, failing.
#[test]
fn a_step_that_fails_stops_the_rest() {
    let facts = vec![Fact::NativeRows, Fact::Block];
    let mut ran = Logged {
        facts: facts.clone(),
        ..Logged::default()
    };
    assert_eq!(finish("cell", &mut ran), Ok(()));
    let order: Vec<String> = steps(&ran.log).into_iter().map(str::to_owned).collect();
    // The fifteen checks that run on no fact, the two of a block's, the
    // rows' techniques, connectivity, the metal's areas, and the records.
    assert_eq!(order.len(), 20 + EXPECTED_RECORDS.len());
    for (k, failing) in order.iter().enumerate() {
        let failing: &'static str = EXPECTED_CHECKS
            .iter()
            .map(|(step, _)| *step)
            .chain(EXPECTED_RECORDS)
            .find(|name| name == failing)
            .expect("a step");
        let mut logged = Logged {
            facts: facts.clone(),
            fails: Some(failing),
            ..Logged::default()
        };
        assert_eq!(
            finish("cell", &mut logged),
            Err(format!("{failing} failed"))
        );
        assert_eq!(steps(&logged.log), order[..=k], "{failing}");
    }
}
