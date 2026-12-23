// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::{Device, Module, Mosfet, Netlist, Package, cards, device};
use compile_rust_proto::ledare::sim::{Annotated, Fixture, NodeWeight, PinPoint, Place, PlacedPin};
use dut_rust_proto::ledare::dut::BrokenNet;
use spec_report_rust_proto::ledare::SpecReport;

use super::*;

const TOP: &str = "amp_extracted";

/// A block extracted from its layout: one transistor whose gate and drain
/// are each at the end of a wire of `links` resistors.
fn block(links: usize) -> BlockUnderTest {
    let mut body = vec![cards::Card {
        name: "X0".into(),
        element: Some(Element::from(cards::Device {
            cell: "fet".into(),
            nets: vec![
                format!("y.t{links}"),
                format!("a.t{links}"),
                "vss".into(),
                "vss".into(),
            ],
            ..Default::default()
        })),
        ..Default::default()
    }];
    for net in ["a", "y"] {
        let mut node = net.to_string();
        for i in 1..=links {
            let next = format!("{net}.t{i}");
            body.push(cards::Card {
                name: format!("R{net}{i}"),
                element: Some(Element::Resistor(Box::new(cards::Ideal {
                    nets: vec![node, next.clone()],
                    value: "1".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
            node = next;
        }
    }
    let schematic = Package {
        top: "amp".into(),
        modules: vec![Module {
            name: "amp".into(),
            body: Some(module::Body::from(Netlist {
                nets: ["a", "vss", "y"].map(String::from).to_vec(),
                devices: vec![Device {
                    name: "M1".into(),
                    kind: Some(device::Kind::from(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vss".into(),
                        b: "vss".into(),
                        cell: "fet".into(),
                        finger_width_nm: 1000,
                        length_nm: 150,
                        multiplier: 1,
                        fingers: 1,
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut annotated = Annotated {
        module: TOP.into(),
        schematic: MessageField::some(schematic),
        ..Default::default()
    };
    annotated.places.get_or_insert_default().places.push(Place {
        instance: "X0".into(),
        device: "M1".into(),
        ..Default::default()
    });
    BlockUnderTest {
        dut: MessageField::some(Fixture {
            testbench: MessageField::some(Package {
                top: TOP.into(),
                modules: vec![Module {
                    name: TOP.into(),
                    body: Some(module::Body::from(Cards {
                        cards: body,
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            annotated: vec![annotated],
            ..Default::default()
        }),
        report: MessageField::some(SpecReport {
            block: "//amp:amp".into(),
            netlist: spec_report::Netlist::EXTRACTED.into(),
            resting: vec!["with what it rested on".into()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn nodes(block: &BlockUnderTest) -> BTreeSet<String> {
    let top = &block.dut.testbench.modules[0];
    circuit_cards::nodes(top, circuit_cards::body(top).unwrap())
        .into_iter()
        .collect()
}

fn broken(module: &str, net: &str) -> BrokenNets {
    BrokenNets {
        nets: vec![BrokenNet {
            module: module.into(),
            net: net.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_reduction_is_recorded_and_rested_on() {
    let mut reduced = block(150);
    let before = nodes(&reduced).len();
    reduce(
        &mut reduced,
        &BrokenNets::default(),
        &Of::Block(Level::Default),
    )
    .unwrap();
    let after = nodes(&reduced).len();
    assert!(after < before);
    let pex = &reduced.report.pex;
    assert_eq!(pex.stated, pex::Level::REDUCED);
    assert_eq!(pex.used, pex::Level::REDUCED);
    assert_eq!(
        (pex.extracted_nodes, pex.simulated_nodes),
        (before as u32, after as u32)
    );
    assert!(pex.simulated_cards < pex.extracted_cards);
    assert_eq!(
        reduced.report.resting,
        [
            "with what it rested on".to_string(),
            format!("with its extracted wiring reduced, from {before} nodes to {after}"),
        ]
    );
}

/// Each wire is one node at `capacitance_only`, however small the block is,
/// and what reads a node of the wire reads that one.
#[test]
fn wires_without_resistance_are_a_node_each() {
    let mut joined = block(3);
    let read = |node: &str| PlacedPin {
        instance: "X1".into(),
        pin: "in".into(),
        points: vec![PinPoint {
            nodes: vec![NodeWeight {
                node: node.into(),
                weight: 1.,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    joined.dut.get_or_insert_default().annotated[0].pins = vec![read("a.t2")];
    reduce(
        &mut joined,
        &BrokenNets::default(),
        &Of::Block(Level::Capacitance),
    )
    .unwrap();
    assert_eq!(nodes(&joined), ["a", "vss", "y"].map(String::from).into());
    assert_eq!(joined.dut.annotated[0].pins, [read("a")]);
    let pex = &joined.report.pex;
    assert_eq!(pex.stated, pex::Level::CAPACITANCE_ONLY);
    assert_eq!(pex.used, pex::Level::CAPACITANCE_ONLY);
    assert_eq!(
        joined.report.resting[1],
        "with its extracted wiring reduced to capacitance alone, from 9 nodes to 3"
    );
}

#[test]
fn a_small_block_keeps_its_extraction_and_says_so() {
    let mut small = block(3);
    let full = small.clone();
    reduce(
        &mut small,
        &BrokenNets::default(),
        &Of::Block(Level::Default),
    )
    .unwrap();
    assert_eq!(small.dut, full.dut);
    assert_eq!(small.report.resting, full.report.resting);
    let pex = &small.report.pex;
    assert_eq!(pex.stated, pex::Level::REDUCED);
    assert_eq!(pex.used, pex::Level::FULL);
    assert_eq!(pex.extracted_nodes, pex.simulated_nodes);
    assert_eq!(pex.extracted_cards, pex.simulated_cards);
}

#[test]
fn a_broken_nets_wire_stays_whole() {
    for level in [Level::Default, Level::Aggressive, Level::Capacitance] {
        let mut held = block(150);
        let of = |block: &BlockUnderTest, net: &str| {
            let stem = format!("{net}.");
            nodes(block)
                .into_iter()
                .filter(|node| node == net || node.starts_with(&stem))
                .collect::<Vec<_>>()
        };
        let (gate, drain) = (of(&held, "a"), of(&held, "y"));
        reduce(&mut held, &broken(TOP, "a"), &Of::Block(level)).unwrap();
        assert_eq!(of(&held, "a"), gate, "{level:?}");
        assert!(of(&held, "y").len() < drain.len(), "{level:?}");
    }
}

#[test]
fn a_block_without_extracted_wiring_is_refused() {
    let mut schematic = block(3);
    schematic.report.get_or_insert_default().netlist = spec_report::Netlist::SCHEMATIC.into();
    let of = Of::Block(Level::Default);
    let why = reduce(&mut schematic, &BrokenNets::default(), &of).unwrap_err();
    assert!(why.contains("extracted from its layout"), "{why}");
}

/// A schematic that places the block of `block` twice, once below a child
/// that is a schematic too, each as `splice` records it.
fn parent(links: usize) -> BlockUnderTest {
    let mut parent = block(links);
    let extracted = |field: &str, target: &str| ChildForm {
        field: field.into(),
        target: target.into(),
        form: child_form::Form::EXTRACTED.into(),
        module: TOP.into(),
        resting: vec!["with what it rested on".into()],
        ..Default::default()
    };
    let report = parent.report.get_or_insert_default();
    report.netlist = spec_report::Netlist::SCHEMATIC.into();
    report.child_forms = vec![
        extracted("amp", "//amp:amp"),
        ChildForm {
            field: "stage".into(),
            target: "//stage:stage".into(),
            form: child_form::Form::SCHEMATIC.into(),
            children: vec![extracted("inner", "//amp:amp")],
            ..Default::default()
        },
        ChildForm {
            field: "absent".into(),
            target: "//amp:amp".into(),
            form: child_form::Form::EXTRACTED.into(),
            unplaced: true,
            ..Default::default()
        },
    ];
    parent
}

fn below(levels: &[(&str, Level)]) -> Of {
    Of::Below(
        levels
            .iter()
            .map(|(target, level)| ((*target).to_owned(), *level))
            .collect(),
    )
}

#[test]
fn a_block_below_a_schematic_is_reduced_once_and_recorded_where_it_stands() {
    let mut reduced = parent(150);
    let before = nodes(&reduced).len();
    let of = below(&[("//amp:amp", Level::Default)]);
    reduce(&mut reduced, &BrokenNets::default(), &of).unwrap();
    let after = nodes(&reduced).len();
    assert!(after < before);
    let report = &reduced.report;
    assert!(!report.pex.is_set());
    let rests = format!("with its extracted wiring reduced, from {before} nodes to {after}");
    let [amp, stage, absent] = report.child_forms.as_slice() else {
        panic!("three children")
    };
    for form in [amp, &stage.children[0]] {
        assert_eq!(form.pex.used, pex::Level::REDUCED);
        assert_eq!(form.pex.simulated_nodes as usize, after);
        assert_eq!(form.resting[1], rests);
    }
    assert!(!stage.pex.is_set() && !absent.pex.is_set());
    assert_eq!(
        report.resting[1..],
        [format!("amp: {rests}"), format!("stage: inner: {rests}")]
    );
}

#[test]
fn a_loop_broken_below_a_schematic_keeps_its_wire_whole() {
    let mut held = parent(150);
    let gate = |block: &BlockUnderTest| {
        nodes(block)
            .into_iter()
            .filter(|node| node == "a" || node.starts_with("a."))
            .count()
    };
    let of = below(&[("//amp:amp", Level::Aggressive)]);
    let mut breaks = broken(TOP, "a");
    breaks.nets.extend(broken("another", "y").nets);
    reduce(&mut held, &breaks, &of).unwrap();
    assert_eq!(gate(&held), 151);
    assert_eq!(
        held.report.child_forms[0].pex.stated,
        pex::Level::AGGRESSIVELY_REDUCED
    );
}

/// A block and a variant of the same circuit, whose modules `splice` names
/// apart: each has the level that its target states, or all of its wiring.
#[test]
fn two_targets_of_one_circuit_each_have_their_own_level() {
    const SAME: &str = "amp_extracted_same";
    let two = || {
        let mut two = parent(150);
        let inner = &mut two.report.get_or_insert_default().child_forms[1].children[0];
        inner.target = "//amp:same".into();
        inner.module = SAME.into();
        let fixture = two.dut.get_or_insert_default();
        let package = fixture.testbench.get_or_insert_default();
        let mut module = package
            .modules
            .iter()
            .find(|module| module.name == TOP)
            .unwrap()
            .clone();
        module.name = SAME.into();
        package.modules.push(module);
        let mut annotated = fixture.annotated[0].clone();
        annotated.module = SAME.into();
        fixture.annotated.push(annotated);
        two
    };
    let cards = |block: &BlockUnderTest, name: &str| {
        let module = |module: &&Module| module.name == name;
        let found = block.dut.testbench.modules.iter().find(module).unwrap();
        circuit_cards::body(found).unwrap().cards.len()
    };
    let full = cards(&two(), TOP);
    let mut one = two();
    let of = below(&[("//amp:amp", Level::Default)]);
    reduce(&mut one, &BrokenNets::default(), &of).unwrap();
    assert!(cards(&one, TOP) < full);
    assert_eq!(cards(&one, SAME), full);
    assert!(!one.report.child_forms[1].children[0].pex.is_set());

    let mut both = two();
    let of = below(&[
        ("//amp:amp", Level::Default),
        ("//amp:same", Level::Aggressive),
    ]);
    reduce(&mut both, &BrokenNets::default(), &of).unwrap();
    let forms = &both.report.child_forms;
    assert_eq!(forms[0].pex.stated, pex::Level::REDUCED);
    assert_eq!(
        forms[1].children[0].pex.stated,
        pex::Level::AGGRESSIVELY_REDUCED
    );
}

#[test]
fn arguments_name_each_file_and_a_level_once() {
    let parsed = |args: &[&str]| parse_args(args.iter().map(ToString::to_string));
    let given = ["--block=b", "--breaks=n", "--level=reduced", "--out=o"];
    assert_eq!(parsed(&given).unwrap().of, Of::Block(Level::Default));
    assert!(parsed(&given[..3]).unwrap_err().contains("--out"));
    for (extra, why) in [
        ("--level=reduced", "given twice"),
        ("--other=x", "unknown argument"),
    ] {
        let mut wrong = given.to_vec();
        wrong.push(extra);
        assert!(parsed(&wrong).unwrap_err().contains(why));
    }
    let why = parsed(&["--block=b", "--breaks=n", "--level=full", "--out=o"]).unwrap_err();
    assert!(why.contains("\"full\""), "{why}");
    let files = ["--block=b", "--breaks=n", "--out=o"];
    let with = |more: &[&str]| parsed(&[&files[..], more].concat());
    assert_eq!(
        with(&["--below=//a:b=reduced", "--below=//c=capacitance_only"])
            .unwrap()
            .of,
        below(&[("//a:b", Level::Default), ("//c", Level::Capacitance)])
    );
    assert!(with(&[]).unwrap_err().contains("give --level, or --below"));
    assert!(with(&["--level=reduced", "--below=//a:b=reduced"]).is_err());
    assert!(
        with(&["--below=//a:b=reduced", "--below=//a:b=reduced"])
            .unwrap_err()
            .contains("twice")
    );
}
