// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The block's devices' walk and NumPy's operations on a period, of what
//! the checks' Python tests, which hold them through their extensions,
//! can't reach: NumPy's broadcasting and indexing errors in its words, and
//! the walk's refusals of a top or a module that a circuit lacks, of a
//! device of no kind, and which of several modules of a name it walks.

use super::*;
use circuit_rust_proto::ledare::device;

#[test]
fn numpys_words_of_operands_that_dont_broadcast() {
    let refused = series::zip(&[0.0, 1.0, 2.0], &[0.0, 1.0], |a, b| a - b).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) "
    );
    assert_eq!(
        series::zip(&[1.0], &[0.0, 1.0], |a, b| a - b).ok(),
        Some(vec![1.0, 0.0])
    );
    assert_eq!(
        series::zip(&[] as &[f64], &[1.0], |a, b| a - b).ok(),
        Some(vec![])
    );
    let refused = series::choose(&[true, false, true], &[0.0, 1.0], 0.0).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) () "
    );
    let refused = series::index(0, -1).unwrap_err();
    assert_eq!(
        refused.words,
        "index -1 is out of bounds for axis 0 with size 0"
    );
    let refused = series::masked(&[0.0, 1.0, 2.0], &[true, false]).unwrap_err();
    assert_eq!(
        refused.words,
        "boolean index did not match indexed array along dimension 0; dimension is 3 but \
         corresponding boolean dimension is 2"
    );
}

fn module(
    name: &str,
    devices: &[&str],
    instances: &[(&str, &str)],
) -> circuit_rust_proto::ledare::Module {
    use circuit_rust_proto::ledare::module::Body;
    use circuit_rust_proto::ledare::{Connection, Instance, Mosfet, Netlist};
    circuit_rust_proto::ledare::Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            devices: devices
                .iter()
                .map(|d| Device {
                    name: d.to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "p".to_string(),
                        g: "mid".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            instances: instances
                .iter()
                .map(|(i, m)| Instance {
                    name: i.to_string(),
                    module: m.to_string(),
                    connections: vec![Connection {
                        port: "p".to_string(),
                        net: "out".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}
#[test]
fn devices_placed_in_the_blocks_terms() {
    let dut = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &["M1"], &[("X1", "mid")]),
            module("mid", &["M2"], &[("X3", "leaf")]),
            module("leaf", &["M3"], &[]),
        ],
        ..Default::default()
    };
    let found = placed(&dut).unwrap();
    let names: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|p| {
            (
                p.flat.as_str(),
                p.nets.get(&"d".to_string()).unwrap().as_str(),
                p.nets.get(&"g".to_string()).unwrap().as_str(),
            )
        })
        .collect();
    assert_eq!(
        names,
        vec![
            ("M1", "p", "mid"),
            ("XX1.M2", "out", "X1/mid"),
            // Net out of mid, which no port of mid carries out.
            ("XX1.XX3.M3", "X1/out", "X1/X3/mid"),
        ]
    );
    // Level-1 local_nets: top-cell M1 has none; M2 in X1 sees its port `p` as
    // on_port=true and internal `mid` as on_port=false; M3 in X1/X3 sees `out`
    // (internal to X1) as ("out", false) and its own `mid` as ("X3/mid", false).
    assert!(found[0].local_nets.is_empty());
    assert_eq!(
        found[1].local_nets.get(&"d".to_string()),
        Some(&("p".to_string(), true))
    );
    assert_eq!(
        found[1].local_nets.get(&"g".to_string()),
        Some(&("mid".to_string(), false))
    );
    assert_eq!(
        found[2].local_nets.get(&"d".to_string()),
        Some(&("out".to_string(), false))
    );
    assert_eq!(
        found[2].local_nets.get(&"g".to_string()),
        Some(&("X3/mid".to_string(), false))
    );
    // And when X3's port `p` connects straight to X1's port `p`, M3 sees ("p", true).
    let mut mid_port = module("mid", &[], &[("X3", "leaf")]);
    if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut mid_port.body {
        netlist.instances[0].connections[0].net = "p".to_string();
    }
    let wired = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "mid")]),
            mid_port,
            module("leaf", &["M3"], &[]),
        ],
        ..Default::default()
    };
    let wired_found = placed(&wired).unwrap();
    assert_eq!(
        wired_found[0]
            .nets
            .get(&"d".to_string())
            .map(String::as_str),
        Some("out")
    );
    assert_eq!(
        wired_found[0].local_nets.get(&"d".to_string()),
        Some(&("p".to_string(), true))
    );
    let cycle = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "a")]),
            module("a", &["M1"], &[("X2", "top")]),
        ],
        ..Default::default()
    };
    assert_eq!(placed(&cycle), Err(Raised::recursion()));
    let missing = Package {
        top: "top".to_string(),
        modules: vec![module("top", &[], &[("X1", "gone")])],
        ..Default::default()
    };
    assert_eq!(placed(&missing), Err(Raised::key("gone")));
}

