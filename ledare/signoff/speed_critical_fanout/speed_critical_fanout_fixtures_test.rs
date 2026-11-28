//! The speed-critical fanout's check on circuits that the schematic API
//! builds (speed_critical_fanout_fixtures.py), held to a figure of the
//! test's own, 10, as GF180MCU's: a net at the figure and one over it, a
//! device's fingers and copies, what counts as a gate on the net, a placed
//! block's gates and its own statement, a block that states nothing, an
//! answer without a figure, and SPICE text; and the program's reports of the
//! circuits alone, held to each PDK's answer, gf180mcuD's figure and
//! sky130A's Ledare's estimate, as the Python's report tests read them. The
//! reports' part that the check writes is the golden test's
//! (testdata/speed_critical_fanout_reports_golden.txtpb).

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::module;
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::{SignoffFinding, SignoffReport};
use signoff_fixtures::{circuit, circuit_report};
use signoff_items::Unicode;
use signoff_rust_proto::ledare::{
    FanoutLimit, SpeedCriticalFanout, speed_critical_fanout as answer,
};
use speed_critical_fanout::{Error, Net, findings, held, nets};

const PACKAGE: &str = "ledare/signoff/speed_critical_fanout";
const HAZARD: &str = "speed_critical_fanout";

/// GF180MCU's 14.1.4.1 c: "high fanout (>10)".
const FIGURE: i32 = 10;

/// The test's own answer, at most `FIGURE` devices, a guideline.
fn figure() -> SpeedCriticalFanout {
    SpeedCriticalFanout {
        answer: Some(answer::Answer::Limits(Box::new(FanoutLimit {
            at_most: FIGURE,
            ..Default::default()
        }))),
        source: "a test's".to_string(),
        guideline: true,
        ..Default::default()
    }
}

/// The findings of the circuit of `fixture`, on gf180mcuD, by `hazard`.
fn found(fixture: &str, hazard: &SpeedCriticalFanout) -> Vec<SignoffFinding> {
    findings(
        &circuit(PACKAGE, &format!("{fixture}_gf180mcuD")),
        hazard,
        &Unicode,
    )
    .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// Each finding's item of `fixture`'s circuit, with its fanout.
fn fanout(fixture: &str, hazard: &SpeedCriticalFanout) -> BTreeMap<String, f64> {
    found(fixture, hazard)
        .into_iter()
        .map(|f| (f.item, f.value))
        .collect()
}

fn of(fixture: &str) -> Vec<Net> {
    nets(&circuit(PACKAGE, &format!("{fixture}_gf180mcuD")), &Unicode)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// As unittest's assertAlmostEqual: equal to 7 decimal places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-8
}

/// A stated net that drives 10 devices' gates, and one that drives 11:
/// each a finding against the figure, its ratio the count's over it, which
/// the sign-off test's judge holds met at 10 and short at 11
/// (speed_critical_fanout_test.py, on the program's reports of them).
#[test]
fn a_fanout_of_the_figure_passes_and_one_more_fails() {
    for count in [10, 11] {
        let found = found(&format!("gates_{count}"), &figure());
        assert_eq!(found.len(), 1, "{count}");
        let finding = &found[0];
        assert_eq!(
            (
                finding.hazard.as_str(),
                finding.item.as_str(),
                finding.unit.as_str()
            ),
            (HAZARD, "clk", "devices")
        );
        assert_eq!(finding.value, f64::from(count));
        assert_eq!(finding.limit, f64::from(FIGURE));
        assert!(close(finding.ratio, f64::from(count) / f64::from(FIGURE)));
        assert!(!finding.at_least);
        assert_eq!(
            (finding.source.as_str(), finding.guideline),
            ("a test's", true)
        );
    }
    assert_eq!(
        found("gates_11", &figure())[0].context,
        "M1, M2, M3 and 8 more"
    );
    assert_eq!(found("gates_4", &figure())[0].context, "M1, M2, M3 and M4");
}

/// A device's fingers and its multiplier are one input, as a logic gate's:
/// 11 devices of 3 fingers, or of a multiplier of 3, are 11, and 4 such are
/// 4, under the figure though their fingers are 12, as the sign-off test's
/// judge holds them (speed_critical_fanout_test.py).
#[test]
fn a_device_of_several_fingers_or_copies_counts_once() {
    for part in ["fingers3", "copies3"] {
        assert_eq!(
            fanout(&format!("{part}_gates_11"), &figure()),
            BTreeMap::from([("clk".to_string(), 11.0)]),
            "{part}"
        );
        let four = found(&format!("{part}_gates_4"), &figure());
        assert_eq!(four.len(), 1, "{part}");
        assert_eq!(four[0].value, 4.0);
        assert!(close(four[0].ratio, 0.4), "{part}");
    }
}

/// A device whose drain or source alone is on the net, a resistor and a
/// capacitor on it drive nothing that the net's edges switch; a MOSFET
/// whose gate and drain are both on it counts once; and the count stops at
/// the net: the gates that the resistor, R1, or a conducting channel, M4's,
/// carry it on to, M2's and M5's, are another net's.
#[test]
fn only_a_gate_on_the_net_is_its_fanout() {
    let found = of("loads");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "clk");
    assert_eq!(found[0].devices, ["M1", "M3"]);
}

