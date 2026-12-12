// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The well bias's bodies and second rings on circuits and cells made up
//! for them, their words, the errors in the Python's order, and deep
//! hierarchies on a small stack. well_bias_fixtures_test.rs holds the rest,
//! on circuits that the schematic API builds and cells that the layout
//! draws.

use circuit_rust_proto::ledare::{
    Connection, Device, Mosfet, Netlist, PdkDiode, PdkResistor, port,
};

use super::*;

fn mosfet(name: &str, b: &str, polarity: Polarity) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            b: b.to_owned(),
            polarity: polarity.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, body: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            body: body.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn diode(name: &str, cell: &str, a: &str, c: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            cell: cell.to_owned(),
            a: a.to_owned(),
            c: c.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn port(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_owned(),
        role: role.into(),
        ..Default::default()
    }
}

fn placed(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_owned(),
        module: module.to_owned(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: (*port).to_owned(),
                net: (*net).to_owned(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn netlist(name: &str, ports: Vec<Port>, devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_owned(),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(top: &str, modules: Vec<Module>) -> Package {
    Package {
        top: top.to_owned(),
        modules,
        ..Default::default()
    }
}

fn rules() -> WellBias {
    WellBias {
        answer: Some(Answer::Limits(Box::new(WellBiasRules {
            n_well: "LU.9".to_owned(),
            substrate: "LU.10".to_owned(),
            ..Default::default()
        }))),
        source: "manual".to_owned(),
        guideline: true,
        ..Default::default()
    }
}

fn diodes() -> Junctions {
    Junctions::from([
        ("np".to_owned(), Junction::N_IN_SUBSTRATE as i32),
        ("pn".to_owned(), Junction::P_IN_NWELL as i32),
    ])
}

fn ports() -> Vec<Port> {
    vec![
        port("vdd", port::Role::SUPPLY),
        port("vss", port::Role::GROUND),
        port("a", port::Role::SIGNAL),
    ]
}

/// A block whose own bodies are each on its rail or off it, and which
/// places a cell whose body is on its port, joined to the block's vdd or
/// its own net.
fn block() -> Package {
    let cell = netlist(
        "cell",
        vec![],
        vec![mosfet("M1", "w", Polarity::PMOS), resistor("R1", "local")],
        vec![],
    );
    let top = netlist(
        "top",
        ports(),
        vec![
            mosfet("M2", "vss", Polarity::NMOS),
            mosfet("M1", "vss", Polarity::PMOS),
            resistor("R1", "a"),
            diode("D1", "pn", "a", "vdd"),
            diode("D2", "np", "x", "vdd"),
        ],
        vec![
            placed("X1", "cell", &[("w", "vdd")]),
            placed("X2", "cell", &[]),
        ],
    );
    package("top", vec![cell, top])
}

#[test]
fn each_body_off_its_rail() {
    let found = findings(&block(), &rules(), &diodes()).unwrap();
    let words: Vec<(&str, &str)> = found
        .iter()
        .map(|f| (f.item.as_str(), f.context.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (
                "D2",
                "its body, the substrate, on x, no port; LU.10 asks for a GROUND port's net"
            ),
            (
                "M1",
                "its body, an n-well, on vss, a GROUND port; LU.9 asks for a SUPPLY port's net"
            ),
            (
                "R1",
                "its body, the substrate, on a, a SIGNAL port; LU.10 asks for a GROUND port's net"
            ),
            (
                "X1/R1",
                "its body, the substrate, on local of X1, no port of the block; LU.10 asks for a \
                 GROUND port's net"
            ),
            (
                "X2/M1",
                "its body, an n-well, on w of X2, no port of the block; LU.9 asks for a SUPPLY \
                 port's net"
            ),
            (
                "X2/R1",
                "its body, the substrate, on local of X2, no port of the block; LU.10 asks for a \
                 GROUND port's net"
            ),
        ]
    );
    assert!(found.iter().all(|f| f.guideline && f.source == "manual"));
    // Each of its device and its body's net, as the block names them: a
    // placed block's by its path, a net of its own that no port carries
    // out too.
    let named: Vec<(Vec<&str>, Vec<&str>)> = found
        .iter()
        .map(|f| {
            (
                f.devices.iter().map(String::as_str).collect(),
                f.nets.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            (vec!["D2"], vec!["x"]),
            (vec!["M1"], vec!["vss"]),
            (vec!["R1"], vec!["a"]),
            (vec!["X1/R1"], vec!["X1/local"]),
            (vec!["X2/M1"], vec!["X2/w"]),
            (vec!["X2/R1"], vec!["X2/local"]),
        ]
    );
    assert!(found.iter().all(|f| f.x_um.is_none() && f.y_um.is_none()));
    assert_eq!(held(&block(), &diodes()), Ok(9));
    assert_eq!(
        findings(&block(), &WellBias::default(), &diodes()),
        Ok(vec![])
    );
}

#[test]
fn errors_as_the_python_raised_them() {
    let one = |devices: Vec<Device>| package("top", vec![netlist("top", ports(), devices, vec![])]);
    assert_eq!(
        findings(
            &one(vec![mosfet("M1", "vss", Polarity::POLARITY_UNSPECIFIED)]),
            &rules(),
            &diodes()
        ),
        Err(Error::Bias("M1 has no polarity".to_owned()))
    );
    assert_eq!(
        findings(
            &one(vec![diode("D1", "zener", "a", "b")]),
            &rules(),
            &diodes()
        ),
        Err(Error::Bias(
            "D1's cell, zener, is of no diode class of the PDK".to_owned()
        ))
    );
    let mut odd = one(vec![]);
    odd.modules[0].ports[0].role = buffa::EnumValue::Unknown(9);
    assert_eq!(
        findings(&odd, &rules(), &diodes()),
        Err(Error::Role(
            "Enum Role has no name defined for value 9".to_owned()
        ))
    );
    assert_eq!(
        findings(&package("gone", vec![]), &rules(), &diodes()),
        Err(Error::Missing("gone".to_owned()))
    );
    let spice = Module {
        name: "ext".to_owned(),
        body: Some(module::Body::Cards(Box::default())),
        ..Default::default()
    };
    let top = netlist("top", ports(), vec![], vec![placed("X1", "ext", &[])]);
    assert_eq!(
        held(&package("top", vec![top, spice]), &diodes()),
        Err(Error::Bias(
            "X1, a module of SPICE text (ext), whose bodies the check can't see".to_owned()
        ))
    );
}

fn ring(name: &str, net: &str, well: bool, around: &str) -> GuardRing {
    GuardRing {
        name: name.to_owned(),
        net: net.to_owned(),
        well,
        around: around.to_owned(),
    }
}

/// The top cell's own second ring, a subcell's, and a placed cell's on its
/// port, which the block joins to its vss, and on a net of its own.
#[test]
fn the_second_rings_and_their_findings() {
    let cell = netlist("cell", vec![], vec![], vec![]);
    let top = netlist(
        "top",
        ports(),
        vec![],
        vec![
            placed("X1", "cell", &[("p", "vss")]),
            placed("X2", "cell", &[]),
        ],
    );
    let circuit = package("top", vec![cell, top]);
    let cells = [
        Cell {
            name: "top".to_owned(),
            guard_rings: vec![
                ring("first", "vss", false, ""),
                ring("second", "vdd", true, "first"),
            ],
            subcells: vec![("S1".to_owned(), vec![ring("second", "a", true, "inner")])],
            instances: vec![("X1".to_owned(), 1), ("X2".to_owned(), 1)],
        },
        Cell {
            name: "cell".to_owned(),
            guard_rings: vec![ring("second", "p", false, "first")],
            ..Default::default()
        },
    ];
    let modules = Modules::of(&circuit);
    let rings = second_rings(&cells, |name| modules.get(name)).unwrap();
    let items: Vec<&str> = rings.iter().map(|r| r.item.as_str()).collect();
    assert_eq!(items, ["second", "S1/second", "X1/second", "X2/second"]);
    let found = ring_findings(&cells, &circuit, &rules()).unwrap();
    let words: Vec<(&str, &str)> = found
        .iter()
        .map(|f| (f.item.as_str(), f.context.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (
                "S1/second",
                "its taps, an n-well's, a second ring around ring 'S1/inner', on a, a SIGNAL \
                 port; LU.9 asks for a SUPPLY port's net, as the I/O latch-up rules ask a second \
                 ring's"
            ),
            (
                "X2/second",
                "its taps, the substrate's, a second ring around ring 'first', on p of X2, no \
                 port of the block; LU.10 asks for a GROUND port's net, as the I/O latch-up rules \
                 ask a second ring's"
            ),
        ]
    );
    assert!(found.iter().all(|f| !f.guideline));
    // Each of its net, as the block names it, and of no device: a
    // subcell's on its cell's nets, a placed cell's own by its path.
    let nets: Vec<&[String]> = found.iter().map(|f| f.nets.as_slice()).collect();
    assert_eq!(nets, [["a".to_owned()], ["X2/p".to_owned()]]);
    assert!(found.iter().all(|f| f.devices.is_empty()));
    assert_eq!(
        ring_findings(&cells, &circuit, &WellBias::default()),
        Ok(vec![])
    );
}

/// A module and a cell placed within themselves: cycles, which the
/// Python's recursion met until it raised a `RecursionError`, its findings'
/// and its bodies' count's alike; and a caller's lookup by its own keys,
/// which the rings' nets are joined by.
#[test]
fn cycles_and_the_callers_lookup() {
    let selfish = netlist("top", ports(), vec![], vec![placed("X1", "top", &[])]);
    assert_eq!(
        findings(&package("top", vec![selfish.clone()]), &rules(), &diodes()),
        Err(Error::Recursion)
    );
    assert_eq!(
        held(&package("top", vec![selfish.clone()]), &diodes()),
        Err(Error::Recursion)
    );
    let cells = [Cell {
        name: "top".to_owned(),
        instances: vec![("X1".to_owned(), 0)],
        ..Default::default()
    }];
    let circuit = package("top", vec![selfish]);
    assert_eq!(
        ring_findings(&cells, &circuit, &rules()),
        Err(Error::Recursion)
    );
    // A lookup keyed "Top", whose module's own name differs: the child's
    // ring on its port p is joined to the module's vss.
    let renamed = netlist(
        "elsewhere",
        ports(),
        vec![],
        vec![placed("X1", "cell", &[("p", "vss")])],
    );
    let cells = [
        Cell {
            name: "Top".to_owned(),
            instances: vec![("X1".to_owned(), 1)],
            ..Default::default()
        },
        Cell {
            name: "cell".to_owned(),
            guard_rings: vec![ring("second", "p", false, "first")],
            ..Default::default()
        },
    ];
    let rings = second_rings(&cells, |name| (name == "Top").then_some(&renamed)).unwrap();
    assert_eq!((rings[0].net.as_str(), rings[0].path.len()), ("vss", 0));
}

/// A chain of 100,000 modules, and of their cells, each placing the next
/// on its own net, on a thread with a 128 KiB stack.
#[test]
fn deep_hierarchies_on_a_small_stack() {
    let depth = 100_000;
    let modules: Vec<Module> = (0..depth)
        .map(|i| {
            let instances = if i + 1 < depth {
                vec![placed("X", &format!("m{}", i + 1), &[("b", "b")])]
            } else {
                vec![]
            };
            let devices = if i + 1 == depth {
                vec![mosfet("M1", "b", Polarity::NMOS)]
            } else {
                vec![]
            };
            netlist(
                &format!("m{i}"),
                if i == 0 { ports() } else { vec![] },
                devices,
                instances,
            )
        })
        .collect();
    let cells: Vec<Cell> = (0..depth)
        .map(|i| Cell {
            name: format!("m{i}"),
            guard_rings: if i + 1 == depth {
                vec![ring("second", "b", false, "first")]
            } else {
                vec![]
            },
            instances: if i + 1 < depth {
                vec![("X".to_owned(), i + 1)]
            } else {
                vec![]
            },
            ..Default::default()
        })
        .collect();
    let circuit = package("m0", modules);
    let found = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let bodies = findings(&circuit, &rules(), &diodes()).map(|f| f.len());
            let rings = ring_findings(&cells, &circuit, &rules()).map(|f| f.len());
            (bodies, rings)
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found, (Ok(1), Ok(1)));
}

/// Circuit body and second-ring provenance parts record direct instance,
/// holder-frame local item/net, and whether the offending net came through
/// the direct child's port (`port_fed`) vs internal to the child.
#[test]
fn provenance_parts_distinguish_child_own_net_from_port_fed() {
    let leaf = netlist(
        "leaf",
        vec![],
        vec![
            mosfet("M_own", "internal", Polarity::PMOS),
            mosfet("M_port", "vdd_p", Polarity::PMOS),
        ],
        vec![],
    );
    let mid = netlist(
        "mid",
        vec![],
        vec![],
        vec![placed("X2", "leaf", &[("vdd_p", "vdd_m")])],
    );
    let top = netlist(
        "top",
        ports(),
        vec![mosfet("M_top", "a", Polarity::NMOS)],
        vec![placed("X1", "mid", &[("vdd_m", "a")])],
    );
    let pkg = package("top", vec![top, mid, leaf]);
    let found = findings(&pkg, &rules(), &diodes()).unwrap();
    let by_item: std::collections::BTreeMap<&str, &FindingPart> = found
        .iter()
        .map(|f| {
            assert_eq!(f.parts.len(), 1, "one part per well_bias finding");
            (f.item.as_str(), &f.parts[0])
        })
        .collect();

    // Top-level own device on top's SIGNAL port `a`: no holder instance, not port_fed.
    let p_top = by_item["M_top"];
    assert_eq!(
        (p_top.instance.as_str(), p_top.local_item.as_str()),
        ("", "M_top")
    );
    let Some(finding_part::Detail::WellBias(wb_top)) = &p_top.detail else {
        panic!("expected WellBias detail");
    };
    assert!(!wb_top.n_well);
    assert!(!wb_top.second_ring);
    assert!(!wb_top.port_fed);
    assert_eq!(
        (
            wb_top.rule.as_str(),
            wb_top.wanted_role.as_str(),
            wb_top.actual_role.as_str()
        ),
        ("LU.10", "GROUND", "SIGNAL")
    );
    assert_eq!(wb_top.local_net, "a");

    // Nested child device on child's own internal net: holder "X1", local_item "X2/M_own", port_fed = false.
    let p_own = by_item["X1/X2/M_own"];
    assert_eq!(
        (p_own.instance.as_str(), p_own.local_item.as_str()),
        ("X1", "X2/M_own")
    );
    let Some(finding_part::Detail::WellBias(wb_own)) = &p_own.detail else {
        panic!("expected WellBias detail");
    };
    assert!(wb_own.n_well);
    assert!(!wb_own.second_ring);
    assert!(!wb_own.port_fed);
    assert_eq!(
        (
            wb_own.rule.as_str(),
            wb_own.wanted_role.as_str(),
            wb_own.actual_role.as_str()
        ),
        ("LU.9", "SUPPLY", "")
    );
    assert_eq!(wb_own.local_net, "X2/internal");

    // Nested child device fed through X1's port `vdd_m` from top's SIGNAL port `a`: port_fed = true!
    let p_port = by_item["X1/X2/M_port"];
    assert_eq!(
        (p_port.instance.as_str(), p_port.local_item.as_str()),
        ("X1", "X2/M_port")
    );
    let Some(finding_part::Detail::WellBias(wb_port)) = &p_port.detail else {
        panic!("expected WellBias detail");
    };
    assert!(wb_port.n_well);
    assert!(!wb_port.second_ring);
    assert!(wb_port.port_fed);
    assert_eq!(
        (
            wb_port.rule.as_str(),
            wb_port.wanted_role.as_str(),
            wb_port.actual_role.as_str()
        ),
        ("LU.9", "SUPPLY", "SIGNAL")
    );
    assert_eq!(wb_port.local_net, "vdd_m");

    // Second rings: own internal net inside X1 vs port-fed from parent's SIGNAL port `a`.
    let cells = [
        Cell {
            name: "top".to_owned(),
            instances: vec![("X1".to_owned(), 1)],
            ..Default::default()
        },
        Cell {
            name: "mid".to_owned(),
            instances: vec![("X2".to_owned(), 2)],
            ..Default::default()
        },
        Cell {
            name: "leaf".to_owned(),
            guard_rings: vec![
                ring("r_own", "internal", true, "inner_own"),
                ring("r_port", "vdd_p", true, "inner_port"),
            ],
            ..Default::default()
        },
    ];
    let ring_found = ring_findings(&cells, &pkg, &rules()).unwrap();
    let rings_by_item: std::collections::BTreeMap<&str, &FindingPart> = ring_found
        .iter()
        .map(|f| {
            assert_eq!(f.parts.len(), 1);
            (f.item.as_str(), &f.parts[0])
        })
        .collect();
    let pr_own = rings_by_item["X1/X2/r_own"];
    assert_eq!(
        (pr_own.instance.as_str(), pr_own.local_item.as_str()),
        ("X1", "X2/r_own")
    );
    let Some(finding_part::Detail::WellBias(wbr_own)) = &pr_own.detail else {
        panic!("expected WellBias detail");
    };
    assert!(wbr_own.second_ring);
    assert!(!wbr_own.port_fed);
    assert_eq!(
        (wbr_own.local_net.as_str(), wbr_own.around.as_str()),
        ("X2/internal", "inner_own")
    );

    let pr_port = rings_by_item["X1/X2/r_port"];
    assert_eq!(
        (pr_port.instance.as_str(), pr_port.local_item.as_str()),
        ("X1", "X2/r_port")
    );
    let Some(finding_part::Detail::WellBias(wbr_port)) = &pr_port.detail else {
        panic!("expected WellBias detail");
    };
    assert!(wbr_port.second_ring);
    assert!(wbr_port.port_fed);
    assert_eq!(
        (
            wbr_port.local_net.as_str(),
            wbr_port.around.as_str(),
            wbr_port.actual_role.as_str()
        ),
        ("vdd_m", "inner_port", "SIGNAL")
    );
}
