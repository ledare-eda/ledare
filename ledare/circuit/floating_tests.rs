// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Connection, Device, ExternalSpice, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor,
    PdkResistor, Polarity, Port, module,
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

fn resistor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u".to_string(),
            device_class: "poly".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn cap(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn inst(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A manufacturable netlist module of `ports`, whose nets are its ports'
/// and `nets`.
fn module(
    name: &str,
    ports: &[&str],
    nets: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
) -> Module {
    Module {
        name: name.to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: port.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(
            Netlist {
                nets: ports
                    .iter()
                    .chain(nets)
                    .map(|net| net.to_string())
                    .collect(),
                devices,
                instances,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    }
}

fn package(modules: Vec<Module>) -> Package {
    Package {
        modules,
        ..Default::default()
    }
}

fn floating(package: &Package) -> Result<Vec<String>, Failure> {
    gates(&Modules::of(package))
}

#[test]
fn a_gate_that_no_port_reaches_floats() {
    // M2's gate is on `x`, which only the capacitor C1 sets.
    let cell = package(vec![module(
        "cell",
        &["in", "out", "vss"],
        &["x"],
        vec![
            nmos("M1", ["out", "in", "vss", "vss"]),
            cap("C1", "in", "x"),
            nmos("M2", ["out", "x", "vss", "vss"]),
        ],
        vec![],
    )]);
    assert_eq!(
        floating(&cell),
        Ok(vec![
            "cell: no port reaches net x through MOSFET channels or resistors, so the gate of \
             M2 on it floats"
                .to_string()
        ])
    );
}

#[test]
fn a_part_of_several_nets_and_gates_names_them_all() {
    // `x` and `y` are joined by R1, and `y` and `z` by M3's channel, which
    // no port reaches; the gates of M1, M2 and M4 are on them, and M3's on
    // `vss`.
    let cell = package(vec![module(
        "cell",
        &["out", "vss"],
        &["x", "y", "z"],
        vec![
            nmos("M1", ["out", "y", "vss", "vss"]),
            nmos("M2", ["out", "x", "vss", "vss"]),
            resistor("R1", "x", "y"),
            nmos("M3", ["y", "vss", "z", "vss"]),
            nmos("M4", ["out", "x", "vss", "vss"]),
        ],
        vec![],
    )]);
    assert_eq!(
        floating(&cell),
        Ok(vec![
            "cell: no port reaches nets x and y through MOSFET channels or resistors, so the \
             gates of M1, M2 and M4 on them float"
                .to_string()
        ])
    );
}

#[test]
fn a_module_of_no_ports_says_so() {
    let cell = package(vec![module(
        "cell",
        &[],
        &["a", "b", "c", "vss"],
        vec![
            nmos("M1", ["vss", "a", "vss", "vss"]),
            nmos("M2", ["vss", "b", "vss", "vss"]),
            nmos("M3", ["vss", "b", "vss", "vss"]),
            nmos("M4", ["vss", "c", "vss", "vss"]),
            resistor("R1", "a", "c"),
        ],
        vec![],
    )]);
    // Each part, sorted: the gates on `a` and `c`, and those on `b`; and
    // `vss`, on which no gate is.
    assert_eq!(
        floating(&cell),
        Ok(vec![
            "cell: the module has no ports, so no port reaches nets a and c through MOSFET \
             channels or resistors, and the gates of M1 and M4 on them float"
                .to_string(),
            "cell: the module has no ports, so no port reaches net b through MOSFET channels \
             or resistors, and the gates of M2 and M3 on it float"
                .to_string(),
        ])
    );
}

#[test]
fn a_childs_gate_that_its_parent_feeds_through_a_capacitor_floats_in_the_parent() {
    // The child's input is a gate, which its own port reaches; the parent
    // feeds it through C1 alone, so it floats there, by its path, and the
    // child, checked alone, has none.
    let child = module(
        "child",
        &["in", "out", "vss"],
        &[],
        vec![nmos("M1", ["out", "in", "vss", "vss"])],
        vec![],
    );
    let parent = module(
        "parent",
        &["a", "out", "vss"],
        &["x"],
        vec![cap("C1", "a", "x")],
        vec![inst(
            "X1",
            "child",
            &[("in", "x"), ("out", "out"), ("vss", "vss")],
        )],
    );
    assert_eq!(
        floating(&package(vec![child, parent])),
        Ok(vec![
            "parent: no port reaches net x through MOSFET channels or resistors, so the gate \
             of X1/M1 on it floats"
                .to_string()
        ])
    );
}

#[test]
fn a_childs_channels_join_its_ports_in_its_parent() {
    // The child's channel joins its ports `a` and `b`, so the parent's `x`,
    // on `b`, reaches its port `in` through the child, and the gate on `x`
    // doesn't float.
    let child = module(
        "child",
        &["a", "b", "vss"],
        &[],
        vec![nmos("M1", ["a", "vss", "b", "vss"])],
        vec![],
    );
    let parent = module(
        "parent",
        &["in", "out", "vss"],
        &["x"],
        vec![nmos("M2", ["out", "x", "vss", "vss"])],
        vec![inst(
            "X1",
            "child",
            &[("a", "in"), ("b", "x"), ("vss", "vss")],
        )],
    );
    assert_eq!(floating(&package(vec![child, parent])), Ok(vec![]));
}

#[test]
fn a_module_of_spice_text_joins_all_of_its_ports() {
    let spice = Module {
        name: "spice".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ["a", "b"]
            .map(|name| Port {
                name: name.to_string(),
                ..Default::default()
            })
            .to_vec(),
        body: Some(
            ExternalSpice {
                subckt: "spice".to_string(),
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    };
    let parent = module(
        "parent",
        &["in", "out", "vss"],
        &["x"],
        vec![nmos("M1", ["out", "x", "vss", "vss"])],
        vec![inst("X1", "spice", &[("a", "in"), ("b", "x")])],
    );
    assert_eq!(floating(&package(vec![spice, parent])), Ok(vec![]));
}

#[test]
fn a_testbench_isnt_checked() {
    let mut bench = module(
        "bench",
        &[],
        &["x", "vss"],
        vec![nmos("M1", ["vss", "x", "vss", "vss"])],
        vec![],
    );
    bench.kind = module::Kind::TESTBENCH.into();
    assert_eq!(floating(&package(vec![bench])), Ok(vec![]));
}

#[test]
fn each_module_has_its_problems_in_the_packages_order() {
    let lone = |name: &str| {
        module(
            name,
            &["vss"],
            &["x"],
            vec![nmos("M1", ["vss", "x", "vss", "vss"])],
            vec![],
        )
    };
    // The last module of a name, where its first comes.
    let mut second = lone("b");
    if let Some(module::Body::Netlist(netlist)) = &mut second.body {
        netlist.devices[0].name = "M9".to_string();
    }
    assert_eq!(
        floating(&package(vec![lone("b"), lone("a"), second])),
        Ok(vec![
            "b: no port reaches net x through MOSFET channels or resistors, so the gate of M9 \
             on it floats"
                .to_string(),
            "a: no port reaches net x through MOSFET channels or resistors, so the gate of M1 \
             on it floats"
                .to_string(),
        ])
    );
}

#[test]
fn a_child_that_the_package_lacks_or_a_port_left_open_is_missing() {
    let parent = |instance: Instance| {
        module(
            "parent",
            &["a", "vss"],
            &[],
            vec![nmos("M1", ["vss", "a", "vss", "vss"])],
            vec![instance],
        )
    };
    let lacking = package(vec![parent(inst("X1", "gone", &[]))]);
    assert!(matches!(floating(&lacking), Err(Failure::Missing(_))));
    let child = module("child", &["p", "q"], &[], vec![], vec![]);
    let open = package(vec![child, parent(inst("X1", "child", &[("p", "a")]))]);
    assert_eq!(
        floating(&open),
        Err(Failure::Missing(Missing(
            "the net of X1's port 'q'".to_string()
        )))
    );
}

#[test]
fn a_module_that_places_itself_is_unsupported() {
    let a = module(
        "a",
        &["p"],
        &[],
        vec![],
        vec![inst("X1", "b", &[("p", "p")])],
    );
    let b = module(
        "b",
        &["p"],
        &[],
        vec![],
        vec![inst("X1", "a", &[("p", "p")])],
    );
    assert_eq!(
        floating(&package(vec![a, b])),
        Err(Failure::Unsupported(Unsupported(
            "module 'a' places itself, through a -> b".to_string()
        )))
    );
    let own = module(
        "own",
        &["p"],
        &[],
        vec![],
        vec![inst("X1", "own", &[("p", "p")])],
    );
    assert!(matches!(
        floating(&package(vec![own])),
        Err(Failure::Unsupported(_))
    ));
}

#[test]
fn a_sets_root_is_its_least_name_whatever_the_unions_order() {
    for order in [["c", "b", "a"], ["a", "b", "c"], ["b", "c", "a"]] {
        let mut sets = Sets::default();
        sets.union(order[0], order[1]);
        sets.union(order[1], order[2]);
        sets.union("e", "d");
        assert_eq!(
            ["a", "b", "c", "d", "e", "f"].map(|name| sets.find(name)),
            ["a", "a", "a", "d", "d", "f"]
        );
    }
}

#[test]
fn a_list_in_words() {
    let words = |items: &[&str]| listed(&items.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(words(&["a"]), "a");
    assert_eq!(words(&["a", "b"]), "a and b");
    assert_eq!(words(&["a", "b", "c"]), "a, b and c");
}
