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

#[test]
fn pdk_passive_kinds_distinguishes_resistors_capacitors_and_cards() {
    use circuit_rust_proto::ledare::{Module, Netlist};

    let netlist_pkg = |devices: Vec<Device>| Package {
        top: "t".to_string(),
        modules: vec![Module {
            name: "t".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let dev = |name: &str, kind: device::Kind| Device {
        name: name.to_string(),
        kind: Some(kind),
        ..Default::default()
    };

    // Ideal elements, MOSFETs, and PDK diodes count as neither.
    let none = netlist_pkg(vec![
        dev("M1", Mosfet::default().into()),
        dev("D1", PdkDiode::default().into()),
        dev("R1", IdealResistor::default().into()),
        dev("C1", IdealCapacitor::default().into()),
    ]);
    assert_eq!(pdk_passive_kinds(&none), PassiveKinds::NONE);
    assert!(!pdk_passives(&none));

    let res_only = netlist_pkg(vec![
        dev("M1", Mosfet::default().into()),
        dev("R1", PdkResistor::default().into()),
    ]);
    assert_eq!(
        pdk_passive_kinds(&res_only),
        PassiveKinds {
            resistors: true,
            capacitors: false,
        }
    );
    assert!(pdk_passives(&res_only));

    let cap_only = netlist_pkg(vec![
        dev("M1", Mosfet::default().into()),
        dev("C1", PdkCapacitor::default().into()),
    ]);
    assert_eq!(
        pdk_passive_kinds(&cap_only),
        PassiveKinds {
            resistors: false,
            capacitors: true,
        }
    );
    assert!(pdk_passives(&cap_only));

    let both = netlist_pkg(vec![
        dev("R1", PdkResistor::default().into()),
        dev("C1", PdkCapacitor::default().into()),
    ]);
    assert_eq!(pdk_passive_kinds(&both), PassiveKinds::ALL);
    assert!(pdk_passives(&both));

    let cards = Package {
        top: "t".to_string(),
        modules: vec![Module {
            name: "t".to_string(),
            body: Some(module::Body::Cards(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(pdk_passive_kinds(&cards), PassiveKinds::ALL);
    assert!(pdk_passives(&cards));

    assert!(PassiveKinds::NONE.subset_of(PassiveKinds::NONE));
    assert!(PassiveKinds::NONE.subset_of(pdk_passive_kinds(&res_only)));
    assert!(pdk_passive_kinds(&res_only).subset_of(PassiveKinds::ALL));
    assert!(!pdk_passive_kinds(&res_only).subset_of(pdk_passive_kinds(&cap_only)));
    assert!(!pdk_passive_kinds(&cap_only).subset_of(pdk_passive_kinds(&res_only)));
    assert_eq!(
        pdk_passive_kinds(&res_only).union(pdk_passive_kinds(&cap_only)),
        PassiveKinds::ALL
    );
}
