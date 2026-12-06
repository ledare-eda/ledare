// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `drawn` on a package of a leaf module (a MOSFET, two MIM capacitors and
//! a resistor), a top module that places it, and a module of SPICE text,
//! each answer what dummies.py's Python gave on the same package before
//! its port: each package whole, as the Python serialized it, and its
//! devices in words, as the Python printed them; dummies_test.py tests the
//! calls from Python.

use super::*;
use buffa::Message;
use circuit_rust_proto::ledare::{
    ExternalSpice, Instance, Mosfet, PdkCapacitor, PdkResistor, device, module::Body,
};

fn mosfet(name: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::from(Mosfet {
            d: "d".to_owned(),
            g: "s".to_owned(),
            s: "d".to_owned(),
            b: "s".to_owned(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn capacitor(name: &str, width_nm: i64, length_nm: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::from(PdkCapacitor {
            a: "a".to_owned(),
            b: "b".to_owned(),
            width_nm,
            length_nm,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn resistor(name: &str, width_nm: i64, length_nm: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::from(PdkResistor {
            a: "a".to_owned(),
            b: "b".to_owned(),
            body: "s".to_owned(),
            width_nm,
            length_nm,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn netlist_module(name: &str, devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_owned(),
        body: Some(Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package() -> Package {
    Package {
        top: "top".to_owned(),
        modules: vec![
            netlist_module(
                "leaf",
                vec![
                    mosfet("M1"),
                    capacitor("C1", 5000, 8000),
                    resistor("R1", 1000, 9000),
                    capacitor("C2", 3000, 4000),
                ],
                vec![],
            ),
            netlist_module(
                "top",
                vec![mosfet("M9")],
                vec![Instance {
                    name: "X1".to_owned(),
                    module: "leaf".to_owned(),
                    ..Default::default()
                }],
            ),
            Module {
                name: "ext".to_owned(),
                body: Some(Body::ExternalSpice(Box::new(ExternalSpice {
                    subckt: "ext".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// The old Python's packages, serialized (deterministic, in hex): the
// package that `package()` builds, and what its `drawn` gave of it in each
// test below, for a test to compare whole, every field of every device.
const INPUT: &str = "0a690a046c65616622611a1c0a024d3152160a01641201731a016422017340e80748f4035002\
     58011a140a024331620e0a016112016228882730c03e38011a150a0252315a0f0a0161120162\
     1a017330e80738a8461a140a024332620e0a016112016228b81730a01f38010a310a03746f70\
     222a120a0a02583112046c6561661a1c0a024d3952160a01641201731a016422017340e80748\
     f403500258010a0c0a036578742a050a036578741203746f70";
const NONE: &str = "0a690a046c65616622611a1c0a024d3152160a01641201731a016422017340e80748f4035002\
     58011a140a024331620e0a016112016228882730c03e38011a150a0252315a0f0a0161120162\
     1a017330e80738a8461a140a024332620e0a016112016228b81730a01f38010a310a03746f70\
     222a120a0a02583112046c6561661a1c0a024d3952160a01641201731a016422017340e80748\
     f403500258010a0c0a036578742a050a036578741203746f70";
const ADDED: &str = "0a87010a046c656166227f1a1c0a024d3152160a01641201731a016422017340e80748f40350\
     0258011a140a024331620e0a016112016228882730c03e38011a150a0252315a0f0a01611201\
     621a017330e80738a8461a140a024332620e0a016112016228b81730a01f38011a1c0a024432\
     52160a01641201731a016422017340e80748f403500258010a6d0a03746f702266120a0a0258\
     3112046c6561661a1c0a024d3952160a01641201731a016422017340e80748f403500258011a\
     1c0a02443152160a01641201731a016422017340e80748f403500258011a1c0a02443152160a\
     01641201731a016422017340e80748f403500258010a0c0a036578742a050a03657874120374\
     6f70";
const TURNED: &str = "0a690a046c65616622611a1c0a024d3152160a01641201731a016422017340e80748f4035002\
     58011a140a024331620e0a016112016228c03e30882738011a150a0252315a0f0a0161120162\
     1a017330e80738a8461a140a024332620e0a016112016228b81730a01f38010a310a03746f70\
     222a120a0a02583112046c6561661a1c0a024d3952160a01641201731a016422017340e80748\
     f403500258010a0c0a036578742a050a036578741203746f70";
const TURNED_AND_ADDED: &str = "0a7d0a046c65616622751a1c0a024d3152160a01641201731a016422017340e80748f4035002\
     58011a140a024331620e0a016112016228c03e30882738011a150a0252315a0f0a0161120162\
     1a017330e80738a8461a140a024332620e0a016112016228b81730a01f38011a120a02443162\
     0c0a01611201622801300238010a310a03746f70222a120a0a02583112046c6561661a1c0a02\
     4d3952160a01641201731a016422017340e80748f403500258010a0c0a036578742a050a0365\
     78741203746f70";
const EXTERNAL: &str = "0a690a046c65616622611a1c0a024d3152160a01641201731a016422017340e80748f4035002\
     58011a140a024331620e0a016112016228882730c03e38011a150a0252315a0f0a0161120162\
     1a017330e80738a8461a140a024332620e0a016112016228b81730a01f38010a310a03746f70\
     222a120a0a02583112046c6561661a1c0a024d3952160a01641201731a016422017340e80748\
     f403500258010a250a03657874221e1a1c0a02443152160a01641201731a016422017340e807\
     48f403500258011203746f70";

/// The package of the hex `text`, the old Python's serialization.
fn python(text: &str) -> Package {
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect();
    Package::decode_from_slice(&bytes).expect("the package decodes")
}

#[test]
fn the_package_is_the_pythons() {
    assert_eq!(package(), python(INPUT));
    assert_eq!(python(INPUT).encode_to_vec(), {
        let bytes: Vec<u8> = (0..INPUT.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&INPUT[i..i + 2], 16).unwrap())
            .collect();
        bytes
    });
}

/// Each module's name, its body's kind, and its devices: each one's name,
/// kind and, of a passive, its width and length, as the Python printed them.
fn shown(package: &Package) -> Vec<String> {
    let mut lines = Vec::new();
    for module in &package.modules {
        let (body, devices) = match &module.body {
            Some(Body::Netlist(netlist)) => ("netlist", &netlist.devices[..]),
            Some(Body::ExternalSpice(_)) => ("external_spice", &[][..]),
            None => ("none", &[][..]),
        };
        lines.push(format!("{} {body}", module.name));
        for device in devices {
            let kind = match &device.kind {
                Some(device::Kind::Mosfet(_)) => "mosfet".to_owned(),
                Some(device::Kind::PdkCapacitor(c)) => {
                    format!("pdk_capacitor {}x{}", c.width_nm, c.length_nm)
                }
                Some(device::Kind::PdkResistor(r)) => {
                    format!("pdk_resistor {}x{}", r.width_nm, r.length_nm)
                }
                Some(
                    device::Kind::PdkDiode(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => "other".to_owned(),
            };
            lines.push(format!("  {} {kind}", device.name));
        }
    }
    lines
}

const LEAF: [&str; 5] = [
    "leaf netlist",
    "  M1 mosfet",
    "  C1 pdk_capacitor 5000x8000",
    "  R1 pdk_resistor 1000x9000",
    "  C2 pdk_capacitor 3000x4000",
];

fn refused(dummies: &[(&str, &[Device])], turned: &[(&str, &[&str])]) -> String {
    match drawn(&package(), dummies, turned) {
        Err(Refusal(words)) => words,
        Ok(drawn) => panic!("drawn: {:?}", shown(&drawn)),
    }
}

#[test]
fn without_dummies_or_turns_the_circuit_is_the_schematics() {
    let found = drawn(&package(), &[], &[]).unwrap();
    assert_eq!(found, package());
    assert_eq!(found, python(NONE));
    assert_eq!(
        shown(&found),
        [
            &LEAF[..],
            &["top netlist", "  M9 mosfet", "ext external_spice"]
        ]
        .concat()
    );
}

#[test]
fn dummies_of_no_module_are_refused_by_their_names_in_order() {
    let d1 = [mosfet("D1")];
    let d2 = [mosfet("D2")];
    let d3 = [mosfet("D3")];
    assert_eq!(
        refused(
            &[
                ("zeta", &d1),
                ("\u{e9}t\u{e9}", &d2),
                ("leaf", &d3),
                ("alpha", &[])
            ],
            &[]
        ),
        "dummies of alpha, zeta, \u{e9}t\u{e9}, which the circuit has no module of"
    );
}

#[test]
fn a_dummy_named_as_a_device_or_an_instance_is_refused() {
    let named = [mosfet("D1"), mosfet("C2")];
    assert_eq!(
        refused(&[("leaf", &named)], &[]),
        "leaf has a device or instance C2, the name of one of its cell's dummies"
    );
    let instance = [mosfet("X1")];
    assert_eq!(
        refused(&[("top", &instance)], &[]),
        "top has a device or instance X1, the name of one of its cell's dummies"
    );
    // Refused though a capacitor of the module was swapped before.
    let turned = [mosfet("M1")];
    assert_eq!(
        refused(&[("leaf", &turned)], &[("leaf", &["C1"])]),
        "leaf has a device or instance M1, the name of one of its cell's dummies"
    );
}

#[test]
fn dummies_are_added_after_the_devices_two_of_one_name_both() {
    let top = [mosfet("D1"), mosfet("D1")];
    let leaf = [mosfet("D2")];
    let found = drawn(&package(), &[("top", &top), ("leaf", &leaf)], &[]).unwrap();
    assert_eq!(found, python(ADDED));
    assert_eq!(
        shown(&found),
        [
            &LEAF[..],
            &[
                "  D2 mosfet",
                "top netlist",
                "  M9 mosfet",
                "  D1 mosfet",
                "  D1 mosfet",
                "ext external_spice"
            ]
        ]
        .concat()
    );
}

#[test]
fn the_turned_capacitors_alone_are_swapped() {
    let found = drawn(
        &package(),
        &[],
        &[("leaf", &["C1", "R1", "M1"]), ("gone", &["C2"])],
    )
    .unwrap();
    assert_eq!(found, python(TURNED));
    assert_eq!(
        shown(&found),
        [
            "leaf netlist",
            "  M1 mosfet",
            "  C1 pdk_capacitor 8000x5000",
            "  R1 pdk_resistor 1000x9000",
            "  C2 pdk_capacitor 3000x4000",
            "top netlist",
            "  M9 mosfet",
            "ext external_spice",
        ]
    );
}

#[test]
fn a_dummy_is_added_after_the_swap_and_not_swapped() {
    let added = [capacitor("D1", 1, 2)];
    let found = drawn(&package(), &[("leaf", &added)], &[("leaf", &["C1", "D1"])]).unwrap();
    assert_eq!(found, python(TURNED_AND_ADDED));
    assert_eq!(
        shown(&found)[..6],
        [
            "leaf netlist",
            "  M1 mosfet",
            "  C1 pdk_capacitor 8000x5000",
            "  R1 pdk_resistor 1000x9000",
            "  C2 pdk_capacitor 3000x4000",
            "  D1 pdk_capacitor 1x2",
        ]
    );
}

#[test]
fn a_module_of_spice_text_that_gets_dummies_becomes_a_netlist_of_them() {
    let added = [mosfet("D1")];
    let found = drawn(&package(), &[("ext", &added)], &[]).unwrap();
    assert_eq!(found, python(EXTERNAL));
    assert_eq!(
        shown(&found)[LEAF.len() + 2..],
        ["ext netlist", "  D1 mosfet"]
    );
}

#[test]
fn the_package_given_is_unchanged() {
    let given = package();
    let added = [mosfet("D1")];
    drawn(&given, &[("leaf", &added)], &[("leaf", &["C1"])]).unwrap();
    assert_eq!(given, package());
}
