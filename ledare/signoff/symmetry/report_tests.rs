// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The report held to what check.py's `report_of` wrote of the same
//! readings: its fields of the pairs' comparison and of the groups', and
//! what the spec says of its typical DC state.

use buffa::MessageField;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card, Item, Netlist, Terminals, item,
};

use super::*;
use crate::groups::tests::{extracted, pair};

/// The pair's extracted netlist, its drains wired to their pins, outp's by
/// 1 ohm and outn's by 3, so that the pairs' resistances are compared on
/// every net and the drains' differ.
fn netlist() -> Netlist {
    let mut found = extracted();
    for line in ["R5 outp outp.n1 1", "R6 outn outn.n1 3"] {
        found.body.push(Item {
            item: Some(item::Item::Card(Box::new(Card {
                words: line.split(' ').map(String::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    found
}

/// The readings of the pair's extracted netlist, of a block with a spec
/// that declares `state`, uncalibrated.
fn readings(state: Option<&str>) -> SymmetryReadings {
    SymmetryReadings {
        spec: true,
        typical_state: state.map(str::to_string),
        netlist: MessageField::some(netlist()),
        ..Default::default()
    }
}

#[test]
fn a_pair_s_report_holds_both_comparisons() {
    let found = report(
        &pair(&[&["M2", "M1"]]),
        "gf180mcuD",
        &HashMap::new(),
        &readings(Some("fed")),
        None,
    )
    .unwrap();
    assert_eq!(
        (found.cell.as_str(), found.pdk.as_str(), found.symmetric),
        ("top", "gf180mcuD", true)
    );
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("the DC state fed", "")
    );
    // The pairs': each comparison, its count, and the mismatch of the
    // drains' resistances to their pins, 1 ohm against 3.
    assert_eq!(found.compared, found.comparisons.len() as i64);
    assert!(found.compared > 0);
    assert_eq!(found.mismatches.len(), 1);
    let mismatch = &found.mismatches[0];
    assert_eq!(
        (
            mismatch.quantity.as_str(),
            mismatch.mirror.as_str(),
            mismatch.unit.as_str()
        ),
        (
            "resistance on outn between M2.d and the pin",
            "resistance on outp between M1.d and the pin",
            "ohm"
        )
    );
    assert_eq!((mismatch.value, mismatch.mirror_value), (3.0, 1.0));
    // What each is of, as the sign-off table's places name it.
    assert_eq!(
        (
            &mismatch.nets[..],
            &mismatch.devices[..],
            &mismatch.mirror_nets[..],
            &mismatch.mirror_devices[..]
        ),
        (
            &["outn".to_string()][..],
            &["M2".to_string()][..],
            &["outp".to_string()][..],
            &["M1".to_string()][..]
        )
    );
    let held = (found.comparisons.iter())
        .find(|c| c.quantity == mismatch.quantity)
        .unwrap();
    assert_eq!(
        (
            &held.nets,
            &held.devices,
            &held.mirror_nets,
            &held.mirror_devices
        ),
        (
            &mismatch.nets,
            &mismatch.devices,
            &mismatch.mirror_nets,
            &mismatch.mirror_devices
        )
    );
    // Every comparison names its nets and its image's.
    assert!((found.comparisons.iter()).all(|c| !c.nets.is_empty() && !c.mirror_nets.is_empty()));
    // The group's: its drops unchecked, uncalibrated, for the reason that
    // the spec gives; its coupling left to the pairs.
    let group = &found.groups[0];
    assert_eq!(
        (group.group.as_str(), group.level.as_str()),
        ("M1/M2", "custom")
    );
    assert_eq!(group.members, ["M1", "M2"]);
    let (drops, coupling) = (&group.rules[0], &group.rules[1]);
    assert_eq!(drops.rule, "same drops");
    assert_eq!(
        drops.not_checked,
        "the block's spec declares DC states, but none was measured"
    );
    assert!(drops.worst.as_option().is_none() && drops.shortfalls.is_empty());
    assert_eq!((coupling.compared, coupling.covered), (0, 1));
}

#[test]
fn a_block_without_a_spec_records_no_state() {
    let mut given = readings(Some("fed"));
    given.spec = false;
    given.no_operating_point = Some("refused".into());
    let found = report(&pair(&[]), "gf180mcuD", &HashMap::new(), &given, None).unwrap();
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("", "")
    );
    given.spec = true;
    given.typical_state = None;
    let found = report(&pair(&[]), "gf180mcuD", &HashMap::new(), &given, None).unwrap();
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("", "refused")
    );
}

#[test]
fn a_shortfall_is_the_rule_s_worst_and_listed() {
    // At an operating point of a milliampere through each source: M2's
    // 9 mV against M1's 5 mV, beyond the limit of a tenth of 2 mV.
    let mut given = readings(Some("fed"));
    given.calibrated = true;
    given.has_operating_point = true;
    given.currents = ["M1", "M2"]
        .iter()
        .map(|m| Terminals {
            device: m.to_string(),
            terminals: vec!["d".into(), "s".into()],
            values: vec![1e-3, -1e-3],
            ..Default::default()
        })
        .collect();
    let unit = circuit_rust_proto::ledare::Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    given.sigmas = vec![
        symmetry_readings_rust_proto::ledare::symmetry_readings::Sigma {
            unit: buffa::Message::encode_to_vec(&unit),
            amperes: 1e-3,
            sigma: 2e-3,
            ..Default::default()
        },
    ];
    let found = report(
        &pair(&[&["M1", "M2"]]),
        "gf180mcuD",
        &HashMap::new(),
        &given,
        None,
    )
    .unwrap();
    let drops = &found.groups[0].rules[0];
    assert_eq!((drops.compared, drops.shortfalls.len()), (1, 1));
    assert_eq!((drops.finger_current, drops.unit_sigma), (1e-3, 2e-3));
    let worst = drops.worst.as_option().unwrap();
    assert_eq!(worst, &drops.shortfalls[0]);
    assert_eq!(
        (
            worst.net.as_str(),
            worst.member.as_str(),
            worst.other.as_str(),
            worst.unit.as_str()
        ),
        ("tail", "M1", "M2", "V")
    );
    assert!((worst.limit - 2e-4).abs() < 1e-15);
}

#[test]
fn refusals_come_in_check_py_s_order() {
    // The calibration's, after the pairs' comparison and before the
    // groups'.
    let mut given = readings(None);
    given.calibrated = true;
    given.currents = vec![Terminals {
        device: "M1".into(),
        terminals: vec!["d".into()],
        ..Default::default()
    }];
    assert_eq!(
        report(
            &pair(&[&["M1", "M2"]]),
            "gf180mcuD",
            &HashMap::new(),
            &given,
            None
        ),
        Err(Raised::new(
            "ValueError",
            "zip() argument 2 is shorter than argument 1"
        ))
    );
    // The pairs' comparison's before the calibration's: a card of no words,
    // which the pairs read first.
    let mut empty = given.clone();
    if let Some(netlist) = empty.netlist.as_option_mut() {
        netlist.body.push(Item {
            item: Some(item::Item::Card(Box::default())),
            ..Default::default()
        });
    }
    assert_eq!(
        report(
            &pair(&[&["M1", "M2"]]),
            "gf180mcuD",
            &HashMap::new(),
            &empty,
            None
        ),
        Err(Raised::new("IndexError", "tuple index out of range"))
    );
    // The symmetry intents' first, of a circuit without its top module.
    let mut package = pair(&[]);
    package.top = "missing".into();
    assert_eq!(
        report(&package, "gf180mcuD", &HashMap::new(), &given, None)
            .unwrap_err()
            .class,
        "StopIteration"
    );
}
