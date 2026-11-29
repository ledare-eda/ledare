// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Device, Instance, Intent, Module, Mosfet, Netlist, Polarity, SymmetryPair, device, intent,
};

fn nmos(name: &str, [d, g, s, b]: [&str; 4]) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// A differential pair whose M1 and M2 are the pair `a`, `b`, M2's gate on
/// `gate2`, and the instances given.
fn pair(a: &str, b: &str, gate2: &str, instances: Vec<Instance>) -> Package {
    Package {
        modules: vec![Module {
            name: "pair".to_string(),
            body: Some(
                Netlist {
                    nets: ["i1", "i2", "o1", "o2", "t", "bias", "vss"]
                        .map(str::to_string)
                        .to_vec(),
                    devices: vec![
                        nmos("M0", ["t", "bias", "vss", "vss"]),
                        nmos("M1", ["o1", "i1", "t", "vss"]),
                        nmos("M2", ["o2", gate2, "t", "vss"]),
                    ],
                    instances,
                    intents: vec![Intent {
                        kind: Some(intent::Kind::from(SymmetryPair {
                            a: a.to_string(),
                            b: b.to_string(),
                            ..Default::default()
                        })),
                        ..Default::default()
                    }],
                    ..Default::default()
                }
                .into(),
            ),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn image(net: &str, image: &str) -> NetImage {
    NetImage {
        net: net.to_string(),
        image: image.to_string(),
        ..Default::default()
    }
}

#[test]
fn the_images_are_the_nets_whose_image_is_another_sorted() {
    assert_eq!(
        images(&pair("M1", "M2", "i2", vec![]), "pair"),
        Ok(NetImages {
            images: vec![
                image("i1", "i2"),
                image("i2", "i1"),
                image("o1", "o2"),
                image("o2", "o1"),
            ],
            ..Default::default()
        })
    );
}

#[test]
fn pairs_that_are_no_symmetry_say_why() {
    let found = images(&pair("M1", "M1", "i2", vec![]), "pair");
    assert_eq!(
        found,
        Ok(NetImages {
            no_symmetry: "pair: M1 is paired with itself".to_string(),
            ..Default::default()
        })
    );
}

#[test]
fn a_lookup_that_fails_is_an_error() {
    let lacking = Instance {
        name: "X1".to_string(),
        module: "nowhere".to_string(),
        ..Default::default()
    };
    assert!(matches!(
        images(&pair("M1", "M2", "i2", vec![lacking]), "pair"),
        Err(Failure::Missing(_))
    ));
    assert!(matches!(
        images(&pair("M1", "M2", "i2", vec![]), "nowhere"),
        Err(Failure::Missing(_))
    ));
    let mut no_kind = pair("M1", "M2", "i2", vec![]);
    if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
        &mut no_kind.modules[0].body
    {
        netlist.devices.push(Device::default());
    }
    assert!(matches!(
        images(&no_kind, "pair"),
        Err(Failure::Unsupported(_))
    ));
}
