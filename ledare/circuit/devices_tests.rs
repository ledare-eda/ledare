// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    CurrentSource, IdealCapacitor, IdealInductor, IdealResistor, Mosfet, PdkCapacitor, PdkDiode,
    PdkResistor, Switch, Vccs, Vcvs, VoltageSource,
};

/// A value of each kind, empty, in `Kind::ALL`'s order.
fn values() -> Vec<device::Kind> {
    vec![
        Mosfet::default().into(),
        PdkResistor::default().into(),
        PdkCapacitor::default().into(),
        PdkDiode::default().into(),
        IdealResistor::default().into(),
        IdealCapacitor::default().into(),
        IdealInductor::default().into(),
        VoltageSource::default().into(),
        CurrentSource::default().into(),
        Vcvs::default().into(),
        Vccs::default().into(),
        Switch::default().into(),
    ]
}

#[test]
fn each_value_is_of_its_kind_in_the_oneofs_order() {
    let kinds: Vec<Kind> = values().iter().map(Kind::of).collect();
    assert_eq!(kinds, Kind::ALL);
}

#[test]
fn a_kind_is_named_by_its_field() {
    let names: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
    assert_eq!(
        names,
        [
            "mosfet",
            "pdk_resistor",
            "pdk_capacitor",
            "pdk_diode",
            "ideal_resistor",
            "ideal_capacitor",
            "ideal_inductor",
            "voltage_source",
            "current_source",
            "vcvs",
            "vccs",
            "switch",
        ]
    );
}

#[test]
fn a_kinds_terminals_are_its_fields_in_order() {
    // Each terminal on the net of its own name: the value's field of that
    // name holds it, as its Debug writes the fields by their names.
    for value in values() {
        let kind = Kind::of(&value);
        let nets: BTreeMap<String, String> = facts(kind)
            .terminals
            .iter()
            .map(|t| (t.to_string(), format!("net_{t}")))
            .collect();
        let device = placed("X", value, &nets).expect("every terminal has a net");
        let written = format!("{device:?}");
        for terminal in facts(kind).terminals {
            assert!(
                written.contains(&format!("{terminal}: \"net_{terminal}\"")),
                "{}: {written}",
                kind.name()
            );
        }
        let read: Vec<(&str, &str)> = terminals(&device).expect("a kind");
        let expected: Vec<(&str, String)> = facts(kind)
            .terminals
            .iter()
            .map(|t| (*t, format!("net_{t}")))
            .collect();
        assert_eq!(
            read,
            expected
                .iter()
                .map(|(t, n)| (*t, n.as_str()))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn the_ends_are_terminals() {
    for kind in Kind::ALL {
        let facts = facts(kind);
        if let Some((a, b)) = facts.ends {
            assert!(facts.terminals.contains(&a) && facts.terminals.contains(&b));
        }
    }
}

#[test]
fn the_ideal_kinds_are_the_last_eight() {
    let ideal: Vec<bool> = Kind::ALL.iter().map(|kind| facts(*kind).ideal).collect();
    assert_eq!(
        ideal,
        [
            false, false, false, false, true, true, true, true, true, true, true, true
        ]
    );
}

#[test]
fn a_device_of_no_kind_has_none() {
    let device = Device {
        name: "M\n1".to_string(),
        ..Default::default()
    };
    assert_eq!(kind(&device), None);
    assert_eq!(
        terminals(&device),
        Err(Unsupported("device 'M\\n1' has no kind".to_string()))
    );
}

#[test]
fn placing_keeps_the_values_fields_and_fails_on_a_missing_terminal() {
    let mosfet = Mosfet {
        d: "old".to_string(),
        cell: "nfet".to_string(),
        finger_width_nm: 420,
        ..Default::default()
    };
    let nets: BTreeMap<String, String> = [("d", "y"), ("g", "a"), ("s", "vss"), ("b", "vss")]
        .iter()
        .map(|(t, n)| (t.to_string(), n.to_string()))
        .collect();
    let device = placed("MN", mosfet.clone().into(), &nets).expect("placed");
    assert_eq!(device.name, "MN");
    let Some(device::Kind::Mosfet(placed_mosfet)) = &device.kind else {
        panic!("not a MOSFET");
    };
    assert_eq!(
        (placed_mosfet.d.as_str(), placed_mosfet.g.as_str()),
        ("y", "a")
    );
    assert_eq!(placed_mosfet.cell, "nfet");
    assert_eq!(placed_mosfet.finger_width_nm, 420);

    let mut lacking = nets.clone();
    lacking.remove("s");
    lacking.remove("b");
    assert_eq!(
        placed("MN", mosfet.into(), &lacking),
        Err(Missing("MN's terminal s".to_string()))
    );
}
