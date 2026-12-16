// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pairs' comparison (`compare`), held to what mirror.py's comparison
//! gave of the same inputs before this crate replaced it.

use circuit_rust_proto::ledare::{
    Device, Intent, MirrorParasitics, MirroredPair, Mosfet, NetPair, Netlist as Circuit,
    PdkResistor, Port, SymmetryPair, device,
};
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use super::*;
use crate::cards::cards;

/// The pairs' comparison of `cards` of `package`, of its own flat schematic,
/// found first, as a report finds it.
fn compared(
    cards: &[Card<'_>],
    package: &Package,
    cells: &HashMap<String, String>,
) -> Result<Comparison, Raised> {
    compare(cards, package, &Schematic::of(package)?, cells)
}

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: "nfet".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn intent(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

/// A differential pair, M1 and M2 each other's mirror image, its tail on
/// the axis, its parasitics' symmetry asked for, but of `excluded`'s
/// capacitance.
fn pair(excluded: &[(&str, &str)]) -> Package {
    let nets = ["inp", "inn", "outp", "outn", "tail", "vss"];
    Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: nets
                .iter()
                .map(|n| Port {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices: vec![
                    mosfet("M1", "outp", "inp", "tail"),
                    mosfet("M2", "outn", "inn", "tail"),
                ],
                intents: vec![
                    intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "M1".into(),
                        b: "M2".into(),
                        ..Default::default()
                    }))),
                    intent(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                        capacitance: true,
                        resistance: true,
                        exclude_capacitances: excluded
                            .iter()
                            .map(|(a, b)| NetPair {
                                a: a.to_string(),
                                b: b.to_string(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    }))),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn netlist(lines: &[&str]) -> Netlist {
    Netlist {
        body: lines
            .iter()
            .map(|line| Item {
                item: Some(item::Item::Card(Box::new(Message {
                    words: line.split(' ').map(String::from).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The pair's extraction: outn's capacitance to the substrate 0.5 fF more
/// than outp's, its wire 0.5 ohm longer, and M2's source further down the
/// tail.
fn extracted() -> Netlist {
    netlist(&[
        "XM1 outp.n1 inp tail.n1 vss nfet w=1",
        "XM2 outn.n1 inn tail.n2 vss nfet w=1",
        "C1 outp 0 2f",
        "C2 outn 0 2.5f",
        "C3 inp outp 1f",
        "C4 inn outn 1f",
        "R1 outp outp.n1 10",
        "R2 outn outn.n1 10.5",
        "R3 tail tail.n1 5",
        "R4 tail tail.n2 9",
    ])
}

#[test]
fn the_pairs_parasitics_are_compared_as_mirror_py_compares_them() {
    let read = extracted();
    let found = compared(&cards(&read), &pair(&[]), &HashMap::new()).unwrap();
    let between =
        |net: &str, terminal: &str| format!("resistance on {net} between {terminal} and the pin");
    assert_eq!(
        found
            .comparisons
            .iter()
            .map(|c| (&*c.quantity, &*c.mirror, c.unit))
            .collect::<Vec<_>>(),
        vec![
            (
                "capacitance between 0 and outn",
                "capacitance between 0 and outp",
                "fF"
            ),
            (
                "capacitance between inn and outn",
                "capacitance between inp and outp",
                "fF"
            ),
            (&*between("inn", "M2.g"), &*between("inp", "M1.g"), "ohm"),
            (&*between("outn", "M2.d"), &*between("outp", "M1.d"), "ohm"),
        ]
    );
    assert_eq!(found.compared, 4);
    // What each is of, as the sign-off table's places name it: a
    // capacitance's nets in its words' order, the substrate's node "0" by
    // its name; a resistance's net and its terminal's device, the pin none.
    let of = |nets: &[&str], devices: &[&str]| Of {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        devices: devices.iter().map(|d| d.to_string()).collect(),
    };
    assert_eq!(
        found
            .comparisons
            .iter()
            .map(|c| ((*c.of).clone(), (*c.mirror_of).clone()))
            .collect::<Vec<_>>(),
        vec![
            (of(&["0", "outn"], &[]), of(&["0", "outp"], &[])),
            (of(&["inn", "outn"], &[]), of(&["inp", "outp"], &[])),
            (of(&["inn"], &["M2"]), of(&["inp"], &["M1"])),
            (of(&["outn"], &["M2"]), of(&["outp"], &["M1"])),
        ]
    );
    assert_eq!(found.mismatches[0].of, found.comparisons[0].of);
    assert_eq!(
        found.mismatches[0].mirror_of,
        found.comparisons[0].mirror_of
    );
    // 2.5 against 2 fF, beyond 0.01 fF and 1 % of 2.5; 10.5 against 10
    // ohms, within 1 ohm and 2 % of 10.5.
    assert_eq!(found.mismatches.len(), 1);
    assert_eq!(
        &*found.mismatches[0].quantity,
        "capacitance between 0 and outn"
    );
    assert_eq!(
        (found.mismatches[0].value, found.mismatches[0].mirror_value),
        (2.5, 2.0)
    );
    assert!((found.comparisons[3].value - 10.5).abs() < 1e-12);
    assert!((found.comparisons[3].limit - (1.0 + 0.02 * 10.5)).abs() < 1e-12);
    assert!(found.unmirrored.is_empty());
    assert!(symmetric(&pair(&[])).unwrap());
}

#[test]
fn an_excluded_capacitance_isn_t_compared() {
    let read = extracted();
    let found = compared(&cards(&read), &pair(&[("0", "outp")]), &HashMap::new()).unwrap();
    assert_eq!(found.compared, 3);
    assert!(found.mismatches.is_empty());
}

#[test]
fn an_omitted_zero_capacitance_keeps_the_same_comparison_name() {
    // Mirrored couplings inn-outn = 0 fF and inp-outp = 1 fF: whether the
    // lexicographically first pair has a 0 F card or is omitted, the comparison
    // keeps the same name, orientation, values, and order.
    let mut with_zero = extracted();
    with_zero.body[5] = netlist(&["C4 inn outn 0"]).body[0].clone();
    let mut without_zero = extracted();
    without_zero.body.remove(5);
    let kept = compared(&cards(&with_zero), &pair(&[]), &HashMap::new()).unwrap();
    let omitted = compared(&cards(&without_zero), &pair(&[]), &HashMap::new()).unwrap();
    assert_eq!(omitted, kept);
    let mismatch = omitted
        .mismatches
        .iter()
        .find(|m| &*m.quantity == "capacitance between inn and outn")
        .expect("inn-outn mismatch");
    assert_eq!(&*mismatch.mirror, "capacitance between inp and outp");
    assert_eq!((mismatch.value, mismatch.mirror_value), (0.0, 1.0));
}

/// A resistor's body, as a MOSFET's bulk, is left out of the resistances:
/// a pair of sense resistors from the outputs to `cm`, their bodies on
/// `vss`, which a transistor on the axis also has its source on, 100 and
/// 120 ohms of substrate away from the two bodies (fd_ota's M15 beside its
/// sense resistors on gf180mcuD). The capacitances still compare each net's
/// total to the substrate's with its image's: outn's 3 fF against outp's 2,
/// where the resistors' `a` ends stand.
#[test]
fn a_resistor_s_body_is_left_out_of_the_resistances_and_its_nets_capacitances_compared() {
    let resistor = |name: &str, a: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: "cm".into(),
            body: "vss".into(),
            cell: "rcell".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nets = ["outp", "outn", "cm", "ct", "vb", "vss"];
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: nets
                .iter()
                .map(|n| Port {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices: vec![
                    resistor("R1", "outp"),
                    resistor("R2", "outn"),
                    mosfet("M3", "ct", "vb", "vss"),
                ],
                intents: vec![
                    intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "R1".into(),
                        b: "R2".into(),
                        ..Default::default()
                    }))),
                    intent(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                        capacitance: true,
                        resistance: true,
                        ..Default::default()
                    }))),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = netlist(&[
        "XR1 outp.n1 cm.n1 vss.n1 rcell",
        "XR2 outn.n1 cm.n2 vss.n2 rcell",
        "XM3 ct vb vss.n3 vss nfet w=1",
        "C1 outp vss 2f",
        "C2 outn vss 3f",
        "R1 outp outp.n1 10",
        "R2 outn outn.n1 10",
        "R3 cm cm.n1 5",
        "R4 cm cm.n2 5",
        "R5 vss.n3 vss.n1 100",
        "R6 vss.n3 vss.n2 120",
    ]);
    let found = compared(&cards(&read), &package, &HashMap::new()).unwrap();
    let quantities: Vec<&str> = found.comparisons.iter().map(|c| &*c.quantity).collect();
    assert!(
        quantities.iter().all(|q| !q.contains(".body")),
        "{quantities:?}"
    );
    assert!(
        quantities
            .iter()
            .all(|q| !q.starts_with("resistance on vss")),
        "{quantities:?}"
    );
    let mismatched: Vec<(&str, &str)> = found
        .mismatches
        .iter()
        .map(|m| (&*m.quantity, &*m.mirror))
        .collect();
    assert_eq!(
        mismatched,
        [(
            "capacitance between outn and vss",
            "capacitance between outp and vss"
        )]
    );
}

#[test]
fn paths_that_number_differently_are_a_mismatch() {
    // A second copy of M2, its drain further along outn's network.
    let mut read = extracted();
    for line in [
        "XM2b outn.n2 inn tail.n3 vss nfet w=1",
        "R5 outn.n1 outn.n2 3",
        "R6 tail tail.n3 7",
    ] {
        read.body.push(netlist(&[line]).body[0].clone());
    }
    let found = compared(&cards(&read), &pair(&[]), &HashMap::new()).unwrap();
    let paths = found
        .mismatches
        .iter()
        .find(|m| {
            m.quantity
                .starts_with("resistance on outn between M2.d and the pin")
        })
        .unwrap();
    assert_eq!(
        (&*paths.quantity, &*paths.mirror, paths.unit),
        (
            "resistance on outn between M2.d and the pin (2 paths)",
            "resistance on outp between M1.d and the pin (1 paths)",
            "ohm"
        )
    );
    // Of the net and the device that its terminal names, each side's.
    assert_eq!(
        ((*paths.of).clone(), (*paths.mirror_of).clone()),
        (
            Of {
                nets: vec!["outn".into()],
                devices: vec!["M2".into()]
            },
            Of {
                nets: vec!["outp".into()],
                devices: vec!["M1".into()]
            }
        )
    );
    // The largest of each side's.
    assert!((paths.value - 13.5).abs() < 1e-9);
    assert!((paths.mirror_value - 10.0).abs() < 1e-9);
    // All six, in the comparison's order: the capacitances', then the
    // resistances' by their sorted keys.
    let between = |net: &str, a: &str, b: &str, paths: usize| {
        format!("resistance on {net} between {a} and {b} ({paths} paths)")
    };
    assert_eq!(
        found
            .mismatches
            .iter()
            .map(|m| (m.quantity.to_string(), m.mirror.to_string(), m.unit))
            .collect::<Vec<_>>(),
        vec![
            (
                "capacitance between 0 and outn".to_string(),
                "capacitance between 0 and outp".to_string(),
                "fF"
            ),
            (
                between("inn", "M2.g", "M2.g", 1),
                between("inp", "M1.g", "M1.g", 0),
                "ohm"
            ),
            (
                between("inn", "M2.g", "the pin", 2),
                between("inp", "M1.g", "the pin", 1),
                "ohm"
            ),
            (
                between("outn", "M2.d", "M2.d", 1),
                between("outp", "M1.d or M1.s", "M1.d or M1.s", 0),
                "ohm"
            ),
            (
                between("outn", "M2.d", "the pin", 2),
                between("outp", "M1.d", "the pin", 1),
                "ohm"
            ),
            (
                between("tail", "M2.s", "M2.s", 1),
                between("tail", "M1.d or M1.s", "M1.d or M1.s", 0),
                "ohm"
            ),
        ]
    );
}

#[test]
fn a_comparison_at_its_limit_is_decided_by_the_solver_s_rounding() {
    // The review's fixture: mirrored paths of 3.9000000000000004 and 5 ohms,
    // whose limit is 1.1. The Python's SuperLU gave 3.9000000000000004 and
    // 5.0, 1.0999999999999996 apart, no mismatch, and so does the crate's
    // LU, as SuperLU pivots; its Cholesky factor gave 3.9 and
    // 5.000000000000001, 1.100000000000001 apart, a mismatch. Under
    // Decided 8 no solver is held to SciPy's last bits, so a comparison
    // within the tolerance of its limit may go either way; what guards a
    // verdict is each MR that edits the crate, which holds every block's
    // symmetry reports to main's bytes, not this fixture, which documents
    // the boundary.
    let mut read = extracted();
    read.body[3] = netlist(&["C2 outn 0 2f"]).body[0].clone();
    read.body[6] = netlist(&["R1 outp outp.n1 3.9000000000000004"]).body[0].clone();
    read.body[7] = netlist(&["R2 outn outn.n1 5.0"]).body[0].clone();
    let found = compared(&cards(&read), &pair(&[]), &HashMap::new()).unwrap();
    let path = found
        .comparisons
        .iter()
        .find(|c| c.quantity.starts_with("resistance on outn"))
        .unwrap();
    assert!((path.limit - 1.1).abs() < 1e-12);
    assert!(((path.value - path.mirror_value).abs() - 1.1).abs() < 1e-12);
    assert!(found.mismatches.is_empty());
}

#[test]
fn a_circuit_that_mirror_py_refuses_is_refused_alike() {
    let mut topless = pair(&[]);
    topless.top = "other".into();
    assert_eq!(
        compared(&cards(&extracted()), &topless, &HashMap::new()).unwrap_err(),
        Raised::new("KeyError", "'other'")
    );
    let mut itself = pair(&[]);
    if let Some(Body::Netlist(netlist)) = &mut itself.modules[0].body {
        netlist.intents[0] = intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
            a: "M1".into(),
            b: "M1".into(),
            ..Default::default()
        })));
    }
    assert_eq!(
        compared(&cards(&extracted()), &itself, &HashMap::new()).unwrap_err(),
        Raised::new(
            "ledare.circuit.symmetry.SymmetryError",
            "top: M1 is paired with itself"
        )
    );
}

/// A chain of `levels` modules, `m0` the top, each instantiating the next.
fn chain(levels: usize) -> Package {
    Package {
        top: "m0".into(),
        modules: (0..levels)
            .map(|k| Module {
                name: format!("m{k}"),
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: vec!["n".into()],
                    instances: if k + 1 < levels {
                        vec![circuit_rust_proto::ledare::Instance {
                            name: "0".into(),
                            module: format!("m{}", k + 1),
                            ..Default::default()
                        }]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_mirror_s_walk_is_refused_levels_deep_as_the_names_walk_is() {
    let found = flat_mirror(&chain(LEVELS), true).unwrap();
    let deepest = format!("{}n", "X0.".repeat(LEVELS - 1));
    assert_eq!(found.net(&deepest), deepest);
    assert!(found.nets.contains_key(&deepest));
    assert_eq!(
        flat_mirror(&chain(LEVELS + 1), true).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
}

#[test]
fn a_missing_part_s_key_error_is_python_s() {
    // A mirrored pair that names an absent device: Python's KeyError, the
    // key's repr, not the library's "part 'Missing'".
    let mut missing = pair(&[]);
    if let Some(Body::Netlist(netlist)) = &mut missing.modules[0].body {
        netlist.intents[0] = intent(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: "M1".into(),
            b: "Missing".into(),
            ..Default::default()
        })));
    }
    assert_eq!(
        compared(&cards(&extracted()), &missing, &HashMap::new()).unwrap_err(),
        Raised::new("KeyError", "'Missing'")
    );
}

/// A top module that places `half` twice, X1 and X2 each other's mirror
/// image, each with its own net `mid` and device M1, and its port `p` on
/// the top's `outp` and `outn`.
fn halves() -> Package {
    let instance = |name: &str, net: &str| circuit_rust_proto::ledare::Instance {
        name: name.into(),
        module: "half".into(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "p".into(),
            net: net.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "top".into(),
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: vec!["outp".into(), "outn".into()],
                    instances: vec![instance("X1", "outp"), instance("X2", "outn")],
                    intents: vec![intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "X1".into(),
                        b: "X2".into(),
                        ..Default::default()
                    })))],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "half".into(),
                ports: vec![Port {
                    name: "p".into(),
                    ..Default::default()
                }],
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: vec!["p".into(), "mid".into()],
                    devices: vec![mosfet("M1", "p", "mid", "mid")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn a_placed_block_s_nets_and_devices_are_named_by_its_path() {
    // As the sign-off table's places name them: "X1/mid" for the flat
    // netlist's "XX1.mid"; a port's net by its parent's, which names it
    // once; a node that the circuit hasn't, as the substrate's "0", by its
    // own name.
    let found = flat_mirror(&halves(), true).unwrap();
    let mut nets: Vec<(&str, &str)> = (found.net_names.iter())
        .map(|(flat, named)| (flat.as_str(), named.as_str()))
        .collect();
    nets.sort_unstable();
    assert_eq!(
        nets,
        [
            ("XX1.mid", "X1/mid"),
            ("XX2.mid", "X2/mid"),
            ("outn", "outn"),
            ("outp", "outp")
        ]
    );
    let mut devices: Vec<(&str, &str)> = (found.device_names.iter())
        .map(|(flat, named)| (flat.as_str(), named.as_str()))
        .collect();
    devices.sort_unstable();
    assert_eq!(devices, [("XX1.M1", "X1/M1"), ("XX2.M1", "X2/M1")]);
    assert_eq!(found.net_name("XX2.mid"), "X2/mid");
    assert_eq!(found.net_name("0"), "0");
    // A resistance's terminals' devices, each once, in order: those in
    // parallel each, the pin none.
    assert_eq!(
        found.resistance_of("XX1.mid", ["XX1.M1+XX2.M1", "XX1.M1"]),
        Of {
            nets: vec!["X1/mid".into()],
            devices: vec!["X1/M1".into(), "X2/M1".into()]
        }
    );
    assert_eq!(
        found.resistance_of("outp", ["pin", "XX1.M1"]),
        Of {
            nets: vec!["outp".into()],
            devices: vec!["X1/M1".into()]
        }
    );
}

/// A terminal in a quantity's words: each device that its card may be, by
/// its path in the schematic, with its own pin, " or " between them; of a
/// comparison's key alone, which a mirror image with no paths has, each
/// device with each pin that the key stands for.
#[test]
fn a_terminal_names_each_device_that_its_card_may_be() {
    let found = flat_mirror(&halves(), true).unwrap();
    let members = [("XX1.M1".to_string(), "a"), ("XX2.M1".to_string(), "b")];
    assert_eq!(
        terminal(&found, ("XX1.M1+XX2.M1", "a"), &members),
        "X1/M1.a or X2/M1.b"
    );
    assert_eq!(terminal(&found, ("XX1.M1", "d"), &members[..1]), "X1/M1.a");
    assert_eq!(terminal(&found, ("pin", ""), &[]), "the pin");
    assert_eq!(
        key_terminal(&found, ("XX1.M1", "d/s")),
        "X1/M1.d or X1/M1.s"
    );
    assert_eq!(
        key_terminal(&found, ("XX1.M1+XX2.M1", "a/b")),
        "X1/M1.a or X1/M1.b or X2/M1.a or X2/M1.b"
    );
    assert_eq!(key_terminal(&found, ("M1", "g")), "M1.g");
    assert_eq!(key_terminal(&found, ("pin", "")), "the pin");
}

#[test]
fn parallel_devices_wired_opposite_ways_keep_each_member_s_terminal_labels() {
    let resistor = |name: &str, a: &str, b: &str, body: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: body.into(),
            cell: "rcell".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nets = ["x", "y", "vss"];
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: nets
                .iter()
                .map(|n| Port {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices: vec![
                    // Listed out of alphabetical order to verify member order
                    // follows the sorted "+" name, while representative label
                    // follows the first matched device.
                    resistor("R2", "y", "x", "x"),
                    resistor("R1", "x", "y", "x"),
                    // Diode-connected MOSFETs with swapped drain and source.
                    mosfet("M2", "y", "x", "x"),
                    mosfet("M1", "x", "x", "y"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = netlist(&[
        "XR_xy x.n1 y.n1 x.b1 rcell",
        "XR_yx y.n2 x.n2 x.b2 rcell",
        "XM_xy x.d1 x.g1 y.s1 vss nfet w=1",
        "XM_yx y.d2 x.g2 x.s2 vss nfet w=1",
    ]);
    let read = cards(&read);
    let schematic = Schematic::of(&package).unwrap();
    let found: Vec<(&str, &[Terminal])> = (schematic.extracted(&read, &HashMap::new()).unwrap())
        .iter()
        .map(|card| (card.name.as_str(), card.terminals.as_slice()))
        .collect();
    assert_eq!(found.len(), 4);

    // XR_xy (x, y, x): R1 has a on x and b on y; R2 has b on x and a on y;
    // body stays "body" for both even when tied to x.
    assert_eq!(found[0].0, "R1+R2");
    assert_eq!(
        found[0].1,
        vec![
            Terminal {
                label: "b",
                members: vec![("R1".into(), "a"), ("R2".into(), "b")],
                node: "x.n1".into(),
                net: "x".into(),
            },
            Terminal {
                label: "a",
                members: vec![("R1".into(), "b"), ("R2".into(), "a")],
                node: "y.n1".into(),
                net: "y".into(),
            },
            Terminal {
                label: "body",
                members: vec![("R1".into(), "body"), ("R2".into(), "body")],
                node: "x.b1".into(),
                net: "x".into(),
            },
        ]
    );

    // The words name each member by its own pin: R1's a and R2's b are
    // on x.
    let names = flat_mirror(&package, false).unwrap();
    assert_eq!(
        terminal(&names, (found[0].0, "b"), &found[0].1[0].members),
        "R1.a or R2.b"
    );

    // XR_yx (y, x, x): reversed extraction order still maps each net to the
    // exact same member labels.
    assert_eq!(found[1].0, "R1+R2");
    assert_eq!(
        found[1].1,
        vec![
            Terminal {
                label: "a",
                members: vec![("R1".into(), "b"), ("R2".into(), "a")],
                node: "y.n2".into(),
                net: "y".into(),
            },
            Terminal {
                label: "b",
                members: vec![("R1".into(), "a"), ("R2".into(), "b")],
                node: "x.n2".into(),
                net: "x".into(),
            },
            Terminal {
                label: "body",
                members: vec![("R1".into(), "body"), ("R2".into(), "body")],
                node: "x.b2".into(),
                net: "x".into(),
            },
        ]
    );

    // XM_xy and XM_yx: swapped d/s diode-connected MOSFETs resolve d/s per
    // member, keep gate "g" for both, and drop bulk.
    assert_eq!(found[2].0, "M1+M2");
    assert_eq!(
        found[2].1,
        vec![
            Terminal {
                label: "s",
                members: vec![("M1".into(), "d"), ("M2".into(), "s")],
                node: "x.d1".into(),
                net: "x".into(),
            },
            Terminal {
                label: "g",
                members: vec![("M1".into(), "g"), ("M2".into(), "g")],
                node: "x.g1".into(),
                net: "x".into(),
            },
            Terminal {
                label: "d",
                members: vec![("M1".into(), "s"), ("M2".into(), "d")],
                node: "y.s1".into(),
                net: "y".into(),
            },
        ]
    );
    assert_eq!(found[3].0, "M1+M2");
    assert_eq!(
        found[3].1,
        vec![
            Terminal {
                label: "d",
                members: vec![("M1".into(), "s"), ("M2".into(), "d")],
                node: "y.d2".into(),
                net: "y".into(),
            },
            Terminal {
                label: "g",
                members: vec![("M1".into(), "g"), ("M2".into(), "g")],
                node: "x.g2".into(),
                net: "x".into(),
            },
            Terminal {
                label: "s",
                members: vec![("M1".into(), "d"), ("M2".into(), "s")],
                node: "x.s2".into(),
                net: "x".into(),
            },
        ]
    );
}

#[test]
fn coupling_placement_diagnostic_measures_portless_and_ported_asymmetry_without_gating() {
    // Differential pair whose `tail` is port-less and `vdd` is a port.
    let ports = ["inp", "inn", "outp", "outn", "clk", "vdd", "vss"];
    let nets = ["inp", "inn", "outp", "outn", "clk", "vdd", "vss", "tail"];
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: ports
                .iter()
                .map(|n| Port {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices: vec![
                    mosfet("M1", "outp", "inp", "tail"),
                    mosfet("M2", "outn", "inn", "tail"),
                    mosfet("M3", "outp", "clk", "vdd"),
                    mosfet("M4", "outn", "clk", "vdd"),
                ],
                intents: vec![
                    intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "M1".into(),
                        b: "M2".into(),
                        ..Default::default()
                    }))),
                    intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "M3".into(),
                        b: "M4".into(),
                        ..Default::default()
                    }))),
                    intent(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                        capacitance: true,
                        resistance: true,
                        ..Default::default()
                    }))),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Case 1: lumped asymmetrically on port-less `tail` (at tail.t0) and
    // off-axis on ported `vdd` (at vdd.t0).
    let lumped = netlist(&[
        "X1 outp inp tail.t0 vss nfet",
        "X2 outn inn tail.t1 vss nfet",
        "X3 outp clk vdd.t0 vss nfet",
        "X4 outn clk vdd.t1 vss nfet",
        "R0 tail.t0 tail.n0 10",
        "R1 tail.n0 tail.t1 10",
        "R2 vdd vdd.t0 4",
        "R3 vdd.t0 vdd.t1 8",
        "C0 tail.t0 clk 10f",
        "C1 vdd.t0 clk 6f",
    ]);
    let found = compared(&cards(&lumped), &package, &HashMap::new()).expect("compare");
    // Diagnostic never affects pass/fail or compared counts.
    assert!(found.mismatches.is_empty(), "{:?}", found.mismatches);

    let tail_clk = found
        .coupling_placements
        .iter()
        .find(|p| p.quantity.contains("tail to clk"))
        .expect("tail to clk diagnostic");
    assert!(!tail_clk.ported);
    assert!((tail_clk.value - 0.0).abs() < 1e-9);
    assert!((tail_clk.mirror_value - 20.0).abs() < 1e-9);
    assert!((tail_clk.capacitance - 10.0).abs() < 1e-9);
    assert_eq!(tail_clk.of.nets, vec!["tail", "clk"]);
    assert_eq!(tail_clk.of.devices, vec!["M1"]);
    assert_eq!(tail_clk.mirror_of.devices, vec!["M2"]);

    let vdd_clk = found
        .coupling_placements
        .iter()
        .find(|p| p.quantity.contains("vdd to clk"))
        .expect("vdd to clk diagnostic");
    assert!(vdd_clk.ported);
    assert!((vdd_clk.value - 0.0).abs() < 1e-9);
    assert!((vdd_clk.mirror_value - 8.0).abs() < 1e-9);

    // Case 2: weighted split on `tail` (20 % on tail.t0, 80 % on tail.n0):
    // M1.s sees 0.2*0 + 0.8*10 = 8 ohm; M2.s sees 0.2*20 + 0.8*10 = 12 ohm.
    let split = netlist(&[
        "X1 outp inp tail.t0 vss nfet",
        "X2 outn inn tail.t1 vss nfet",
        "X3 outp clk vdd.t0 vss nfet",
        "X4 outn clk vdd.t1 vss nfet",
        "R0 tail.t0 tail.n0 10",
        "R1 tail.n0 tail.t1 10",
        "R2 vdd vdd.t0 4",
        "R3 vdd.t0 vdd.t1 8",
        "C0 tail.t0 clk 2f",
        "C1 tail.n0 clk 8f",
    ]);
    let found_split = compared(&cards(&split), &package, &HashMap::new()).expect("compare");
    assert_eq!(found_split.compared, found.compared);
    assert!(found_split.mismatches.is_empty());
    let tail_split = found_split
        .coupling_placements
        .iter()
        .find(|p| p.quantity.contains("tail to clk"))
        .expect("tail split diagnostic");
    assert!((tail_split.value - 8.0).abs() < 1e-9);
    assert!((tail_split.mirror_value - 12.0).abs() < 1e-9);
    assert!((tail_split.capacitance - 10.0).abs() < 1e-9);
}
