// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check on its fixtures (hot_carriers_fixtures.py), held to
//! what hot_carriers_test.py held the check to in process before its Python
//! was deleted (proposals/done/layout_in_rust.md, step 16j): a child's statement
//! of an aging-critical device where it is placed, of the circuit as the
//! schematic builds it; and the program's reports, each as its action runs
//! it: each finding of the cycling inverter resting on both of Ledare's
//! estimates, a stated device named and held, what a PDK answers unchecked
//! and a block of no MOSFET reading nothing, a figure that the PDK's own
//! answer leaves unchecked holding nothing, and the inverter simulated. A
//! fixture whose readings defer their pools' parts has a report only where
//! its check read none of them (fixture_files.py's `pool_report`), so that
//! its report holds that the check read nothing, as the Python's readings
//! that raised where they were read held it. The golden test holds each
//! report whole (testdata/hot_carriers_pool_reports_golden.txtpb).

use std::collections::{BTreeMap, HashSet};

use buffa::Message;
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use hot_carriers_report_rust_proto::ledare::{HotCarrierFinding, HotCarriersReport};
use signoff_fixtures::{bytes, circuit, pool_report};
use signoff_hot_carriers::{HAZARD, stated};

const PACKAGE: &str = "ledare/toolbox/signoff/hot_carriers";

/// Ledare's estimates of the figures, which the PDK's answers file fills.
const ESTIMATES: [&str; 2] = ["estimated_hot_carriers", "estimated_hot_carriers_current"];

/// The program's report of `fixture`.
fn report(fixture: &str) -> HotCarriersReport {
    pool_report(PACKAGE, fixture, HAZARD)
}

/// That the readings of `fixture` hold no part of either pool, which its
/// program was told it isn't given.
fn deferred(fixture: &str) {
    let found = HotCarriersReadings::decode_from_slice(&bytes(
        PACKAGE,
        &format!("{fixture}.readings.binpb"),
    ))
    .unwrap_or_else(|e| panic!("{fixture}'s readings don't decode: {e}"));
    let pool = found.pool.as_option().cloned().unwrap_or_default();
    assert!(!pool.read, "{fixture}'s readings hold the pool's part");
    assert!(pool.currents.is_empty() && pool.voltages.is_empty());
    assert!(
        found.channels.is_empty(),
        "{fixture}'s readings hold channels"
    );
}

/// Each device's a and e findings by their items, as the Python gathered
/// them, an unset one's of its item "".
fn findings(found: &HotCarriersReport) -> BTreeMap<&str, &HotCarrierFinding> {
    found
        .devices
        .iter()
        .flat_map(|d| [&*d.drain, &*d.bidirectional])
        .map(|f| (f.item.as_str(), f))
        .collect()
}

/// Each estimate that the report names with how many items it held.
fn estimated(found: &HotCarriersReport) -> Vec<(&str, i32)> {
    found
        .estimated
        .iter()
        .map(|e| (e.estimate.as_str(), e.held))
        .collect()
}

#[test]
fn a_childs_statement_is_its_own_where_it_is_placed() {
    // A child that states its M1, placed as X1 and X2 in a parent that
    // states its own M3: each where it is placed, a placed block's by its
    // instances' path, of the block as the schematic builds it.
    let package = circuit(PACKAGE, "parent_gf180mcuD");
    let found = stated(&package, &package.top).expect("stated");
    let expected: HashSet<String> = ["X1:M1", "X2:M1", "M3"].map(String::from).into();
    assert_eq!(found, expected);
}

#[test]
fn each_finding_rests_on_both_estimates() {
    // The inverter's MN and MP, each over half of 3.63 V, MN's one way
    // alone; each finding held by both of Ledare's estimates, which the
    // report names with how many they held.
    let found = report("made_up_gf180mcuD");
    assert_eq!(found.error, "");
    assert!(found.guideline);
    assert_eq!((found.fraction, found.na_per_square), (0.5, 100.0));
    assert_eq!((found.mosfets, found.longer), (2, 0));
    assert_eq!(found.activities, ["cycling"]);
    assert_eq!(estimated(&found), [(ESTIMATES[0], 3), (ESTIMATES[1], 3)]);
    assert!(found.aging_critical.is_empty());
    assert!(found.devices.iter().all(|d| !d.aging_critical.is_set()));
    let by_item = findings(&found);
    assert!(by_item["MN: V_DS"].over);
    assert!(by_item["MP: V_DS"].over);
    assert!(!by_item["MN: bidirectional"].over);
    assert_eq!(by_item["MN: V_DS"].estimates, ESTIMATES);
}

#[test]
fn a_stated_device_is_named_and_held_by_both_estimates() {
    // The inverter's MN stated aging-critical: the report names it, and its
    // b finding is over its figure.
    let found = report("stated_gf180mcuD");
    assert_eq!(found.error, "");
    assert_eq!(found.aging_critical, ["MN"]);
    let mn = found
        .devices
        .iter()
        .find(|d| d.device == "MN")
        .expect("MN's findings");
    assert!(mn.aging_critical.over);
    assert_eq!(mn.aging_critical.item, "MN: aging-critical");
    assert_eq!(estimated(&found), [(ESTIMATES[0], 4), (ESTIMATES[1], 4)]);
}

#[test]
fn a_pdk_that_answers_it_unchecked_reads_nothing() {
    deferred("unanswered_gf180mcuD");
    let found = report("unanswered_gf180mcuD");
    assert_eq!(found.unchecked, "gf180mcuD answers it unchecked: r");
}

#[test]
fn a_block_without_a_mosfet_reads_nothing() {
    // Nothing is at risk, whatever the spec declares, a block without one
    // too: the check reads nothing, and reports no reason that it has
    // nothing to read, but the PDK's.
    deferred("bare_gf180mcuD");
    let found = report("bare_gf180mcuD");
    assert_eq!(
        (
            found.mosfets,
            found.unchecked.as_str(),
            found.error.as_str()
        ),
        (0, "", "")
    );
    assert!(!found.source.is_empty());
    assert!(found.states.is_empty());
    deferred("bare_unanswered_gf180mcuD");
    let unanswered = report("bare_unanswered_gf180mcuD");
    assert_eq!(unanswered.unchecked, "gf180mcuD answers it unchecked: r");
}

#[test]
fn a_figure_that_the_answer_leaves_unchecked_holds_nothing() {
    // gf180mcuD's own answer, unfilled: each finding unchecked, with the
    // reasons.
    let found = report("unfilled_gf180mcuD");
    assert_eq!(found.error, "");
    assert!(!found.devices.is_empty());
    for device in &found.devices {
        assert!(
            device.drain.unchecked.contains("14.1.4.1 a, gives no V_DS"),
            "{}",
            device.drain.unchecked
        );
        assert!(!device.drain.over);
    }
}

#[test]
fn the_action_on_the_cycling_inverter_simulated() {
    // The action's program, given its readings, the activity simulated in
    // process: the inverter's least-length devices switch across the
    // supply, each conducting at its most V_DS, and its NMOS's current
    // reverses only where its output is kicked past a rail.
    let found = report("simulated_gf180mcuD");
    assert_eq!(found.error, "");
    let by_item = findings(&found);
    assert!(by_item["MN: V_DS"].over);
    assert!(by_item["MP: V_DS"].over);
    assert!(!by_item["MN: bidirectional"].over);
}
