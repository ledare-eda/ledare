// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::cards::{Card, Device as CardDevice, Ideal, card};
use circuit_rust_proto::ledare::{
    Cards, Device, Module, Mosfet, Netlist, Package, Port, device, module,
};
use sim_compile_terminal::{GATE, Pin};

use super::{Cut, Refusal, apply, cut};

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            cell: "nfet".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn ports(names: &[&str]) -> Vec<Port> {
    names
        .iter()
        .map(|name| Port {
            name: (*name).to_string(),
            ..Default::default()
        })
        .collect()
}

/// The schematic: `block`, whose M1 and M2 have their gates on its port `g`,
/// M1 its drain on its port `d1`, M2 on `d2`, and both their sources on
/// `vss`.
fn schematic() -> Package {
    Package {
        modules: vec![Module {
            name: "block".to_string(),
            ports: ports(&["g", "d1", "d2", "vss"]),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["d1", "d2", "g", "vss"].map(String::from).to_vec(),
                devices: vec![
                    mosfet("M1", "d1", "g", "vss"),
                    mosfet("M2", "d2", "g", "vss"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "block".to_string(),
        ..Default::default()
    }
}

/// An X card of the cell `nfet` on `nets`, drain, gate, source and body.
fn finger(name: &str, nets: [&str; 4]) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(CardDevice {
            cell: "nfet".to_string(),
            nets: nets.map(String::from).to_vec(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Resistor(Box::new(Ideal {
            nets: vec![a.to_string(), b.to_string()],
            value: "10".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor(name: &str, a: &str, b: &str) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Capacitor(Box::new(Ideal {
            nets: vec![a.to_string(), b.to_string()],
            value: "1f".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The block extracted, a module of `cards` of the schematic's ports.
fn extracted(cards: Vec<Card>) -> Module {
    Module {
        name: "block_extracted".to_string(),
        ports: ports(&["g", "d1", "d2", "vss"]),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The places of the extraction's fingers: M1's X1 and X2, M2's X3.
const PLACES: [(&str, &str); 3] = [("X1", "M1"), ("X2", "M1"), ("X3", "M2")];

/// The gate's mesh: M1's fingers' gates on `g.t1` and `g.t2`, strapped by
/// R1 and R2 to `g.n1`, which R3 joins to `g.n2` and R4 to `g`, the port;
/// M2's finger's gate on `g.t5`, R5 from `g`; a capacitor across M1's
/// fingers' gates, and one from `g.n1` to `vss`, a parasitic of its node.
fn mesh() -> Vec<Card> {
    vec![
        finger("X1", ["d1.t1", "g.t1", "vss", "vss"]),
        finger("X2", ["vss", "g.t2", "d1.t2", "vss"]),
        finger("X3", ["d2", "g.t5", "vss", "vss"]),
        resistor("R1", "g.t1", "g.n1"),
        resistor("R2", "g.t2", "g.n1"),
        resistor("R3", "g.n1", "g.n2"),
        resistor("R4", "g.n2", "g"),
        resistor("R5", "g", "g.t5"),
        resistor("R6", "d1.t1", "d1"),
        resistor("R7", "d1", "d1.t2"),
        capacitor("C1", "g.t1", "g.t2"),
        capacitor("C2", "g.n1", "vss"),
    ]
}

/// The position of the card `name` among `cards`.
fn at(cards: &[Card], name: &str) -> usize {
    cards.iter().position(|found| found.name == name).unwrap()
}

fn cut_of(
    cards: Vec<Card>,
    places: Option<&[(&str, &str)]>,
    device: &str,
    pin: Pin,
) -> Result<Cut, Refusal> {
    cut(&extracted(cards), &schematic(), places, device, pin)
}

#[test]
fn the_cut_nearest_the_gate_is_where_its_strap_meets_the_net() {
    let cards = mesh();
    // g.n1 separates M1's fingers from M2's and the port with two nodes on
    // their side; g.n2 and g with three and four. R1's and R2's ends on
    // g.n1 move, so their resistance is on the device's side; the capacitor
    // across the fingers stays between them, the one to vss on g.n1.
    assert_eq!(
        cut_of(cards.clone(), Some(&PLACES), "M1", Pin::Gate),
        Ok(Cut {
            node: "g.n1".to_string(),
            moved: vec![(at(&cards, "R1"), 1), (at(&cards, "R2"), 1)],
            device_side: vec!["g.t1".to_string(), "g.t2".to_string()],
        })
    );
    // A wire from a finger past g.n1 to g.n2 moves the cut to g.n2, whose
    // device side holds g.n1 too: R3's end there moves, and R8's.
    let mut bypassed = mesh();
    bypassed.push(resistor("R8", "g.t1", "g.n2"));
    assert_eq!(
        cut_of(bypassed.clone(), Some(&PLACES), "M1", Pin::Gate),
        Ok(Cut {
            node: "g.n2".to_string(),
            moved: vec![(at(&bypassed, "R3"), 1), (at(&bypassed, "R8"), 1)],
            device_side: ["g.n1", "g.t1", "g.t2"].map(String::from).to_vec(),
        })
    );
    // A capacitor across is a path at AC too: from g.t2 to g it leaves g
    // itself as the one node that separates them, the port's.
    let mut coupled = mesh();
    coupled.push(capacitor("C3", "g.t2", "g"));
    assert_eq!(
        cut_of(coupled.clone(), Some(&PLACES), "M1", Pin::Gate),
        Ok(Cut {
            node: "g".to_string(),
            moved: vec![(at(&coupled, "R4"), 1), (at(&coupled, "C3"), 1)],
            device_side: ["g.n1", "g.n2", "g.t1", "g.t2"].map(String::from).to_vec(),
        })
    );
    // M2's one finger sits on g.t5 alone: the cut splits that node.
    assert_eq!(
        cut_of(mesh(), Some(&PLACES), "M2", Pin::Gate),
        Ok(Cut {
            node: "g.t5".to_string(),
            moved: vec![(at(&cards, "X3"), 1)],
            device_side: Vec::new(),
        })
    );
}

#[test]
fn a_drain_is_the_card_s_terminal_on_its_net_either_way_round() {
    let cards = mesh();
    // X2's drain is its source's place, which the extraction swapped.
    assert_eq!(
        cut_of(cards.clone(), Some(&PLACES), "M1", Pin::Drain),
        Ok(Cut {
            node: "d1".to_string(),
            moved: vec![(at(&cards, "R6"), 1), (at(&cards, "R7"), 0)],
            device_side: vec!["d1.t1".to_string(), "d1.t2".to_string()],
        })
    );
}

#[test]
fn the_cut_rejoined_is_the_extraction() {
    let cards = mesh();
    let found = cut_of(cards.clone(), Some(&PLACES), "M1", Pin::Gate).unwrap();
    let mut edited = Cards {
        cards: cards.clone(),
        ..Default::default()
    };
    apply(&mut edited, &found, "M1_g");
    let nets = |cards: &[Card], name: &str| -> Vec<String> {
        match &cards[at(cards, name)].element {
            Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
                ideal.nets.clone()
            }
            Some(card::Element::Device(device)) => device.nets.clone(),
            None => Vec::new(),
        }
    };
    assert_eq!(nets(&edited.cards, "R1"), ["g.t1", "M1_g"]);
    assert_eq!(nets(&edited.cards, "R2"), ["g.t2", "M1_g"]);
    // Every other card as it was; the break's node joined to g.n1 again,
    // every card is the extraction's.
    for (before, after) in cards.iter().zip(&edited.cards) {
        let mut rejoined = after.clone();
        if let Some(card::Element::Resistor(ideal)) = &mut rejoined.element {
            for net in &mut ideal.nets {
                if net == "M1_g" {
                    *net = "g.n1".to_string();
                }
            }
        }
        assert_eq!(&rejoined, before);
    }
}

#[test]
fn refuses_fingers_that_reach_the_net_by_two_paths() {
    // X1's gate reaches the port by R1, and X2's M2's gate by R2, which no
    // one node separates; R9 joins the fingers' gates.
    let cards = vec![
        finger("X1", ["d1", "g.t1", "vss", "vss"]),
        finger("X2", ["d1", "g.t2", "vss", "vss"]),
        finger("X3", ["d2", "g.t5", "vss", "vss"]),
        resistor("R1", "g.t1", "g"),
        resistor("R2", "g.t2", "g.t5"),
        resistor("R9", "g.t1", "g.t2"),
    ];
    let refused = cut_of(cards, Some(&PLACES), "M1", Pin::Gate).unwrap_err();
    assert_eq!(
        refused,
        Refusal::Parallel {
            what: "M1's gate".to_string(),
            net: "g".to_string(),
            paths: vec![
                "from X1's gate on g.t1, by R1 to g, which holds the block's port g".to_string(),
                "from X2's gate on g.t2, by R2 to g.t5, which holds X3's gate, a finger of M2"
                    .to_string(),
            ],
        }
    );
    assert_eq!(
        refused.to_string(),
        format!(
            "M1's gate doesn't break after layout: its fingers reach the rest of g by paths of \
             its wiring that share no node, so that no one node or wire separates them: from \
             X1's gate on g.t1, by R1 to g, which holds the block's port g; and from X2's gate \
             on g.t2, by R2 to g.t5, which holds X3's gate, a finger of M2; {GATE}"
        )
    );
}

#[test]
fn refuses_a_node_that_another_device_shares() {
    // A dummy, X9, shares X1's drain's diffusion, d1.t1; and X2's source,
    // which isn't M1's drain, is on vss.
    let mut cards = mesh();
    cards.push(finger("X9", ["vss", "vss", "d1.t1", "vss"]));
    let refused = cut_of(cards, Some(&PLACES), "M1", Pin::Drain).unwrap_err();
    assert_eq!(
        refused,
        Refusal::Shared {
            what: "M1's drain".to_string(),
            nodes: vec![(
                "d1.t1".to_string(),
                vec!["X9's source, a dummy's, which no place names".to_string()]
            )],
        }
    );
    assert_eq!(
        refused.to_string(),
        format!(
            "M1's drain doesn't break after layout: another terminal is on a node of its \
             fingers', as a dummy shares a finger's diffusion, so that no node or wire of the \
             net's wiring separates the fingers from it: on d1.t1, X9's source, a dummy's, which \
             no place names; {GATE}"
        )
    );
    // A finger's own other terminal on its gate's node, as a diode's, is
    // another terminal too.
    let mut diode = mesh();
    diode[0] = finger("X1", ["g.t1", "g.t1", "vss", "vss"]);
    assert_eq!(
        cut_of(diode, Some(&PLACES), "M1", Pin::Gate),
        Err(Refusal::Shared {
            what: "M1's gate".to_string(),
            nodes: vec![(
                "g.t1".to_string(),
                vec!["X1's drain, a finger of M1".to_string()]
            )],
        })
    );
}

#[test]
fn refuses_a_finger_mapping_missing_or_ambiguous() {
    let refused = |cards: Vec<Card>, places: Option<&[(&str, &str)]>| match cut_of(
        cards,
        places,
        "M1",
        Pin::Gate,
    ) {
        Err(Refusal::Mapping(words)) => words,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        refused(mesh(), None),
        "block_extracted, a block extracted from its layout, carries no places of its fingers, \
         by which a break after layout finds the cards that are M1's fingers"
    );
    assert_eq!(
        refused(mesh(), Some(&[("X3", "M2")])),
        "no place of block_extracted, a block extracted from its layout, names a card that is \
         a finger of M1"
    );
    assert_eq!(
        refused(mesh(), Some(&[("X1", "M1"), ("X7", "M1")])),
        "a place names X7 as a finger of M1, and block_extracted has no card X7"
    );
    assert_eq!(
        refused(mesh(), Some(&[("X1", "M1"), ("X1", "M2")])),
        "2 places name X1, as a finger of M1 and M2, so which device it is a finger of isn't \
         known"
    );
    assert_eq!(
        refused(mesh(), Some(&[("R1", "M1")])),
        "a place names R1 as a finger of M1, and R1 isn't a MOSFET's card of four terminals"
    );
    let mut elsewhere = mesh();
    elsewhere[1] = finger("X2", ["vss", "d2", "d1.t2", "vss"]);
    assert_eq!(
        refused(elsewhere, Some(&PLACES)),
        "X2, a finger of M1, has its gate on d2, a node of d2, where M1's gate is on g"
    );
    let drain = |cards: Vec<Card>| match cut_of(cards, Some(&PLACES), "M1", Pin::Drain) {
        Err(Refusal::Mapping(words)) => words,
        other => panic!("{other:?}"),
    };
    let mut neither = mesh();
    neither[1] = finger("X2", ["vss", "g.t2", "vss", "vss"]);
    assert_eq!(
        drain(neither),
        "X2, a finger of M1, has neither its drain nor its source on d1, where M1's drain is"
    );
    let mut both = mesh();
    both[1] = finger("X2", ["d1.t2", "g.t2", "d1.t2", "vss"]);
    assert_eq!(
        drain(both),
        "X2, a finger of M1, has both its drain and its source on d1, so which of them is \
         M1's drain isn't known"
    );
}

#[test]
fn refuses_fingers_that_reach_nothing_else_of_their_net() {
    // M1's gates strapped to each other alone.
    let cards = vec![
        finger("X1", ["d1", "g.t1", "vss", "vss"]),
        finger("X2", ["d1", "g.t2", "vss", "vss"]),
        resistor("R9", "g.t1", "g.t2"),
    ];
    let refused = cut_of(cards, Some(&PLACES), "M1", Pin::Gate).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "M1's gate doesn't break after layout: its fingers' terminals reach no other terminal \
         of g through its wiring, so that no loop passes them"
    );
}
