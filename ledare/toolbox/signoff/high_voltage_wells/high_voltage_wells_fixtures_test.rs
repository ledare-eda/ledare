// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The high-voltage wells' check on its fixtures
//! (high_voltage_wells_fixtures.py), held to what high_voltage_wells_test.py
//! held the check to in process before its Python was deleted
//! (proposals/done/layout_in_rust.md, step 16j): the wells of cells that Ledare
//! draws, found as the check's program finds them in the layout action's
//! library (the crate's `Library`), each on the net that its taps tie it to,
//! a finished well that no tap ties though its drawing named a net, and the
//! inverter's well counted; and the program's reports, each as its action
//! runs it: a cell of no well reads nothing, with a spec and without one, a
//! well that no tap ties is its error, what has nothing to read is
//! unchecked, the inverter's well at the rule's supply of its DC states and
//! of its activity, made up and simulated, and at every condition of the
//! pool, a use or a rule of no supply to read at an error, an answer by a
//! deck an error, and the inverter simulated. A fixture whose readings defer
//! their pool's part has a report only where its check read none of it
//! (fixture_files.py's `pool_report`), so that its report holds that the
//! check read nothing, as the Python's readings that raised where they were
//! read held it. The golden test holds each report whole
//! (testdata/high_voltage_wells_pool_reports_golden.txtpb).

use cell_tree::Nets;
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellFinding};
use signoff_fixtures::{circuit, pool_report, readings, signoff_file, tree};
use signoff_high_voltage_wells::{Fault, Flat, HAZARD, NWELL, Well, well_count, wells};
use signoff_rust_proto::ledare::high_voltage_wells::Answer;

const PACKAGE: &str = "ledare/toolbox/signoff/high_voltage_wells";

/// The program's report of `fixture`.
fn report(fixture: &str) -> HighVoltageWellsReport {
    pool_report(PACKAGE, fixture, HAZARD)
}

/// The one well of `found`'s.
fn one(found: &HighVoltageWellsReport) -> &WellFinding {
    let [well] = found.wells.as_slice() else {
        panic!("one well, not {:?}", found.wells)
    };
    well
}

/// That the readings of `fixture` hold no pool's part, which its program
/// was told it isn't given.
fn deferred(fixture: &str) {
    let found = readings(PACKAGE, fixture);
    assert!(!found.read, "{fixture}'s readings hold the pool's part");
    assert!(found.currents.is_empty() && found.voltages.is_empty());
}

/// Python's `round(value, places)`, correctly rounded, ties to even.
fn round_to(value: f64, places: usize) -> f64 {
    format!("{value:.places$}")
        .parse()
        .expect("a formatted float")
}

/// That `found` is `expected` to `places` decimal places, as Python's
/// `assertAlmostEqual` holds it: `round(abs(found - expected), places) == 0`.
fn almost_equal(found: f64, expected: f64, places: usize) {
    assert!(
        round_to((found - expected).abs(), places) == 0.0,
        "{found} isn't {expected} to {places} places"
    );
}

/// The well of sky130A's rule, as its sign-off file answers it.
fn rule_well() -> String {
    let file = signoff_file(PACKAGE, "at_supply_sky130A");
    let answer = file
        .high_voltage_wells
        .as_option()
        .expect("sky130A's answer to high_voltage_wells");
    let Some(Answer::Limits(rule)) = &answer.answer else {
        panic!("sky130A answers high_voltage_wells by its rule")
    };
    rule.well.clone()
}

/// The drawn fixture `fixture`'s shapes on `layers`, flat, as the program
/// reads them of the layout action's library.
fn flat(fixture: &str, layers: &[&str]) -> Flat {
    Flat::of_tree(&tree(PACKAGE, fixture), layers)
        .unwrap_or_else(|e| panic!("{fixture}'s shapes: {e:?}"))
}

/// The wells of the drawn fixture `fixture` on `layer`, each on its net as
/// its circuit names it, as the program finds them.
fn wells_of(fixture: &str, layer: &str) -> Result<Vec<Well>, Fault> {
    let tree = tree(PACKAGE, fixture);
    let package = circuit(PACKAGE, fixture);
    let flat =
        Flat::of_tree(&tree, &[layer]).unwrap_or_else(|e| panic!("{fixture}'s shapes: {e:?}"));
    wells(&flat, &Nets::new(&tree, 0, &package), layer)
}

/// The nets of `found`'s wells.
fn nets(found: Result<Vec<Well>, Fault>) -> Vec<String> {
    found
        .unwrap_or_else(|e| panic!("the wells: {e:?}"))
        .into_iter()
        .map(|well| well.net)
        .collect()
}

#[test]
fn each_well_on_its_taps_net() {
    // The inverter's PMOS's well, which vdd's tap ties.
    assert_eq!(nets(wells_of("inverter_sky130A", &rule_well())), ["vdd"]);
}

#[test]
fn the_fixtures_well() {
    assert_eq!(nets(wells_of("fixture_well_sky130A", "nwell")), ["w"]);
}

#[test]
fn a_finished_well_whose_drawing_named_a_net_has_no_tap() {
    // A well that no tap ties is the check's error though its drawing named
    // w's net for it, a net that a tap of the cell ties another well to:
    // `finish` gives it none, so that no net stands in for its missing tap.
    let Err(Fault::Reported(words)) = wells_of("finished_untied_sky130A", &rule_well()) else {
        panic!("the untied well is the check's error")
    };
    assert!(words.contains("nwell at (50, 0) um has no tap"), "{words}");
}

#[test]
fn the_drawn_inverters_well_counted() {
    // The inverter's one well, its PMOS's, counted of the cells that Ledare
    // draws; the count of cells built by hand is
    // high_voltage_wells_tests.rs's `every_well_that_the_check_counts`.
    assert_eq!(well_count(&flat("inverter_sky130A", &[NWELL])), 1);
}

