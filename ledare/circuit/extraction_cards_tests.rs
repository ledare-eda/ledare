// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use external_spice::Vocabulary;

use super::*;

/// The cells of Magic's netlists below: a MOSFET's subcircuit and a
/// diode's model.
fn vocabulary() -> Vocabulary {
    let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    Vocabulary {
        subcircuits: BTreeMap::from([("nfet".to_string(), named(&["w", "l", "nrd"]))]),
        models: BTreeMap::from([("dn".to_string(), named(&["area", "pj"]))]),
    }
}

/// A netlist as the extraction names it, before its marks: Magic's comment
/// lines, a `.subckt` card of two lines, a device of each kind, the
/// parasitics, an end comment and a comment line among the cards.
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

fn named() -> Spice {
    external_spice::parse("top", NAMED, &vocabulary(), true).expect("in the grammar")
}

fn found() -> Found {
    Found {
        gds_sha256: "ab12".to_string(),
        naming_problem: Some("first\nsecond".to_string()),
        points: vec![("X0".to_string(), -140, 3940)],
        estimated_squares: Some((1, 1, 0.0602106)),
        own_fill: (3, 1),
    }
}

/// The text as the extraction wrote it before the message: the marks,
/// each its own line, then the netlist's text.
fn written(spice: &Spice, found: &Found) -> String {
    let (estimated, total, ohms) = found.estimated_squares.expect("set");
    format!(
        "{}{}{}{}{}{}",
        marks::extracted_from_line(&found.gds_sha256),
        marks::unnamed_lines(found.naming_problem.as_deref().unwrap_or_default()),
        (found.points.iter())
            .map(|(name, x, y)| marks::device_line(name, *x, *y))
            .collect::<String>(),
        marks::estimated_squares_line(estimated, total, ohms),
        marks::own_fill_line(found.own_fill.0, found.own_fill.1),
        spice.text()
    )
}

#[test]
fn the_text_of_the_message_is_the_netlist_after_its_marks_byte_for_byte() {
    let spice = named();
    let message = message(&spice, &found(), None).expect("held");
    let text = text(&message).expect("written");
    assert_eq!(text, written(&spice, &found()));
    // And parsed again, the text is the message's netlist, lines and all.
    let parsed = external_spice::parse("top", &text, &vocabulary(), true).expect("parsed");
    assert_eq!(super::spice(&message).expect("written"), parsed);
}

#[test]
fn the_message_types_each_card_and_keeps_the_text_s_frame() {
    let message = message(&named(), &found(), None).expect("held");
    assert_eq!(message.subcircuit, "top");
    assert_eq!(message.ports, ["vss", "b", "a", "y"]);
    let frame = message.text.as_option().expect("set");
    assert_eq!(frame.widths, [3, 1]);
    assert_eq!(frame.ends, [".ends"]);
    assert_eq!(frame.tail, [""]);
    assert_eq!(
        frame.head,
        ["* NGSPICE file created from top.ext - technology: tech", ""]
    );
    let names: Vec<&str> = message.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["X0", "D0", "R0", "", "C0", "C1"]);
    let Some(card::Element::Device(device)) = &message.cards[0].element else {
        panic!("a device");
    };
    assert_eq!(device.cell, "nfet");
    assert_eq!(device.nets, ["y.t1", "a", "vss", "vss"]);
    let parameters: Vec<(&str, &str)> = (device.parameters.iter())
        .map(|p| (p.name.as_str(), p.value.as_str()))
        .collect();
    assert_eq!(
        parameters,
        [("w", "1u"), ("l", "0.28u"), ("nrd", "0.158602")]
    );
    let Some(card::Element::Device(diode)) = &message.cards[1].element else {
        panic!("a diode");
    };
    assert_eq!(
        (diode.cell.as_str(), diode.nets.as_slice()),
        ("dn", &["vss".to_string(), "y".to_string()][..])
    );
    let Some(card::Element::Resistor(resistor)) = &message.cards[2].element else {
        panic!("a resistor");
    };
    assert_eq!(
        (resistor.nets.as_slice(), resistor.value.as_str()),
        (&["y".to_string(), "y.t1".to_string()][..], "8.6086")
    );
    assert_eq!(
        message.cards[3].element,
        Some(card::Element::Comment("* a line of its own".to_string()))
    );
    let Some(card::Element::Capacitor(capacitor)) = &message.cards[5].element else {
        panic!("a capacitor");
    };
    assert_eq!(capacitor.value, "0.352936f");
    assert_eq!(message.cards[5].end_comment, " ; **FLOATING");
    assert_eq!(message.cards[4].end_comment, "");
    assert_eq!(message.naming_problem, "first\nsecond");
    assert_eq!(
        message
            .own_fill
            .as_option()
            .map(|o| (o.squares, o.stated_exclusions)),
        Some((3, 1))
    );
}

