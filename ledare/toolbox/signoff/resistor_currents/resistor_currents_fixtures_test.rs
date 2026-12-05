// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor currents' programs on their fixtures
//! (resistor_currents_fixtures.py), each report as the program of its
//! hazard wrote it, run as its action runs it, held to what
//! resistor_currents_test.py held the check to in process before its Python
//! was deleted (proposals/done/layout_in_rust.md, step 16j): what has nothing to
//! read is unchecked, a block without a resistor reads nothing, with its
//! spec and without one, the loaded inverter's load at every condition of
//! its use, a guideline held alike and marked, an answer by a deck naming
//! its hazard, a use without a lifetime an error; and the programs on the
//! loaded inverter simulated, the guideline's reading its own answer, which
//! gf180mcuD answers unchecked. A fixture whose readings defer their pool's
//! part has a report only where its check read none of it
//! (fixture_files.py's `pool_report`), so that its report holds that the
//! check read nothing, as the Python's readings that raised where they were
//! read held it. The golden test holds each report whole
//! (testdata/resistor_currents_pool_reports_golden.txtpb).

use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use signoff_fixtures::{pool_report, readings, signoff_file};
use signoff_rust_proto::ledare::resistor_currents::Answer;

const PACKAGE: &str = "ledare/toolbox/signoff/resistor_currents";
const RESISTOR_CURRENTS: &str = "resistor_currents";
const PREFERRED: &str = "preferred_resistor_currents";

/// The report of the program of `hazard` of `fixture`.
fn report(fixture: &str, hazard: &str) -> ResistorCurrentsReport {
    pool_report(PACKAGE, fixture, hazard)
}

/// That the readings of `fixture` hold no pool's part, which its program
/// was told it isn't given.
fn deferred(fixture: &str) {
    let found = readings(PACKAGE, fixture);
    assert!(!found.read, "{fixture}'s readings hold the pool's part");
    assert!(found.currents.is_empty() && found.voltages.is_empty());
}

/// That `found` is `expected` to seven decimal places, as Python's
/// `assertAlmostEqual` holds it.
fn almost_equal(found: f64, expected: f64) {
    assert!(
        ((found - expected) * 1e7).round() == 0.0,
        "{found} isn't {expected} to seven places"
    );
}

#[test]
fn what_has_nothing_to_read_is_unchecked() {
    // By the check's answer, unchecked, reading nothing.
    deferred("unanswered_gf180mcuD");
    let found = report("unanswered_gf180mcuD", RESISTOR_CURRENTS);
    assert_eq!(found.unchecked, "gf180mcuD answers it unchecked: r");
}

#[test]
fn a_block_without_resistors_reads_nothing() {
    deferred("unloaded_gf180mcuD");
    let found = report("unloaded_gf180mcuD", RESISTOR_CURRENTS);
    assert_eq!((found.unchecked.as_str(), found.error.as_str()), ("", ""));
    assert_eq!(found.resistor_count, 0);
    assert!(found.resistors.is_empty());
    assert!(found.states.is_empty());
    // Nothing is at risk without a spec either.
    deferred("unloaded_bare_gf180mcuD");
    let bare = report("unloaded_bare_gf180mcuD", RESISTOR_CURRENTS);
    assert!(!readings(PACKAGE, "unloaded_bare_gf180mcuD").spec);
    assert_eq!((bare.resistor_count, bare.unchecked.as_str()), (0, ""));
}

#[test]
fn each_resistor_at_every_condition() {
    // The loaded inverter's load, 0.3 mA in its 1 um on gf180mcuD, 0.3 of
    // HRES.11's 1 mA per um, at the pool's conditions: its ends' larger, of
    // 0.3 mA into a, 0.2 mA out of b and 0.1 mA out of its body, which
    // counts for nothing.
    let found = report("loaded_gf180mcuD", RESISTOR_CURRENTS);
    assert_eq!(found.error, "");
    assert_eq!(
        found.source,
        "GF180MCU design manual, 10.1 (PRES.8) and 10.3 (HRES.11)"
    );
    assert!(!found.guideline);
    assert!(
        found.conditions.contains("vdd 2.97, 3.3 and 3.63 V"),
        "{}",
        found.conditions
    );
    let [load] = found.resistors.as_slice() else {
        panic!("one resistor, not {:?}", found.resistors)
    };
    assert_eq!((load.item.as_str(), load.over), ("R1", false));
    almost_equal(load.ratio, 0.3);
    assert!(found.transients.is_empty());
}

#[test]
fn a_guideline_is_held_alike_and_marked() {
    // The same load against a guideline's figure, made up on gf180mcuD,
    // whose own answer is unchecked: 0.3 mA in its 1 um, 3 of 0.1 mA per
    // um, over it, and the report marked a guideline.
    let found = report("guideline_gf180mcuD", PREFERRED);
    assert_eq!(found.error, "");
    assert!(found.guideline);
    let [load] = found.resistors.as_slice() else {
        panic!("one resistor, not {:?}", found.resistors)
    };
    assert_eq!((load.item.as_str(), load.over), ("R1", true));
    almost_equal(load.ratio, 3.0);
}

#[test]
fn an_answer_by_a_deck_names_its_hazard() {
    let found = report("decked_gf180mcuD", PREFERRED);
    assert!(
        found
            .error
            .contains("signoff.preferred_resistor_currents) is answered by a deck"),
        "{}",
        found.error
    );
}

#[test]
fn a_use_without_a_lifetime_is_an_error() {
    let found = report("no_lifetime_gf180mcuD", RESISTOR_CURRENTS);
    assert!(found.error.contains("lifetime"), "{}", found.error);
    assert!(found.resistors.is_empty());
}

#[test]
fn the_action_on_the_loaded_inverter_simulated() {
    // The action's program, of readings simulated in process at the
    // inverter's nominal supply, writes the report, its load's current from
    // its simulations.
    let found = report("simulated_gf180mcuD", RESISTOR_CURRENTS);
    assert_eq!(found.error, "");
    let [load] = found.resistors.as_slice() else {
        panic!("one resistor, not {:?}", found.resistors)
    };
    assert_eq!(load.item, "R1");
    assert!(load.ma > 0.0, "{}", load.ma);
    assert!(load.ratio < 1.0, "{}", load.ratio);
}

#[test]
fn the_guidelines_action_reads_its_own_answer() {
    // The guideline's program reads its hazard's answer, which gf180mcuD
    // answers unchecked, so it measures nothing.
    let answer = signoff_file(PACKAGE, "simulated_gf180mcuD")
        .preferred_resistor_currents
        .as_option()
        .cloned()
        .expect("gf180mcuD's answer to preferred_resistor_currents");
    let Some(Answer::Unchecked(unchecked)) = &answer.answer else {
        panic!("gf180mcuD answers preferred_resistor_currents unchecked")
    };
    let found = report("simulated_gf180mcuD", PREFERRED);
    assert_eq!(
        found.unchecked,
        format!("gf180mcuD answers it unchecked: {}", unchecked.reason)
    );
    assert!(found.resistors.is_empty());
}