/// The devices of a block that the stated net drives through its port
/// count, at every level, each by its path, each placement once: two
/// children of 5 and one of the parent's own, 11, over the figure. One level
/// up, through a block that states nothing itself, the parent's net drives
/// them too.
#[test]
fn a_placed_blocks_gates_count_through_its_port() {
    let middle = of("middle");
    assert_eq!(middle.len(), 1);
    assert_eq!(middle[0].devices[..3], ["M1", "X1:M1", "X1:M2"]);
    assert_eq!(middle[0].devices.len(), 11);
    assert_eq!(
        fanout("parent", &figure()),
        BTreeMap::from([("X3/clk".to_string(), 11.0), ("ck".to_string(), 11.0)])
    );
    let parent = circuit(PACKAGE, "parent_gf180mcuD");
    assert_eq!(held(&parent, &Unicode), Ok(2));
    let nets: BTreeMap<String, Vec<String>> = of("parent")
        .into_iter()
        .map(|n| (n.item, n.devices))
        .collect();
    assert!(nets["ck"].iter().any(|d| d == "X3:M1"));
    assert!(nets["ck"].iter().any(|d| d == "X3/X2:M5"));
    // The child's stated clock is the parent's ck, which its port carries
    // out: each finding is of the block's net, and of every device that
    // its fanout counts.
    for finding in found("parent", &figure()) {
        assert_eq!(finding.nets, ["ck"], "{}", finding.item);
        assert_eq!(finding.devices.len() as f64, finding.value);
    }
}

/// A child's stated net is held within the child, where it is placed, by
/// its path, whatever else the parent's net drives: its own block's check
/// holds the same.
#[test]
fn a_placed_blocks_statement_stays_its_own() {
    assert_eq!(
        fanout("own_statement", &figure()),
        BTreeMap::from([("X1/clk".to_string(), 4.0)])
    );
    assert_eq!(found("own_statement", &figure())[0].nets, ["clk"]);
}

/// A circuit whose modules state no net speed-critical, however many gates
/// its clock drives, has no stated net to check: no finding, and the check
/// holds nothing.
#[test]
fn a_block_that_states_no_net_has_no_finding() {
    assert_eq!(found("unstated_12", &figure()), Vec::new());
    assert_eq!(
        held(&circuit(PACKAGE, "unstated_12_gf180mcuD"), &Unicode),
        Ok(0)
    );
}

#[test]
fn an_answer_without_a_figure_finds_nothing() {
    let unchecked = SpeedCriticalFanout {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(fanout("gates_12", &unchecked), BTreeMap::new());
}

/// A child of SPICE text hides its devices: the check's error, naming its
/// placement and its module.
#[test]
fn spice_text_hides_its_devices() {
    let package = circuit(PACKAGE, "spice_gf180mcuD");
    let spice: Vec<&str> = package
        .modules
        .iter()
        .filter(|m| matches!(m.body, Some(module::Body::ExternalSpice(_))))
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(spice.len(), 1);
    match findings(&package, &figure(), &Unicode) {
        Err(Error::Spice(words)) => assert!(
            words.contains(&format!("X1, a module of SPICE text ({})", spice[0])),
            "{words}"
        ),
        other => panic!("{other:?}"),
    }
}

/// The check's part of the program's report of the circuit alone of
/// `fixture`, as the Python's report tests read it: its findings, errors,
/// run and estimates.
fn part(fixture: &str) -> (SignoffReport, Vec<SignoffFinding>) {
    let whole = circuit_report(PACKAGE, fixture);
    let held = whole
        .findings
        .iter()
        .filter(|f| f.hazard == HAZARD)
        .cloned()
        .collect();
    (whole, held)
}

/// gf180mcuD's figure, GF180MCU's 14.1.4.1 c's, from its sign-off file.
#[test]
fn gf180mcud_holds_its_own_figure() {
    let (whole, found) = part("gates_11_gf180mcuD");
    assert!(whole.checked.iter().any(|h| h == HAZARD));
    assert_eq!(found.len(), 1);
    let finding = &found[0];
    assert_eq!(finding.limit, 10.0);
    assert_eq!(finding.source, "GF180MCU design manual, 14.1.4.1 c");
    assert!(finding.guideline);
    assert_eq!(finding.estimate, "");
    assert!(!whole.estimated.iter().any(|e| e.hazard == HAZARD));
}

/// SkyWater gives no figure: Ledare's estimate, GF180MCU's, holds the net,
/// which the report names with the net that it held; a block that states
/// none has no finding, and the estimate held nothing.
#[test]
fn sky130a_holds_ledares_estimate() {
    let (whole, found) = part("gates_11_sky130A");
    assert!(whole.checked.iter().any(|h| h == HAZARD));
    assert!(!whole.unchecked.iter().any(|u| u.hazard == HAZARD));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].estimate, "estimated_speed_critical_fanout");
    assert_eq!(found[0].limit, 10.0);
    let estimated: Vec<(&str, i32)> = whole
        .estimated
        .iter()
        .filter(|e| e.hazard == HAZARD)
        .map(|e| (e.estimate.as_str(), e.held))
        .collect();
    assert_eq!(estimated, [("estimated_speed_critical_fanout", 1)]);
    let (none, found) = part("unstated_11_sky130A");
    assert_eq!(found, Vec::new());
    let held: Vec<i32> = none
        .estimated
        .iter()
        .filter(|e| e.hazard == HAZARD)
        .map(|e| e.held)
        .collect();
    assert_eq!(held, [0]);
}