#[test]
fn the_ports_are_in_the_schematic_s_order_where_they_are_the_pins() {
    let spice = named();
    let ports = |order: &[&str]| order.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    let ordered = message(&spice, &found(), Some(&ports(&["a", "b", "y", "vss"]))).expect("held");
    assert_eq!(ordered.ports, ["a", "b", "y", "vss"]);
    // The text keeps Magic's order, whatever the ports'.
    assert_eq!(text(&ordered).expect("written"), written(&spice, &found()));
    // Ports that aren't the pins leave Magic's order.
    for other in [
        &["a", "b", "y"][..],
        &["a", "b", "y", "x"],
        &["a", "a", "b", "y"],
    ] {
        let kept = message(&spice, &found(), Some(&ports(other))).expect("held");
        assert_eq!(kept.ports, ["vss", "b", "a", "y"], "{other:?}");
    }
}

#[test]
fn marks_of_no_transistor_and_of_no_problem_are_left_out() {
    let spice = named();
    let found = Found {
        naming_problem: None,
        points: Vec::new(),
        estimated_squares: None,
        ..found()
    };
    let message = message(&spice, &found, None).expect("held");
    let lines = marks::lines(&message).expect("written");
    assert_eq!(
        lines,
        [
            "* ledare: extracted from the GDS with sha256 ab12",
            "* ledare: own fill 3 squares, 1 stated exclusions"
        ]
    );
}

#[test]
fn a_card_that_the_message_cant_hold_as_it_is_is_refused() {
    let card = |words: &[&str]| {
        Item::Card(Card {
            words: words.iter().map(|w| w.to_string()).collect(),
            line: 9,
            comment: String::new(),
        })
    };
    for (item, words) in [
        (
            card(&["R1", "a", "b"]),
            "line 9, 'R1 a b', isn't of two nodes and a value",
        ),
        (
            card(&["C1", "a", "b", "1f", "m=2"]),
            "line 9, 'C1 a b 1f m=2', isn't of two nodes and a value",
        ),
        (
            card(&["V1", "a", "b", "1"]),
            "line 9, 'V1 a b 1', isn't an R, a C, an X or a D card",
        ),
        (
            card(&["X1", "w=1", "a", "nfet"]),
            "line 9, 'X1 w=1 a nfet', has a positional word after a parameter",
        ),
        (card(&["X1"]), "line 9, 'X1', is a device without its cell"),
        (card(&[]), "line 9, '', has no words"),
    ] {
        let mut spice = named();
        spice.body.push(item);
        assert_eq!(
            message(&spice, &found(), None),
            Err(Malformed(words.to_string()))
        );
    }
}

#[test]
fn a_message_that_no_text_is_of_is_refused() {
    let held = message(&named(), &found(), None).expect("held");
    let refused = |edit: &dyn Fn(&mut Extraction), words: &str| {
        let mut message = held.clone();
        edit(&mut message);
        assert_eq!(text(&message), Err(Malformed(words.to_string())));
    };
    refused(
        &|m| m.cards[2].name = "C9".to_string(),
        "card 'C9': is a parasitic, which an R card names",
    );
    refused(
        &|m| m.cards[0].name = "R9".to_string(),
        "card 'R9': is a device, which an X or a D card names",
    );
    refused(
        &|m| {
            if let Some(card::Element::Resistor(r)) = &mut m.cards[2].element {
                r.nets.pop();
            }
        },
        "card 'R0': is a parasitic of other than two nets",
    );
    refused(&|m| m.cards[0].element = None, "card 'X0': has no element");
    refused(
        &|m| m.text.get_or_insert_default().widths = vec![3],
        "the .subckt card's lines of [3] pins don't hold its 4 pins",
    );
    refused(
        &|m| m.ports[0] = "z".to_string(),
        "the ports z b a y aren't the .subckt card's pins vss b a y",
    );
    refused(
        &|m| m.own_fill = MessageField::none(),
        "the extraction gives no own fill, which every extraction writes",
    );
    refused(
        &|m| m.text = MessageField::none(),
        "the extraction gives no text's frame, which every extraction writes",
    );
    refused(
        &|m| m.points[0].device = "X0\nX1".to_string(),
        "a mark of the extraction's fields holds a newline",
    );
}
