// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// The cells of the netlist below: a MOSFET's subcircuit and a diode's
/// model.
fn vocabulary() -> Vocabulary {
    let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    Vocabulary {
        subcircuits: BTreeMap::from([("nfet".to_string(), named(&["w", "l"]))]),
        models: BTreeMap::from([("dn".to_string(), named(&["area"]))]),
    }
}

/// A netlist with every mark, as the extraction writes one.
const TEXT: &str = "* ledare: extracted from the GDS with sha256 ab12
* ledare: not named as the schematic: first
* ledare: not named as the schematic: second
* ledare: device X0 at -140 3940
* ledare: estimated squares 1 of 1, at most 0.0602106 ohms a terminal
* ledare: own fill 3 squares, 1 stated exclusions
* NGSPICE file created from top.ext - technology: tech

.subckt top vss b a
+ y
X0 y.t1 a vss vss nfet w=1u l=0.28u
D0 vss y dn area=0.44p
R0 y y.t1 8.6086
* a line of its own
C0 a y 0.0876643f
C1 y.t1 vss 0.352936f ; **FLOATING
.ends
";

/// The message of a text is the one whose text is that text, byte for
/// byte: its marks its fields, and the rest its netlist.
#[test]
fn the_message_of_a_text_writes_the_text() {
    let message = extraction(TEXT, &vocabulary(), None).expect("held");
    assert_eq!(message.gds_sha256, "ab12");
    assert_eq!(message.naming_problem, "first\nsecond");
    assert_eq!(message.points.len(), 1);
    assert_eq!(message.subcircuit, "top");
    assert_eq!(message.ports, ["vss", "b", "a", "y"]);
    assert_eq!(extraction_cards::text(&message).expect("written"), TEXT);
}

/// Ports in the schematic's order, where they are the pins; and a text of
/// no marks, of no GDS's hash and its own fill none.
#[test]
fn ports_and_marks_left_out() {
    let netlist = TEXT
        .lines()
        .filter(|line| !line.starts_with("* ledare: "))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    let ports: Vec<String> = ["a", "b", "y", "vss"].map(String::from).to_vec();
    let message = extraction(&netlist, &vocabulary(), Some(&ports)).expect("held");
    assert_eq!(message.ports, ports);
    assert_eq!(message.gds_sha256, "");
    assert!(message.points.is_empty());
    assert!(message.estimated_squares.is_unset());
    let own = message.own_fill.as_option().expect("written");
    assert_eq!((own.squares, own.stated_exclusions), (0, 0));
}

/// A mark of other words, and a text of no `.subckt` card or outside the
/// grammar.
#[test]
fn refusals() {
    let vocabulary = vocabulary();
    let refused = |text: &str| extraction(text, &vocabulary, None).expect_err("refused");
    assert_eq!(
        refused("* ledare: device X0 at here 5\n.subckt top a\n.ends\n"),
        "a device's mark of no x: X0 at here 5"
    );
    assert_eq!(refused("R0 a b 1\n"), "the text has no .subckt card");
    assert!(refused(".subckt top a\nX0 a pfet\n.ends\n").contains("pfet"));
}