#[test]
fn a_block_without_its_top_module_is_a_bare_stop_iteration() {
    // `Block.module`'s `next` of no module, before the walk; a placed
    // block without its module the walk's KeyError, as `modules[...]` was.
    let absent = Package {
        top: "absent".to_string(),
        modules: vec![module("top", &["M1"], &[])],
        ..Default::default()
    };
    let refused = flat_devices(&absent).unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (Class::StopIteration, "")
    );
    assert_eq!(placed(&absent), Err(Raised::key("absent")));
    let missing = Package {
        top: "top".to_string(),
        modules: vec![module("top", &[], &[("X1", "gone")])],
        ..Default::default()
    };
    assert_eq!(flat_devices(&missing), Err(Raised::key("gone")));
    let whole = Package {
        top: "top".to_string(),
        modules: vec![module("top", &["M1"], &[])],
        ..Default::default()
    };
    assert_eq!(flat_devices(&whole), placed(&whole));
}

#[test]
fn the_walk_takes_the_last_module_of_a_name_and_refuses_a_device_of_no_kind() {
    // Of several modules of a name, the top's or a placed one's, the last,
    // as the Python's map of the modules by name kept it.
    let named = |module: &str| -> Vec<String> {
        let found = flat_devices(&Package {
            top: "top".to_string(),
            modules: vec![
                self::module("top", &["R1"], &[]),
                self::module("top", &["R2"], &[("X1", module)]),
                self::module("leaf", &["RA"], &[]),
                self::module("leaf", &["RB"], &[]),
            ],
            ..Default::default()
        })
        .expect("the devices");
        found.into_iter().map(|placed| placed.flat).collect()
    };
    assert_eq!(named("leaf"), ["R2", "XX1.RB"]);
    // A device of no kind, at any level, `devices.kind`'s ValueError.
    let mut leaf = module("leaf", &["R1"], &[]);
    if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut leaf.body {
        netlist.devices.push(Device {
            name: "R9".to_string(),
            ..Default::default()
        });
    }
    let bare = Package {
        top: "top".to_string(),
        modules: vec![leaf, module("top", &[], &[("X1", "leaf")])],
        ..Default::default()
    };
    assert_eq!(
        flat_devices(&bare),
        Err(Raised::new(Class::ValueError, "device 'R9' has no kind"))
    );
}

/// The devices that a pool's readings name by their units, as those of an
/// extraction, are one unit of themselves, read by each; one that they name as
/// it is stays whole, and the ports' voltages are no device's.
#[test]
fn a_device_is_read_by_its_units() {
    let dut = Package {
        top: "top".to_string(),
        modules: vec![module("top", &["M1", "M2"], &[])],
        ..Default::default()
    };
    let mut devices = flat_devices(&dut).expect("the devices");
    for device in &mut devices {
        let Some(device::Kind::Mosfet(mosfet)) = &mut device.device.kind else {
            panic!("a MOSFET");
        };
        (mosfet.fingers, mosfet.multiplier) = (4, 2);
    }
    let names = ["M1#X0", "M1#X7", PORTS, "M2"].map(str::to_string);
    let found = with_units(devices, names.iter());
    let read: Vec<(&str, &[String], i32, i32)> = found
        .iter()
        .map(|placed| {
            let Some(device::Kind::Mosfet(mosfet)) = &placed.device.kind else {
                panic!("a MOSFET");
            };
            (
                placed.flat.as_str(),
                &placed.units[..],
                mosfet.fingers,
                mosfet.multiplier,
            )
        })
        .collect();
    assert_eq!(
        read,
        [("M1", &names[..2], 1, 1), ("M2", &names[3..], 4, 2),]
    );
    assert_eq!((device_of("M1#X7"), device_of("XX1.M2")), ("M1", "XX1.M2"));
}
