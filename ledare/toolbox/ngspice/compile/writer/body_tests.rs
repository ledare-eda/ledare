// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `body.rs`: a module of cards written as the extraction's
//! netlist of the same cards was, and its refusals.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::cards::{Card as Typed, Device, Ideal, Parameter, card};
use circuit_rust_proto::ledare::{Cards, Module, Port, module};
use extraction_cards::Found;
use magic_netlist::Vocabulary;

use crate::body::{body, is_node};

/// The cells of the netlist below: a MOSFET's subcircuit and a diode's
/// model.
fn vocabulary() -> Vocabulary {
    let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    Vocabulary {
        subcircuits: BTreeMap::from([("nfet".to_string(), named(&["w", "l", "nrd"]))]),
        models: BTreeMap::from([("dn".to_string(), named(&["area", "pj"]))]),
    }
}

/// A netlist as the extraction names it: Magic's comment lines, a
/// `.subckt` card of two lines in Magic's order of its pins, a device of
/// each kind, the parasitics, an end comment and a comment line among the
/// cards.
const NAMED: &str = "* NGSPICE file created from top.ext - technology: tech

.subckt top vss b a
+ y
X0 y.t1 a vss vss nfet w=1u l=0.28u nrd=0.158602
D0 vss y dn area=0.44p pj=2.88u
R0 y y.t1 8.6086
* a line of its own
C0 a y 0.0876643f
C1 y.t1 vss 0.352936f ; **FLOATING
.ends
";

/// The schematic's ports, in its order, which the block's module has.
const PORTS: [&str; 4] = ["a", "b", "y", "vss"];