#[test]
fn a_cell_without_a_well_reads_nothing() {
    // Nothing is at risk, whatever the spec declares, a block without one
    // too: the check reads nothing, and reports no reason that it has
    // nothing to read.
    assert!(readings(PACKAGE, "empty_sky130A").spec);
    assert!(!readings(PACKAGE, "empty_bare_sky130A").spec);
    for fixture in ["empty_sky130A", "empty_bare_sky130A"] {
        deferred(fixture);
        let found = report(fixture);
        assert_eq!(
            (
                found.well_count,
                found.unchecked.as_str(),
                found.error.as_str()
            ),
            (0, "", ""),
            "{fixture}"
        );
        let rule = found.rule.as_option().expect("the rule");
        assert_eq!(rule.well, "nwell");
        assert!(found.wells.is_empty(), "{fixture}");
    }
}

#[test]
fn a_well_that_no_tap_ties_is_its_error() {
    // A cell whose only well no tap ties has a well: with a DC state, the
    // check finds it on no net, its error, which no count of zero hides.
    let found = report("untied_sky130A");
    assert_eq!(found.well_count, 1);
    assert!(
        found.error.contains("t's nwell at (0, 0) um has no tap"),
        "{}",
        found.error
    );
}

#[test]
fn what_has_nothing_to_read_is_unchecked() {
    // As signoff/pool_measuring_test.py holds it, by the check's answer:
    // gf180mcuD's, unchecked.
    let found = report("unanswered_gf180mcuD");
    assert!(
        found
            .unchecked
            .contains("gf180mcuD answers it unchecked: GF180MCU marks"),
        "{}",
        found.unchecked
    );
}

#[test]
fn at_the_rules_supply() {
    // vdd's well at the supply that sky130A's rule states, the use's
    // nominal, 1.8 V, which the rule's 1.8 V doesn't hold; at 1.95 V, as at
    // 1.083 of the supply, it would fall short.
    let found = report("at_supply_sky130A");
    assert_eq!(found.error, "");
    assert!(
        found.conditions.contains("vdd 1.8 V"),
        "{}",
        found.conditions
    );
    assert!(!found.conditions.contains("1.949"), "{}", found.conditions);
    let vdd = one(&found);
    assert_eq!(
        (vdd.item.as_str(), vdd.high, vdd.falls_short),
        ("vdd", false, false)
    );
    let above = report("above_supply_sky130A");
    assert!(one(&above).falls_short);
}

#[test]
fn it_reads_the_whole_pool_and_holds_the_rules_supply() {
    // The pool's every condition is read, as it was planned, and the nets
    // at the rule's supply alone are held: vdd's well at 1.95 V at 1.083 of
    // the supply is a 1.8 V well.
    let given = readings(PACKAGE, "whole_pool_sky130A");
    let use_ = given.r#use.as_option().expect("the use");
    assert_eq!(use_.conditions.len(), 75);
    assert_eq!(given.voltages.len(), 75);
    let found = report("whole_pool_sky130A");
    let vdd = one(&found);
    almost_equal(vdd.volts, 1.8, 7);
    assert!(!(vdd.high || vdd.falls_short));
}

#[test]
fn the_activities_at_the_rules_supply() {
    // A spec that declares an activity and no DC state: vdd's well at its
    // highest over the period at the rule's supply, 1.8 V, within the rule,
    // where at 1.083 of it, 1.95 V, it would be above; its output's kick
    // above the supply is on no well.
    let found = report("activities_sky130A");
    assert_eq!(found.error, "");
    assert!(found.states.is_empty(), "{:?}", found.states);
    assert_eq!(found.activities, ["cycling"]);
    let vdd = one(&found);
    assert_eq!((vdd.item.as_str(), vdd.state.as_str()), ("vdd", "cycling"));
    almost_equal(vdd.volts, 1.8, 7);
    assert!(!(vdd.high || vdd.falls_short));
    assert!(vdd.time_s.is_some());
}

#[test]
fn an_activity_simulated_in_process() {
    // The inverter's input cycling, as the pool's benches simulate it, at
    // two conditions of the rule's supply: vdd's well at the supply over the
    // period.
    let found = report("activity_simulated_sky130A");
    assert_eq!(found.error, "");
    let vdd = one(&found);
    assert_eq!(vdd.state, "cycling");
    assert!((vdd.volts - 1.8).abs() <= 1e-3, "{}", vdd.volts);
    assert!(!vdd.falls_short);
}

#[test]
fn a_use_without_the_rules_supply_is_an_error() {
    let found = report("no_rule_supply_sky130A");
    assert!(
        found.error.contains("states no supply at 1 of its nominal"),
        "{}",
        found.error
    );
}

#[test]
fn a_rule_without_a_supply_is_an_error() {
    let found = report("no_supply_scale_sky130A");
    assert!(
        found.error.contains("states no supply at which to read"),
        "{}",
        found.error
    );
}

#[test]
fn an_answer_by_a_deck_is_an_error() {
    let found = report("decked_sky130A");
    assert!(
        found
            .error
            .contains("signoff.high_voltage_wells) is answered by a deck"),
        "{}",
        found.error
    );
}

#[test]
fn the_action_on_the_inverter_simulated() {
    // The action's program, of readings simulated in process at the
    // inverter's nominal supply, writes the report: vdd's well at 1.8 V,
    // within the rule.
    let found = report("simulated_sky130A");
    assert_eq!(found.error, "");
    let vdd = one(&found);
    assert_eq!((vdd.item.as_str(), vdd.falls_short), ("vdd", false));
    almost_equal(vdd.volts, 1.8, 4);
}
