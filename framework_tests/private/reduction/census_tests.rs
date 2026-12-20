// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_cards_testing::cards;
use rc_reduction::{Policy, Reduced};

use super::{Counts, census, check, counts};

/// A chain of four 4 ohm wires from port `a` to a transistor's gate, `g`,
/// through `m1`, `m2` and `m3`, with capacitance to `vss`, and ports `b`
/// and `d` 1 ohm apart, which no reduction may join.
const CHAIN: &str = "\
X0 d g vss vss nfet W=1 L=1
R1 a m1 4
R2 m1 m2 4
R3 m2 m3 4
R4 m3 g 4
R6 b d 1
C1 m1 vss 1f
C2 m2 vss 2f
C3 m1 m2 3f
C4 m3 vss 1f
C5 g vss 1f
";

fn ports() -> Vec<String> {
    ["a", "b", "d", "vss"].map(str::to_string).to_vec()
}

#[test]
fn counts_nodes_terminals_and_passives() {
    assert_eq!(
        counts(&cards(CHAIN), &ports()),
        Counts {
            nodes: 8,
            terminals: 5,
            resistors: 5,
            capacitors: 5,
        }
    );
}

#[test]
fn every_policy_keeps_the_invariants() {
    let (rows, broken) = census(&cards(CHAIN), &ports()).expect("a census");
    assert_eq!(broken, Vec::<String>::new());
    // The threshold joins the whole chain, 16 ohms, to `a`, and the gate
    // with it. The bound joins a, m1 and m2 (8 ohms) and m3 and g apart.
    let merged: Vec<usize> = rows.iter().map(|row| row.merged_terminals).collect();
    assert_eq!(merged, [0, 1, 0]);
    let ohms: Vec<f64> = rows.iter().map(|row| row.tree_ohms).collect();
    assert_eq!(ohms, [0.0, 16.0, 8.0]);
    let passives: Vec<(usize, usize)> = (rows.iter())
        .map(|row| (row.counts.resistors, row.counts.capacitors))
        .collect();
    assert_eq!(passives, [(5, 5), (1, 1), (2, 2)]);
}

#[test]
fn breaks_are_found() {
    let input = cards(CHAIN);
    let ports = ports();
    let policy = Policy::Threshold(10.0);
    let reduced = rc_reduction::reduce(&input, &ports, policy).expect("reduced");
    // Joining two ports and m1 to a node that isn't its own representative,
    // and dropping the resistor between the ports and the group's
    // capacitance to vss.
    let mut representatives = reduced.representatives.clone();
    representatives.insert("b".to_string(), "a".to_string());
    representatives.insert("m1".to_string(), "m2".to_string());
    let mut kept = reduced.cards.clone();
    kept.cards
        .retain(|card| card.name != "R6" && !card.name.starts_with('C'));
    let tampered = Reduced {
        cards: kept,
        representatives,
    };
    let (_, broken) = check("threshold", &input, &ports, policy, &tampered).expect("checked");
    let names: Vec<&str> = (broken.iter())
        .map(|line| line.split(':').next().unwrap_or_default())
        .collect();
    for name in ["fixed", "ports", "joined", "resistors", "capacitance", "dc"] {
        assert!(names.contains(&name), "{name} not in {broken:?}");
    }
}

#[test]
fn rejects_wrong_partitions_and_missing_devices_or_nodes() {
    let input = cards(CHAIN);
    let ports = ports();
    let threshold = Policy::Threshold(10.0);
    let bounded = Policy::Bounded(10.0);
    let mut joined = rc_reduction::reduce(&input, &ports, threshold).unwrap();
    let split = rc_reduction::reduce(&input, &ports, bounded).unwrap();
    let catches = |policy, result: &Reduced, name: &str| {
        let (_, broken) = check("trial", &input, &ports, policy, result).unwrap();
        assert!(
            broken.iter().any(|line| line.starts_with(name)),
            "{broken:?}"
        );
    };
    catches(bounded, &joined, "bound:");
    catches(threshold, &split, "maximal:");
    joined.cards.cards.remove(0);
    catches(threshold, &joined, "devices:");
    catches(Policy::Identity, &joined, "cards:");
    joined.representatives.remove("m1");
    catches(threshold, &joined, "keys:");
}
