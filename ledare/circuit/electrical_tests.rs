// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Device, Intent, MirroredPair, Module, Mosfet, NetPair as Pair, Netlist, Package, Polarity,
    Port, SymmetryPair, device, intent, module,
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

fn stated(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

fn pair(a: &str, b: &str) -> Pair {
    Pair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    }
}

fn parasitics(exclude: &[(&str, &str)], nets: &[&str]) -> MirrorParasitics {
    MirrorParasitics {
        capacitance: true,
        nets: nets.iter().map(|net| net.to_string()).collect(),
        exclude_capacitances: exclude.iter().map(|(a, b)| pair(a, b)).collect(),
        ..Default::default()
    }
}

/// A differential pair, M1 and M2 symmetric, beside a current mirror
/// M3, M4 whose diode is on one side, mirrored: ref and sink have no
/// image with the mirrored pairs, and are their own by the symmetric ones.
fn cell() -> Package {
    let nets = ["i1", "i2", "o1", "o2", "bias", "vss", "ref", "sink", "t"];
    Package {
        modules: vec![Module {
            name: "cell".to_string(),
            ports: nets[..8]
                .iter()
                .map(|net| Port {
                    name: net.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(
                Netlist {
                    nets: nets.iter().map(|net| net.to_string()).collect(),
                    devices: vec![
                        nmos("M0", ["t", "bias", "vss", "vss"]),
                        nmos("M1", ["o1", "i1", "t", "vss"]),
                        nmos("M2", ["o2", "i2", "t", "vss"]),
                        nmos("M3", ["ref", "ref", "vss", "vss"]),
                        nmos("M4", ["sink", "ref", "vss", "vss"]),
                    ],
                    intents: vec![
                        stated(
                            SymmetryPair {
                                a: "M1".to_string(),
                                b: "M2".to_string(),
                                ..Default::default()
                            }
                            .into(),
                        ),
                        stated(
                            MirroredPair {
                                a: "M3".to_string(),
                                b: "M4".to_string(),
                                ..Default::default()
                            }
                            .into(),
                        ),
                    ],
                    ..Default::default()
                }
                .into(),
            ),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn nets(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn exclusion_errors_are_found_in_order() {
    let known = ["a".to_string(), "b".to_string()];
    let mut value = parasitics(&[("a", "it's"), ("b", "b"), ("\u{200b}", "a")], &[]);
    value.capacitance = false;
    assert_eq!(
        exclusion_errors(&value, &known),
        [
            "capacitance exclusions need capacitance enabled",
            "capacitance exclusion refers to unknown net 'it\\'s'",
            "capacitance exclusion needs two distinct nets",
            "capacitance exclusion refers to unknown net '\u{200b}'",
        ]
    );
    assert!(exclusion_errors(&parasitics(&[("a", "b")], &[]), &known).is_empty());
}

#[test]
fn exclusions_name_a_comparison_by_its_first_pair() {
    let cell = cell();
    let modules = Modules::of(&cell);
    // Two that name one comparison, written either way round.
    let value = parasitics(&[("o1", "i1"), ("i2", "o2")], &[]);
    assert_eq!(
        exclusions(&value, &modules, "cell"),
        Ok(BTreeMap::from([(
            ("i1".to_string(), "o1".to_string()),
            nets(&["i1", "i2", "o1", "o2"])
        )]))
    );
    // Selected by a net of the image's side.
    let value = parasitics(&[("i1", "o1")], &["o2"]);
    assert_eq!(exclusions(&value, &modules, "cell").map(|f| f.len()), Ok(1));
    assert_eq!(
        exclusions(&parasitics(&[], &[]), &modules, "cell"),
        Ok(BTreeMap::new())
    );
}

#[test]
fn a_net_without_an_image_takes_the_symmetric_pairs_map() {
    let cell = cell();
    let modules = Modules::of(&cell);
    let value = parasitics(&[("ref", "i1")], &[]);
    assert_eq!(
        exclusions(&value, &modules, "cell"),
        Ok(BTreeMap::from([(
            ("i1".to_string(), "ref".to_string()),
            nets(&["i1", "i2", "ref"])
        )]))
    );
    let value = parasitics(&[("ref", "sink")], &[]);
    assert_eq!(
        exclusions(&value, &modules, "cell"),
        Err(Failure::Exclusion(
            "capacitance exclusion 'ref', 'sink' is its own mirror image".to_string()
        ))
    );
}

#[test]
fn exclusions_that_identify_no_comparison_are_refused() {
    let cell = cell();
    let modules = Modules::of(&cell);
    let refused = |exclude: &[(&str, &str)], selected: &[&str]| {
        exclusions(&parasitics(exclude, selected), &modules, "cell")
    };
    assert_eq!(
        refused(&[("o1", "o2")], &[]),
        Err(Failure::Exclusion(
            "capacitance exclusion 'o1', 'o2' is its own mirror image".to_string()
        ))
    );
    assert_eq!(
        refused(&[("i1", "o1")], &["t"]),
        Err(Failure::Exclusion(
            "capacitance exclusion 'i1', 'o1' is outside the selected nets".to_string()
        ))
    );
    assert_eq!(
        refused(&[("i1", "nowhere"), ("o1", "o1")], &[]),
        Err(Failure::Exclusion(
            "capacitance exclusion refers to unknown net 'nowhere'; capacitance exclusion needs \
             two distinct nets"
                .to_string()
        ))
    );
    assert!(matches!(
        exclusions(&parasitics(&[], &[]), &modules, "nowhere"),
        Err(Failure::Missing(_))
    ));
}

#[test]
fn a_comparison_needs_an_image_in_a_map() {
    // Mirrored pairs alone: ref has no image, and no symmetric map to fall
    // back on.
    let mut cell = cell();
    if let Some(module::Body::Netlist(netlist)) = &mut cell.modules[0].body {
        netlist.intents.remove(0);
    }
    let modules = Modules::of(&cell);
    assert_eq!(
        exclusions(&parasitics(&[("ref", "i1")], &[]), &modules, "cell"),
        Err(Failure::Exclusion(
            "capacitance exclusion 'ref', 'i1' has no mirror comparison".to_string()
        ))
    );
}

#[test]
fn exclusions_fail_as_the_symmetry_fails() {
    let mut cell = cell();
    if let Some(module::Body::Netlist(netlist)) = &mut cell.modules[0].body {
        netlist.intents.push(stated(
            MirroredPair {
                a: "M1".to_string(),
                b: "M0".to_string(),
                ..Default::default()
            }
            .into(),
        ));
    }
    let modules = Modules::of(&cell);
    assert_eq!(
        exclusions(&parasitics(&[("i1", "o1")], &[]), &modules, "cell"),
        Err(Failure::Symmetry(
            "cell: M1 is in a symmetric pair and a mirrored pair".to_string()
        ))
    );
    // Without exclusions, no symmetry is read.
    assert_eq!(
        exclusions(&parasitics(&[], &[]), &modules, "cell"),
        Ok(BTreeMap::new())
    );
}

#[test]
fn a_declaration_covers_the_comparisons_that_it_selects_but_its_exclusions() {
    let value = MirrorParasitics {
        nets: vec!["outp".to_string(), "outn".to_string()],
        capacitance: true,
        resistance: false,
        exclude_capacitances: vec![Pair {
            a: "x".to_string(),
            b: "outp".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let capacitance = |pair, image| covers(&value, Comparison::Capacitance, pair, image);
    assert!(capacitance(["outp", "y"], ["outn", "z"]));
    // Of no net that it names.
    assert!(!capacitance(["a", "b"], ["c", "d"]));
    // An excluded pair, either way round, on either side.
    assert!(!capacitance(["outp", "x"], ["outn", "w"]));
    assert!(!capacitance(["outn", "w"], ["x", "outp"]));
    // A kind that it doesn't select.
    assert!(!covers(
        &value,
        Comparison::Resistance,
        ["outp", "y"],
        ["outn", "z"]
    ));
    // Of every net where it names none; a resistance has no exclusions.
    let whole = MirrorParasitics {
        resistance: true,
        ..value.clone()
    };
    assert!(covers(
        &MirrorParasitics {
            nets: Vec::new(),
            ..whole.clone()
        },
        Comparison::Resistance,
        ["a", "b"],
        ["c", "d"]
    ));
    assert!(covers(
        &whole,
        Comparison::Resistance,
        ["outp", "x"],
        ["outn", "w"]
    ));
}