/// The module of `cards`, `top_extracted`, of the schematic's ports.
fn module(cards: Cards) -> Module {
    Module {
        name: "top_extracted".to_string(),
        ports: (PORTS.iter())
            .map(|name| Port {
                name: name.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Cards(Box::new(cards))),
        ..Default::default()
    }
}

#[test]
fn an_extractions_cards_are_written_as_its_netlist_was() {
    let spice = magic_netlist::parse("top", NAMED, &vocabulary(), true).expect("in the grammar");
    let found = Found {
        gds_sha256: "ab12".to_string(),
        naming_problem: None,
        points: vec![("X0".to_string(), 10, -20)],
        estimated_squares: Some((1, 1, 0.5)),
        own_fill: (0, 0),
    };
    let ports: Vec<String> = PORTS.iter().map(|port| port.to_string()).collect();
    let extraction = extraction_cards::message(&spice, &found, Some(&ports)).expect("a message");
    let cards = circuit_cards::of_extraction(&extraction).unwrap();
    let module = module(cards.clone());
    let written = body(&module, &cards, &vocabulary()).expect("written");
    // As the block under test renamed the extraction's netlist to its module
    // and its pins to its ports, before step 6: its subcircuit and pins
    // renamed, its cards' words, without its comment lines and end comments,
    // and Magic's `.ends`.
    let mut renamed = extraction_cards::spice(&extraction).expect("the netlist");
    renamed.subckt = "top_extracted".to_string();
    renamed.pins = ports;
    assert_eq!(written.lines(None), renamed.lines(None));
    assert_eq!(
        written.lines(None),
        [
            ".subckt top_extracted a b y vss",
            "X0 y.t1 a vss vss nfet w=1u l=0.28u nrd=0.158602",
            "D0 vss y dn area=0.44p pj=2.88u",
            "R0 y y.t1 8.6086",
            "C0 a y 0.0876643f",
            "C1 y.t1 vss 0.352936f",
            ".ends",
        ]
    );
    let x0 = written.cards().next().expect("a card");
    assert_eq!(x0.kind(), Some('X'));
    assert_eq!(x0.nodes(), ["y.t1", "a", "vss", "vss"]);
    assert_eq!(x0.cell(), Some("nfet"));
    assert_eq!(
        x0.parameters(),
        [("w", "1u"), ("l", "0.28u"), ("nrd", "0.158602")]
    );
}

fn device(name: &str, cell: &str, nets: &[&str], parameters: &[(&str, &str)]) -> Typed {
    Typed {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(Device {
            cell: cell.to_string(),
            nets: nets.iter().map(|net| net.to_string()).collect(),
            parameters: (parameters.iter())
                .map(|(name, value)| Parameter {
                    name: name.to_string(),
                    value: value.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, nets: [&str; 2], value: &str) -> Typed {
    Typed {
        name: name.to_string(),
        element: Some(card::Element::Resistor(Box::new(Ideal {
            nets: nets.iter().map(|net| net.to_string()).collect(),
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor(name: &str, nets: [&str; 2], value: &str) -> Typed {
    Typed {
        element: Some(card::Element::Capacitor(Box::new(Ideal {
            nets: nets.iter().map(|net| net.to_string()).collect(),
            value: value.to_string(),
            ..Default::default()
        }))),
        ..resistor(name, nets, value)
    }
}

/// The refusal of a module of `cards`.
fn refused(cards: Vec<Typed>) -> String {
    let cards = Cards {
        cards,
        ..Default::default()
    };
    body(&module(cards.clone()), &cards, &vocabulary()).expect_err("refused")
}

#[test]
fn what_ngspice_would_read_otherwise_is_refused() {
    assert_eq!(
        refused(vec![resistor("X1", ["a", "b"], "1")]),
        "top_extracted: card X1 is a resistor, which an R card is"
    );
    assert_eq!(
        refused(vec![resistor("R-1", ["a", "b"], "1")]),
        "top_extracted: card 'R-1' isn't named R, C, X or D and letters, digits and _"
    );
    assert_eq!(
        refused(vec![resistor("R1", ["a", "b"], "0.0001")]),
        "top_extracted: card R1 has a resistance below 0.001 ohm, the least that it may"
    );
    assert_eq!(
        refused(vec![resistor("R1", ["a", "b"], "1m")]),
        "top_extracted: card R1 has a value whose scale's suffix an R card doesn't take: 1m"
    );
    assert_eq!(
        refused(vec![capacitor("C1", ["a", "b"], "1k")]),
        "top_extracted: card C1 has a value that isn't a number: '1k'"
    );
    assert_eq!(
        refused(vec![device("X1", "nfet", &["a", "b"], &[("z", "1")])]),
        "top_extracted: card X1 gives z, which isn't one of the parameters that nfet takes \
         (l, nrd, w)"
    );
    // After a parameter that it takes, the cell is still the card's, not
    // the parameter before.
    assert_eq!(
        refused(vec![device(
            "X1",
            "nfet",
            &["a", "b"],
            &[("w", "1u"), ("z", "1")]
        )]),
        "top_extracted: card X1 gives z, which isn't one of the parameters that nfet takes \
         (l, nrd, w)"
    );
    assert_eq!(
        refused(vec![device(
            "X1",
            "nfet",
            &["a", "b"],
            &[("ledare_stress_on", "0")]
        )]),
        "top_extracted: card X1 gives ledare_stress_on, a parameter of the netlister's own, \
         which only it writes"
    );
    assert_eq!(
        refused(vec![device("X1", "pfet", &["a", "b"], &[])]),
        "top_extracted: card X1 instantiates pfet, which isn't one of the PDK's cells"
    );
    assert_eq!(
        refused(vec![device("D1", "dn", &["a"], &[])]),
        "top_extracted: card D1 is a D card without its anode and its cathode"
    );
    assert_eq!(
        refused(vec![device("D1", "nfet", &["a", "b"], &[])]),
        "top_extracted: card D1 is of nfet, which isn't one of the PDK's diodes' models"
    );
    assert_eq!(
        refused(vec![resistor("R1", ["a", "GND"], "1")]),
        "top_extracted: card R1 has the net GND, which ngspice takes as the global ground"
    );
    assert_eq!(
        refused(vec![resistor("R1", ["a", "n#"], "1")]),
        "top_extracted: card R1 has a net outside the grammar: 'n#'"
    );
    assert_eq!(
        refused(vec![
            device("X1", "nfet", &["a", "b"], &[]),
            resistor("R1", ["a", "x1.d"], "1"),
        ]),
        "top_extracted: the net x1.d is named as a net inside X1, which ngspice would join it to; \
         rename the net"
    );
    // A net of the instance's name alone is no net inside it, which
    // ledare/sim/cards_ngspice_test.py holds to ngspice.
    let apart = vec![
        device("X1", "nfet", &["a", "b"], &[]),
        resistor("R1", ["a", "x1"], "1"),
    ];
    let cards = Cards {
        cards: apart,
        ..Default::default()
    };
    assert!(body(&module(cards.clone()), &cards, &vocabulary()).is_ok());
    assert_eq!(
        refused(vec![
            resistor("R1", ["a", "b"], "1"),
            resistor("R1", ["a", "y"], "1")
        ]),
        "top_extracted: two cards are named R1"
    );
    assert_eq!(
        refused(vec![
            resistor("Ra", ["a", "b"], "1"),
            resistor("RA", ["a", "y"], "1")
        ]),
        "top_extracted: cards' names Ra and RA differ in case alone, which ngspice doesn't \
         tell apart"
    );
    assert_eq!(
        refused(vec![resistor("R1", ["a", "B"], "1")]),
        "top_extracted: nets b and B differ in case alone, which ngspice doesn't tell apart"
    );
}

/// The module of a resistor between `a` and `b`, named `name`, of `ports`.
fn named(name: &str, ports: &[&str]) -> (Module, Cards) {
    let cards = Cards {
        cards: vec![resistor("R1", ["a", "b"], "1")],
        ..Default::default()
    };
    let module = Module {
        name: name.to_string(),
        ports: (ports.iter())
            .map(|name| Port {
                name: name.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Cards(Box::new(cards.clone()))),
        ..Default::default()
    };
    (module, cards)
}

/// The refusal of the module `name` of `ports`.
fn refused_module(name: &str, ports: &[&str]) -> String {
    let (module, cards) = named(name, ports);
    body(&module, &cards, &vocabulary()).expect_err("refused")
}

/// A port twice, a module's name that its `.subckt` card wouldn't write as
/// one name, and a name that ngspice reserves are refused, as the grammar of
/// a module's SPICE text refused them, by the body itself, which the deck's
/// diodes and noise read too.
#[test]
fn a_modules_name_and_ports_that_ngspice_would_read_otherwise_are_refused() {
    assert!(
        body(
            &named("top", &["a", "b"]).0,
            &named("top", &["a", "b"]).1,
            &vocabulary()
        )
        .is_ok()
    );
    assert_eq!(
        refused_module("top", &["a", "b", "a"]),
        "top: the subcircuit has the pin a twice"
    );
    for name in ["m\nR1 a b 1", "0", "_top", "top.x", ""] {
        let found = refused_module(name, &["a", "b"]);
        assert!(
            found.ends_with(
                ": the module of cards is named outside the grammar of a subcircuit's name \
                 ([A-Za-z][A-Za-z0-9_]*), which its .subckt card writes"
            ),
            "{found}"
        );
    }
    assert!(refused_module("m\nR1 a b 1", &["a", "b"]).starts_with("'m\\nR1 a b 1': "));
    for name in ["temper", "GND", "Gnd"] {
        let found = refused_module(name, &["a", "b"]);
        assert!(
            found.starts_with(&format!("{name}: its subcircuit is named '{name}', ")),
            "{found}"
        );
    }
}

/// Every node of a module of cards, and the path to it inside instances,
/// `X<instance>.<node>` and `x<instance>.<node>`, as a deck probes and saves
/// it, is a node that a deck saves as the kernel runs it
/// (`deck_words::is_node`): each string of up to four characters of
/// letters, digits, `_`, `.`, and characters of neither, that the cards
/// take.
#[test]
fn every_node_of_the_cards_is_one_that_a_deck_saves() {
    const CHARACTERS: [char; 10] = ['a', 'Z', '0', '_', '.', '[', ']', '#', '-', ' '];
    let mut nodes = vec![String::new()];
    let mut taken = 0;
    for _ in 0..4 {
        nodes = nodes
            .iter()
            .flat_map(|node| CHARACTERS.iter().map(move |c| format!("{node}{c}")))
            .collect();
        for node in nodes.iter().filter(|node| is_node(node)) {
            taken += 1;
            for path in [node.clone(), format!("XX1.{node}"), format!("xdut.{node}")] {
                assert!(deck_words::is_node(&path), "{path:?}");
            }
        }
    }
    assert!(taken > 0);
}
