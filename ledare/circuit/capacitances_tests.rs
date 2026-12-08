// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `capacitances`: pair keys, typed-card and word-card capacitor
//! extraction, first-seen pair order, card-order femtofarad summation, and
//! error reporting.

use std::collections::HashSet;

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::{Card as ProtoCard, Ideal, card};
use net_names::{Card, Raised};

use super::{of_cards, of_typed_cards, pair_key, sum_capacitances, typed_capacitors};

struct WordCard(Vec<String>);

impl Card for WordCard {
    fn words(&self) -> &[String] {
        &self.0
    }
}

fn word_cards(lines: &[&str]) -> Vec<WordCard> {
    lines
        .iter()
        .map(|line| WordCard(line.split(' ').map(String::from).collect()))
        .collect()
}

fn cap_card(name: &str, nets: &[&str], value: &str) -> ProtoCard {
    ProtoCard {
        name: name.to_string(),
        element: Some(card::Element::Capacitor(Box::new(Ideal {
            nets: nets.iter().map(|n| (*n).to_string()).collect(),
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn res_card(name: &str, nets: &[&str], value: &str) -> ProtoCard {
    ProtoCard {
        name: name.to_string(),
        element: Some(card::Element::Resistor(Box::new(Ideal {
            nets: nets.iter().map(|n| (*n).to_string()).collect(),
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn nets(names: &[&str]) -> HashSet<String> {
    names.iter().map(|n| (*n).to_string()).collect()
}

#[test]
fn pair_key_is_order_independent() {
    assert_eq!(pair_key("a", "b"), ("a".to_string(), "b".to_string()));
    assert_eq!(pair_key("b", "a"), ("a".to_string(), "b".to_string()));
    assert_eq!(pair_key("a", "a"), ("a".to_string(), "a".to_string()));
}

#[test]
fn word_and_typed_cards_agree_on_order_and_summation() {
    let known = nets(&["a", "b"]);
    let words = word_cards(&[
        "R1 a a.n1 10",
        "C1 a b 1f",
        "C2 b.n3 a 2f",
        "C3 a a.n1 0.5f",
        "C4 a 0 1e-1p",
    ]);
    let typed = Cards {
        cards: vec![
            res_card("R1", &["a", "a.n1"], "10"),
            cap_card("C1", &["a", "b"], "1f"),
            cap_card("C2", &["b.n3", "a"], "2f"),
            cap_card("C3", &["a", "a.n1"], "0.5f"),
            cap_card("C4", &["a", "0"], "1e-1p"),
        ],
        ..Default::default()
    };
    let expected = vec![
        (pair_key("a", "b"), (1.0 + 2.0) * 1e-15),
        (pair_key("a", "a"), 0.5 * 1e-15),
        (pair_key("0", "a"), 100.0 * 1e-15),
    ];
    assert_eq!(of_cards(&words, &known).unwrap(), expected);
    assert_eq!(of_typed_cards(&typed, &known).unwrap(), expected);
}

#[test]
fn femtofarads_sum_in_card_order_starting_from_positive_zero() {
    let known = nets(&["a", "b"]);
    // 1e16 + 1 rounds to 1e16 twice, whereas 1 + 1 + 1e16 is 1e16 + 2.
    let big_first_words = word_cards(&["C1 a b 1e+16f", "C2 a b 1f", "C3 a b 1f"]);
    let big_first_typed = Cards {
        cards: vec![
            cap_card("C1", &["a", "b"], "1e+16f"),
            cap_card("C2", &["a", "b"], "1f"),
            cap_card("C3", &["a", "b"], "1f"),
        ],
        ..Default::default()
    };
    let from_words = of_cards(&big_first_words, &known).unwrap();
    let from_typed = of_typed_cards(&big_first_typed, &known).unwrap();
    assert_eq!(from_words[0].1.to_bits(), 0x4024000000000000);
    assert_eq!(from_typed[0].1.to_bits(), 0x4024000000000000);

    // 0.0 + (-0.0) normalizes to +0.0, matching Python's `totals.get(pair, 0.0) + value`.
    let summed = sum_capacitances(vec![("a".to_string(), "b".to_string(), -0.0)], &known);
    assert_eq!(summed[0].1.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn typed_capacitors_refuses_bad_node_counts_and_values() {
    let one_node = Cards {
        cards: vec![cap_card("C1", &["a"], "1f")],
        ..Default::default()
    };
    assert_eq!(
        typed_capacitors(&one_node).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );

    let three_nodes = Cards {
        cards: vec![cap_card("C1", &["a", "b", "c"], "1f")],
        ..Default::default()
    };
    assert_eq!(
        typed_capacitors(&three_nodes).unwrap_err(),
        Raised::new("ValueError", "too many values to unpack (expected 2)")
    );

    let bad_value = Cards {
        cards: vec![cap_card("C1", &["a", "b"], "not_a_number")],
        ..Default::default()
    };
    let err = typed_capacitors(&bad_value).unwrap_err();
    assert_eq!(err.class, magic_netlist::SPICE_ERROR);
}
