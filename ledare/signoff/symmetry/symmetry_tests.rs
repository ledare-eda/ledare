// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The capacitances held to what parasitics.py gives of the same inputs, of
//! the readings' cards. The cards' parts, the names and `number` are the
//! crate `net_names`'s, tested there (ledare/circuit/net_names_tests.rs).

use std::collections::{BTreeSet, HashSet};

use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use crate::Raised;
use crate::cards::cards;
use crate::parasitics::capacitances;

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

fn set(nets: &[&str]) -> HashSet<String> {
    nets.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_capacitances_are_parasitics_py_s() {
    let read = netlist(&[
        "C1 a b 1f",
        "C2 b.n3 a 2f",
        "C3 a a.n1 0.5f",
        "C4 a 0 1e-1p",
        "Cx a b",
    ]);
    let found = capacitances(&cards(&read)[..4], &set(&["a", "b"])).unwrap();
    let pair = |nets: &[&str]| {
        nets.iter()
            .map(|n| n.to_string())
            .collect::<BTreeSet<String>>()
    };
    assert_eq!(
        found,
        vec![
            (pair(&["a", "b"]), (1.0 + 2.0) * 1e-15),
            (pair(&["a"]), 0.5 * 1e-15),
            (pair(&["0", "a"]), 100.0 * 1e-15),
        ]
    );
    // A pair's femtofarads summed in the cards' order, as parasitics.py
    // sums them: 1e16 + 1 rounds to 1e16, twice, where 1 + 1 + 1e16 is
    // 1e16 + 2.
    let ordered = netlist(&["C1 a b 1e+16f", "C2 a b 1f", "C3 a b 1f"]);
    let summed = capacitances(&cards(&ordered), &set(&["a", "b"])).unwrap();
    assert_eq!(summed[0].1.to_bits(), 0x4024000000000000);
    // A capacitor of one node, as Python's `a, b = card.nodes` refused it.
    assert_eq!(
        capacitances(&cards(&read)[4..], &set(&[])).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
}
