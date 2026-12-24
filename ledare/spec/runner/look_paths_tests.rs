// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests of a look's paths inside the block, each held to what its kind
//! says that it names on a schematic.

use buffa::EnumValue;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkDiode, Port, device, module,
};
use pdk_rust_proto::ledare::{DiodeClass, Pdk, diode_class};
use reference_kinds::Kind;
use spec_format::{CURRENT, Inside, VOLTAGE, Vector};

use super::{Fault, walked};

/// A schematic of a stage whose top places an instance, `X1`, of a module
/// of its own: each its nets, its ports and a MOSFET.
fn schematic() -> Package {
    let mosfet = |name: &str, d: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: "vin".to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let port = |name: &str| Port {
        name: name.to_string(),
        ..Default::default()
    };
    Package {
        top: "stage".to_string(),
        modules: vec![
            Module {
                name: "stage".to_string(),
                ports: vec![port("vin"), port("vout"), port("vss")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["mid", "vin", "vout", "vss"].map(String::from).to_vec(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "inner".to_string(),
                        connections: vec![Connection {
                            port: "a".to_string(),
                            net: "vin".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    devices: vec![mosfet("M1", "mid")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "inner".to_string(),
                ports: vec![port("a")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["a", "n1"].map(String::from).to_vec(),
                    devices: vec![mosfet("M2", "n1")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn inside(word: &'static str, kind: Kind, path: &str) -> Inside {
    Inside {
        query: "q".to_string(),
        activity: false,
        vector: Vector {
            word,
            kind,
            name: format!("DUT/{path}"),
        },
        at: None,
    }
}

fn messages(faults: Vec<Fault>) -> Vec<String> {
    faults.into_iter().map(|(_, message)| message).collect()
}

/// The refusals of `found` on `schematic`, of a look that reads an extracted
/// circuit where `extracted`.
fn refused(found: &[Inside], schematic: &Package, extracted: bool) -> Vec<String> {
    messages(walked(found, schematic, &Pdk::default(), extracted).faults)
}

#[test]
fn a_path_names_what_its_kind_says_on_the_schematic() {
    let schematic = schematic();
    let found = [
        inside(VOLTAGE, Kind::Net, "mid"),
        inside(VOLTAGE, Kind::Net, "X1/n1"),
        inside(VOLTAGE, Kind::Terminal, "M1.g"),
        inside(VOLTAGE, Kind::Terminal, "X1/M2.d"),
        inside(VOLTAGE, Kind::PartPort, "X1.a"),
        inside(CURRENT, Kind::Terminal, "M1.d"),
        inside(CURRENT, Kind::Terminal, "X1/M2.g"),
    ];
    for extracted in [false, true] {
        assert_eq!(refused(&found, &schematic, extracted), Vec::<String>::new());
    }
    assert_eq!(
        refused(
            &[
                inside(VOLTAGE, Kind::Net, "tail"),
                inside(VOLTAGE, Kind::Net, "X1/zz"),
                inside(VOLTAGE, Kind::Net, "X1/a"),
                inside(VOLTAGE, Kind::Terminal, "M1.b"),
                inside(VOLTAGE, Kind::Terminal, "M1.q"),
                inside(VOLTAGE, Kind::PartPort, "X1.zz"),
                inside(VOLTAGE, Kind::Terminal, "M9.d"),
                inside(CURRENT, Kind::Terminal, "M1.q"),
                inside(CURRENT, Kind::Terminal, "M9.d"),
                inside(CURRENT, Kind::Terminal, "X9/M1.d"),
                inside(CURRENT, Kind::PartPort, "X1.a"),
            ],
            &schematic,
            false
        ),
        [
            "v(net(\"DUT/tail\")) names nothing of the block's schematic: probe 'DUT/tail': stage has no instance 'tail' or net 'tail'",
            "v(net(\"DUT/X1/zz\")) names nothing of the block's schematic: probe 'DUT/X1/zz': inner has no instance 'zz' or net 'zz'",
            "v(net(\"DUT/X1/a\")) names nothing of the block's schematic: probe 'DUT/X1/a': 'a' is a port of inner; probe the net that it is connected to",
            "v(term(\"DUT/M1.b\")) is refused: reading 'DUT/M1.b': 'b' is a MOSFET's body, the substrate or a well, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "v(term(\"DUT/M1.q\")) names nothing of the block's schematic: reading 'DUT/M1.q': 'q' isn't a terminal of 'M1', whose terminals are d, g, s",
            "v(port(\"DUT/X1.zz\")) names nothing of the block's schematic: reading 'DUT/X1.zz': 'X1' has no port 'zz', as inner declares none of the name: its ports are a",
            "v(term(\"DUT/M9.d\")) names nothing of the block's schematic: reading 'DUT/M9.d': stage has no device or instance 'M9'; a voltage is read at a device's terminal or an instance's port by its path, the instances that hold the part, joined by a slash, and the part's name and the terminal's or the port's, joined by a dot, as DUT/M1.g or DUT/X1.out",
            "i(term(\"DUT/M1.q\")) names nothing of the block's schematic: M1 has no terminal q: its terminals are d, g, s and b",
            "i(term(\"DUT/M9.d\")) names nothing of the block's schematic: stage has no device M9: its devices are M1",
            "i(term(\"DUT/X9/M1.d\")) names nothing of the block's schematic: stage has no instance X9",
            "i(port(\"DUT/X1.a\")) names nothing of the block's schematic: stage has no device X1: its devices are M1",
        ]
    );
}

#[test]
fn a_voltage_is_read_at_a_terminal_of_a_device_and_a_port_of_a_block() {
    let vectors = [
        inside(VOLTAGE, Kind::PartPort, "M1.g"),
        inside(VOLTAGE, Kind::Terminal, "X1.a"),
    ];
    assert_eq!(
        refused(&vectors, &schematic(), false),
        [
            "v(port(\"DUT/M1.g\")) is refused: a device has terminals and a block has ports: write v(term(\"DUT/M1.g\"))",
            "v(term(\"DUT/X1.a\")) is refused: a device has terminals and a block has ports: write v(port(\"DUT/X1.a\"))",
        ]
    );
}

#[test]
fn a_net_of_a_connections_name_is_the_connections() {
    // A net named `M1.d`, on which M1's drain isn't.
    let mut schematic = schematic();
    let Some(module::Body::Netlist(stage)) = &mut schematic.modules[0].body else {
        panic!("a netlist");
    };
    stage.nets.push("M1.d".to_string());
    for extracted in [false, true] {
        assert_eq!(
            refused(
                &[
                    inside(VOLTAGE, Kind::Net, "M1.d"),
                    inside(VOLTAGE, Kind::Terminal, "M1.d"),
                    inside(VOLTAGE, Kind::ExtractedNet, "M1.d"),
                ],
                &schematic,
                extracted
            ),
            [
                "v(net(\"DUT/M1.d\")) names a device's terminal or an instance's port, whose voltage is read where it is: write v(term(\"DUT/M1.d\"))",
                "v(extracted_net(\"DUT/M1.d\")) names a device's terminal or an instance's port of the block's schematic, before layout and after: write v(term(\"DUT/M1.d\"))",
            ]
        );
    }
}

#[test]
fn an_extracted_net_is_one_that_the_schematic_lacks() {
    let schematic = schematic();
    let found = [
        inside(VOLTAGE, Kind::ExtractedNet, "mid.t1"),
        inside(VOLTAGE, Kind::ExtractedNet, "X1/n1.t3"),
        // A terminal that M1 lacks names nothing of the schematic, and a node
        // may have the name.
        inside(VOLTAGE, Kind::ExtractedNet, "M1.t1"),
    ];
    let walk = walked(&found, &schematic, &Pdk::default(), true);
    assert_eq!(messages(walk.faults), Vec::<String>::new());
    assert_eq!(
        messages(walk.left),
        [
            "v(extracted_net(\"DUT/mid.t1\")) of query q is left to the look's tables, which read the extracted circuit",
            "v(extracted_net(\"DUT/X1/n1.t3\")) of query q is left to the look's tables, which read the extracted circuit",
            "v(extracted_net(\"DUT/M1.t1\")) of query q is left to the look's tables, which read the extracted circuit",
        ]
    );
    assert_eq!(
        refused(&found[..1], &schematic, false),
        [
            "v(extracted_net(\"DUT/mid.t1\")) names a net of an extracted circuit, and the look reads none: set postlayout = True on its target, or read a net, a terminal or a port of the schematic"
        ]
    );
    // What the schematic names, a body too, has the schematic's kind.
    assert_eq!(
        refused(
            &[
                inside(VOLTAGE, Kind::ExtractedNet, "mid"),
                inside(VOLTAGE, Kind::ExtractedNet, "M1.b"),
                inside(VOLTAGE, Kind::ExtractedNet, "X1/a"),
                inside(VOLTAGE, Kind::Net, "mid.t1"),
            ],
            &schematic,
            true
        ),
        [
            "v(extracted_net(\"DUT/mid\")) names a net of the block's schematic, before layout and after: write v(net(\"DUT/mid\"))",
            "v(extracted_net(\"DUT/M1.b\")) is refused: reading 'DUT/M1.b': 'b' is a MOSFET's body, the substrate or a well, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "v(extracted_net(\"DUT/X1/a\")) is refused: probe 'DUT/X1/a': 'a' is a port of inner; probe the net that it is connected to",
            "v(net(\"DUT/mid.t1\")) names nothing of the block's schematic: probe 'DUT/mid.t1': stage has no instance 'mid.t1' or net 'mid.t1'; a net that the extracted circuit alone names is v(extracted_net(\"DUT/mid.t1\"))",
        ]
    );
}

#[test]
fn a_refusal_offers_no_reference_that_is_refused_too() {
    let schematic = schematic();
    // A body, at which no voltage is read, and a net of an activity's query,
    // which reads no extracted circuit whatever the look's target does.
    let body = inside(VOLTAGE, Kind::Net, "M1.b");
    let activity = Inside {
        activity: true,
        ..inside(VOLTAGE, Kind::Net, "mid.t1")
    };
    assert_eq!(
        refused(&[body, activity], &schematic, true),
        [
            "v(net(\"DUT/M1.b\")) is refused: reading 'DUT/M1.b': 'b' is a MOSFET's body, the substrate or a well, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
            "v(net(\"DUT/mid.t1\")) names nothing of the block's schematic: probe 'DUT/mid.t1': stage has no instance 'mid.t1' or net 'mid.t1'",
        ]
    );
}

#[test]
fn a_reference_keeps_its_kind_over_a_blocks_variants() {
    // `X1.a` is a connection of one variant and, of one that places no X1, a node
    // that its extraction may name: no reference is both.
    let placed = schematic();
    let mut flat = schematic();
    let Some(module::Body::Netlist(stage)) = &mut flat.modules[0].body else {
        panic!("a netlist");
    };
    stage.instances.clear();
    let connection = [inside(VOLTAGE, Kind::PartPort, "X1.a")];
    let node = [inside(VOLTAGE, Kind::ExtractedNet, "X1.a")];
    assert_eq!(refused(&connection, &placed, true), Vec::<String>::new());
    assert_eq!(refused(&node, &flat, true), Vec::<String>::new());
    assert_eq!(refused(&connection, &flat, true).len(), 1);
    assert_eq!(
        refused(&node, &placed, true),
        [
            "v(extracted_net(\"DUT/X1.a\")) names a device's terminal or an instance's port of the block's schematic, before layout and after: write v(port(\"DUT/X1.a\"))"
        ]
    );
}

/// A diode's side in the substrate or a well has no voltage of its own, which
/// the PDK's class of its cell says.
#[test]
fn a_diodes_other_side_is_refused() {
    let mut schematic = schematic();
    let Some(module::Body::Netlist(stage)) = &mut schematic.modules[0].body else {
        panic!("a netlist");
    };
    stage.devices.push(Device {
        name: "D1".to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: "vss".to_string(),
            c: "mid".to_string(),
            cell: "ndiode".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let pdk = Pdk {
        diode_classes: vec![DiodeClass {
            cell: "ndiode".to_string(),
            junction: EnumValue::Known(diode_class::Junction::N_IN_SUBSTRATE),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = [
        inside(VOLTAGE, Kind::Terminal, "D1.c"),
        inside(VOLTAGE, Kind::Terminal, "D1.a"),
    ];
    assert_eq!(
        messages(walked(&found, &schematic, &pdk, false).faults),
        [
            "v(term(\"DUT/D1.a\")) is refused: reading 'DUT/D1.a': 'a' is an N+ diode's anode, the substrate, which devices share, and no device's own terminal, so no voltage is read at it; its net is read by its name",
        ]
    );
}
