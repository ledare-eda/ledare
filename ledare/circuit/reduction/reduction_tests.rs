// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_cards_testing::cards;

use super::*;

#[test]
fn identity_includes_nodes_without_resistors_and_is_exact() {
    let original = cards("X1 a b fet w=2u\nC1 a b 2.00f\nC2 b a 0.1p\nR1 c b 12");
    for policy in [
        Policy::Identity,
        Policy::Threshold(10.0),
        Policy::Bounded(10.0),
    ] {
        let out = reduce(&original, &["open".into()], policy).unwrap();
        assert_eq!(out.cards, original);
        assert_eq!(out.representatives.len(), 4);
        for name in ["a", "b", "c", "open"] {
            assert_eq!(out.representatives[name], name);
        }
    }
}

#[test]
fn two_small_resistors_can_make_a_long_path() {
    let original = cards("R1 drq drq.t0 9.67663\nR2 drq.t1 drq 8.51819\nX1 drq.t0 drq.t1 fet");
    let threshold = reduce(&original, &[], Policy::Threshold(10.0)).unwrap();
    assert_eq!(threshold.cards, cards("X1 drq drq fet"));
    let bounded = reduce(&original, &[], Policy::Bounded(10.0)).unwrap();
    assert_eq!(
        bounded.cards,
        cards("R1 drq drq.t0 9.67663\nX1 drq.t0 drq fet")
    );
    assert_eq!(bounded.representatives["drq.t1"], "drq");
}

#[test]
fn budget_includes_both_trees_and_counts_a_cycle_only_once() {
    let original = cards("R1 a b 2\nR2 b c 2\nR3 a c 3\nR4 c d 4\nR5 d e 2\nX1 a e fet");
    let out = reduce(&original, &[], Policy::Bounded(10.0)).unwrap();
    assert_eq!(out.cards, cards("X1 a a fet"));
    let out = reduce(&original, &[], Policy::Bounded(9.0)).unwrap();
    assert_eq!(out.cards, cards("R4 a d 4\nX1 a d fet"));
}

#[test]
fn distinct_ports_survive_an_indirect_short_and_ties_are_stable() {
    for netlist in ["R1 z b 1\nR2 b a 1", "R2 a b 1\nR1 b z 1"] {
        for policy in [Policy::Threshold(5.0), Policy::Bounded(5.0)] {
            let out = reduce(&cards(netlist), &["z".into(), "a".into()], policy).unwrap();
            assert_eq!(out.representatives["b"], "a");
            assert_eq!(out.representatives["z"], "z");
            assert_eq!(out.cards.cards.len(), 1);
            assert_eq!(out.cards.cards[0].name, "R1");
        }
    }
}

#[test]
fn keep_devices_and_sum_coupling_across_both_contracted_ends() {
    let input = cards(
        "R1 a z 1\nR2 a c 1\nR3 b y 1\nC1 c b 0.1p\nC2 y a 2f\nC3 a z 1p\nC4 c w 0.2f\nD1 a z diode\nX1 c y a z fet w=2u l=1u\nR4 z c 12\nR5 c b 50",
    );
    let out = reduce(&input, &["z".into(), "y".into()], Policy::Bounded(2.0)).unwrap();
    let mut expected =
        cards("C1 z y 102f\nC4 z w 0.2f\nD1 z z diode\nX1 z y z z fet w=2u l=1u\nR5 z y 50");
    let value = circuit_cards::value(&out.cards.cards[0]).unwrap();
    assert!((circuit_cards::number(value, -15).unwrap() - 102.0).abs() < 1e-12);
    if let Some(Element::Capacitor(c)) = &mut expected.cards[0].element {
        c.value = value.to_owned();
    }
    assert_eq!(out.cards, expected);
    assert_eq!(out.representatives["c"], "z");
    assert_eq!(out.representatives["b"], "y");
}

#[test]
fn invalid_limits_and_bad_cards_are_refused() {
    for limit in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(reduce(&cards(""), &[], Policy::Bounded(limit)).is_err());
    }
    for line in ["R1 a b 0", "R1 a b -2", "C1 a b wrong"] {
        assert!(reduce(&cards(line), &[], Policy::Threshold(10.0)).is_err());
    }
    let mut bad = cards("R1 a b 1");
    if let Some(Element::Resistor(rc)) = &mut bad.cards[0].element {
        rc.nets.clear();
    }
    assert!(reduce(&bad, &[], Policy::Identity).is_err());
    bad.cards[0].element = None;
    assert!(reduce(&bad, &[], Policy::Identity).is_err());
}
