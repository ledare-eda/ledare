// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashMap, HashSet};

use magic_netlist::{Spice, Vocabulary};
use net_names::Card;

use super::{Centered, MAX_CENTER_NODES, MAX_TIE_SET, center};
use crate::{floating, named};

fn parsed(text: &str) -> Spice {
    let cells = Vocabulary {
        subcircuits: [(
            "nfet".to_string(),
            ["w", "l"].iter().map(|n| n.to_string()).collect(),
        )]
        .into(),
        ..Default::default()
    };
    magic_netlist::parse_extracted("m", text, &cells).expect("parsed")
}

fn kept(names: &[&str]) -> HashSet<String> {
    names.iter().map(|s| (*s).to_string()).collect()
}

/// Sums capacitance between each unordered pair of base nets (stripping trailing
/// `.<letter><digits>`).
fn net_pair_caps(spice: &Spice) -> BTreeMap<(String, String), f64> {
    let base = |n: &str| net_names::net(n, &HashSet::new()).to_string();
    let mut totals: BTreeMap<(String, String), f64> = BTreeMap::new();
    for card in spice.cards() {
        if Card::kind(card).expect("kind") != 'C' {
            continue;
        }
        let [a, b] = net_names::two(&Card::nodes(card)).expect("two nodes");
        let farads = net_names::number(Card::value(card).expect("value"), 0).expect("num");
        let pair = floating::pair(&base(a), &base(b));
        *totals.entry(pair).or_insert(0.0) += farads;
    }
    totals
}

/// Returns the map of `(a, b) -> farads` for every capacitor card in `spice`.
fn node_pair_caps(spice: &Spice) -> BTreeMap<(String, String), f64> {
    let mut totals: BTreeMap<(String, String), f64> = BTreeMap::new();
    for card in spice.cards() {
        if Card::kind(card).expect("kind") != 'C' {
            continue;
        }
        let [a, b] = net_names::two(&Card::nodes(card)).expect("two nodes");
        let farads = net_names::number(Card::value(card).expect("value"), 0).expect("num");
        *totals.entry(floating::pair(a, b)).or_insert(0.0) += farads;
    }
    totals
}

#[test]
fn odd_symmetric_portless_tail_moves_coupling_to_unique_centre_insensitive_to_taps() {
    // Symmetric odd tail: differential pair on tail.t0 and tail.t1, tail
    // transistor on the centre node tail.n0:
    //   tail.t0 --10-- tail.n0 --10-- tail.t1
    // Magic lumps clk coupling on the left end tail.t0. Varying resistor
    // perturbations and asymmetric substrate-tap capacitances (tap=0 vs tap=1)
    // leaves the unique centre on tail.n0.
    for (r_left, r_right, tap_c_left, tap_c_right) in [
        (10.0, 10.0, 0.5, 0.5),
        (10.0, 10.1, 0.4, 0.6),
        (10.1, 9.9, 0.8, 0.2),
    ] {
        let text = format!(
            ".subckt m inp inn clk vss\n\
             X0 inp clk tail.t0 vss nfet w=1u l=1u\n\
             X1 inn clk tail.t1 vss nfet w=1u l=1u\n\
             X2 tail.n0 clk vss vss nfet w=1u l=1u\n\
             R0 tail.t0 tail.n0 {r_left}\n\
             R1 tail.n0 tail.t1 {r_right}\n\
             C0 tail.t0 clk 20f\n\
             C1 tail.t0 vss {tap_c_left}f\n\
             C2 tail.n0 vss 0.5f\n\
             C3 tail.t1 vss {tap_c_right}f\n\
             .ends\n"
        );
        let before = parsed(&text);
        let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
        assert_eq!(
            stats,
            Centered {
                moved: 1,
                skipped_large: 0,
                tie_broken: 0,
                skipped_ties: 0,
            }
        );
        let caps = node_pair_caps(&after);
        assert!(
            !caps.contains_key(&floating::pair("tail.t0", "clk")),
            "coupling should move off tail.t0"
        );
        assert!(
            (caps[&floating::pair("tail.n0", "clk")] - 20e-15).abs() < 1e-24,
            "all 20 fF should land on unique centre tail.n0"
        );
        // Substrate caps stay untouched.
        assert!((caps[&floating::pair("tail.t0", "vss")] - tap_c_left * 1e-15).abs() < 1e-24);
        assert!((caps[&floating::pair("tail.t1", "vss")] - tap_c_right * 1e-15).abs() < 1e-24);
    }
}

#[test]
fn even_symmetric_portless_tail_splits_equally_across_near_tied_centres_under_perturbation() {
    // Even symmetric tail: differential pair on tail.t0 and tail.t1, two-finger
    // tail transistor on the centre pair tail.n0 and tail.n1 joined by a short
    // bridge:
    //   tail.t0 --20-- tail.n0 --0.1-- tail.n1 --20-- tail.t1
    // Under exact symmetry and +/-1 % resistor perturbations, tail.n0 and
    // tail.n1 remain tied within 0.1 % of the minimum weighted resistance, so
    // coupling splits 50/50 instead of flipping discontinuously.
    for (r_left, r_right) in [(20.0, 20.0), (19.8, 20.2), (20.2, 19.8)] {
        let text = format!(
            ".subckt m inp inn clk vss\n\
             X0 inp clk tail.t0 vss nfet w=1u l=1u\n\
             X1 inn clk tail.t1 vss nfet w=1u l=1u\n\
             X2 tail.n0 clk vss vss nfet w=1u l=1u\n\
             X3 tail.n1 clk vss vss nfet w=1u l=1u\n\
             R0 tail.t0 tail.n0 {r_left}\n\
             R1 tail.n0 tail.n1 0.1\n\
             R2 tail.n1 tail.t1 {r_right}\n\
             C0 tail.t0 clk 12f\n\
             C1 tail.t0 vss 0.5f\n\
             C2 tail.t1 vss 0.5f\n\
             .ends\n"
        );
        let before = parsed(&text);
        let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
        assert_eq!(
            stats,
            Centered {
                moved: 1,
                skipped_large: 0,
                tie_broken: 0,
                skipped_ties: 0,
            }
        );
        let caps = node_pair_caps(&after);
        assert!(!caps.contains_key(&floating::pair("tail.t0", "clk")));
        assert!((caps[&floating::pair("tail.n0", "clk")] - 6e-15).abs() < 1e-23);
        assert!((caps[&floating::pair("tail.n1", "clk")] - 6e-15).abs() < 1e-23);
    }
}

#[test]
fn floating_fill_over_symmetric_portless_net_becomes_symmetric_after_elimination() {
    // Floating fill square `fill0` couples to `tail` (lumped by Magic onto
    // `tail.t0`) and to `vss` and `clk`. Running `center` before
    // `floating::eliminate` puts the Schur-complement substrate and clk
    // couplings onto `tail.n0`, leaving `tail.t0` and `tail.t1` symmetric.
    let before = parsed(
        ".subckt m inp inn clk vss\n\
         X0 inp clk tail.t0 vss nfet w=1u l=1u\n\
         X1 inn clk tail.t1 vss nfet w=1u l=1u\n\
         X2 tail.n0 clk vss vss nfet w=1u l=1u\n\
         R0 tail.t0 tail.n0 10\n\
         R1 tail.n0 tail.t1 10\n\
         C0 tail.t0 fill0 4f\n\
         C1 fill0 vss 4f\n\
         C2 fill0 clk 2f\n\
         C3 tail.t0 vss 1f\n\
         C4 tail.t1 vss 1f\n\
         .ends\n",
    );
    let subs = kept(&["vss"]);
    let (centered, _) = center(&before, &subs).expect("centered");
    let (after, taken) = floating::eliminate(&centered, &subs).expect("eliminated");
    assert_eq!(taken.nodes, 1);

    let caps = node_pair_caps(&after);
    // Symmetric substrate caps on left and right terminals remain equal.
    assert!(
        (caps[&floating::pair("tail.t0", "vss")] - caps[&floating::pair("tail.t1", "vss")]).abs()
            < 1e-24
    );
    // Eliminated fill adds 4*4/10 = 1.6 fF to (tail.n0, vss) and 4*2/10 = 0.8 fF to (tail.n0, clk).
    assert!((caps[&floating::pair("tail.n0", "vss")] - 1.6e-15).abs() < 1e-23);
    assert!((caps[&floating::pair("tail.n0", "clk")] - 0.8e-15).abs() < 1e-23);
    assert!(!caps.contains_key(&floating::pair("tail.t0", "clk")));
    assert!(!caps.contains_key(&floating::pair("tail.t1", "clk")));
}

#[test]
fn capacitance_conserved_to_printed_precision_across_single_and_mutual_splits() {
    // Two port-less even-symmetric nets `a` (2-way tie) and `b` (2-way tie)
    // coupled to each other, to a ported net `clk`, and to `vss`, plus a 3-way
    // symmetric net `c` whose 1 fF coupling splits into three identical
    // `0.333333333f` cards (conserved to the 9-digit printed precision without
    // breaking symmetry across branches).
    let before = parsed(
        ".subckt m clk vss\n\
         X0 clk vss a.t0 vss nfet w=1u l=1u\n\
         X1 clk vss a.t1 vss nfet w=1u l=1u\n\
         X2 a.n0 clk vss vss nfet w=1u l=1u\n\
         X3 a.n1 clk vss vss nfet w=1u l=1u\n\
         X4 clk vss b.t0 vss nfet w=1u l=1u\n\
         X5 clk vss b.t1 vss nfet w=1u l=1u\n\
         X6 b.n0 clk vss vss nfet w=1u l=1u\n\
         X7 b.n1 clk vss vss nfet w=1u l=1u\n\
         X8 clk vss c.n0 vss nfet w=1u l=1u\n\
         X9 clk vss c.n1 vss nfet w=1u l=1u\n\
         X10 clk vss c.n2 vss nfet w=1u l=1u\n\
         R0 a.t0 a.n0 20\n\
         R1 a.n0 a.n1 0.05\n\
         R2 a.n1 a.t1 20\n\
         R3 b.t0 b.n0 30\n\
         R4 b.n0 b.n1 0.05\n\
         R5 b.n1 b.t1 30\n\
         R6 c.n0 c.n1 10\n\
         R7 c.n1 c.n2 10\n\
         R8 c.n2 c.n0 10\n\
         C0 a.t0 b.t0 7.3f\n\
         C1 a.t0 clk 11.2f\n\
         C2 b.t0 clk 5.5f\n\
         C3 c.n0 clk 1f\n\
         C4 a.t0 vss 1.25f\n\
         C5 a.t1 vss 1.25f\n\
         C6 b.t0 vss 0.75f\n\
         C7 b.t1 vss 0.75f\n\
         .ends\n",
    );
    let before_totals = net_pair_caps(&before);
    let (after, _) = center(&before, &kept(&["vss"])).expect("centered");
    let after_totals = net_pair_caps(&after);

    assert_eq!(before_totals.len(), after_totals.len());
    for (pair, &orig) in &before_totals {
        let got = after_totals[pair];
        assert!(
            (got - orig).abs() <= orig * 1e-8 + 1e-24,
            "pair {pair:?}: before={orig} after={got}"
        );
    }

    // Mutual coupling between 2-way `a` and 2-way `b` splits into 4 equal quarters.
    let node_caps = node_pair_caps(&after);
    for u in ["a.n0", "a.n1"] {
        for v in ["b.n0", "b.n1"] {
            assert!(
                (node_caps[&floating::pair(u, v)] - 7.3e-15 / 4.0).abs() < 1e-22,
                "expected quarter of 7.3 fF on ({u}, {v})"
            );
        }
    }

    // 3-way 1 fF split emits three identical `0.333333333f` cards.
    let c_words: Vec<&str> = after
        .cards()
        .filter(|card| Card::kind(card).expect("kind") == 'C')
        .filter(|card| {
            let [u, v] = net_names::two(&Card::nodes(card)).expect("two");
            (u.starts_with("c.") && v == "clk") || (v.starts_with("c.") && u == "clk")
        })
        .map(|card| Card::value(card).expect("val"))
        .collect();
    assert_eq!(c_words, vec!["0.333333333f"; 3]);
}

#[test]
fn no_op_when_coupling_is_already_spread_across_multiple_subnodes() {
    let before = parsed(
        ".subckt m inp inn clk vss\n\
         X0 inp clk tail.t0 vss nfet w=1u l=1u\n\
         X1 inn clk tail.t1 vss nfet w=1u l=1u\n\
         R0 tail.t0 tail.n0 10\n\
         R1 tail.n0 tail.t1 10\n\
         C0 tail.t0 clk 5f\n\
         C1 tail.t1 clk 5f\n\
         C2 tail.t0 vss 1f\n\
         C3 tail.t1 vss 1f\n\
         .ends\n",
    );
    let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
    assert_eq!(after, before);
    assert_eq!(stats, Centered::default());
}

#[test]
fn ported_nets_stay_untouched() {
    // `clk` is a port with multiple subnodes; its coupling must stay lumped.
    let before = parsed(
        ".subckt m clk out vss\n\
         X0 out clk.t0 vss vss nfet w=1u l=1u\n\
         X1 out clk.t1 vss vss nfet w=1u l=1u\n\
         R0 clk clk.t0 10\n\
         R1 clk.t0 clk.n0 10\n\
         R2 clk.n0 clk.t1 10\n\
         C0 clk.t0 out 15f\n\
         C1 clk.t0 vss 1f\n\
         C2 clk.t1 vss 1f\n\
         .ends\n",
    );
    let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
    assert_eq!(after, before);
    assert_eq!(stats, Centered::default());
}

#[test]
fn named_nets_is_deterministic_on_tied_medians_regardless_of_card_order() {
    // Even-symmetric net `a` whose two tied medians `a.n0` and `a.n1` have
    // identical total capacitance built from multiple cards in reversed orders
    // (which can differ by 1 ULP in IEEE 754 summation). Both orders must name
    // the same node `tail`.
    let ext = "node \"a\" 0 0 10 20 m1\nnode \"clk\" 0 0 30 40 m1\nsubstrate \"vss\" 0 0 0 0 sub\n";
    let named_ext =
        "node \"tail\" 0 0 10 20 m1\nnode \"clk\" 0 0 30 40 m1\nsubstrate \"vss\" 0 0 0 0 sub\n";

    let netlist_a = parsed(
        ".subckt m clk vss\n\
         X0 clk vss a.t0 vss nfet w=1u l=1u\n\
         X1 clk vss a.t1 vss nfet w=1u l=1u\n\
         R0 a.t0 a.n0 20\n\
         R1 a.n0 a.n1 0.05\n\
         R2 a.n1 a.t1 20\n\
         C0 a.n0 clk 0.1f\n\
         C1 a.n0 vss 0.2f\n\
         C2 a.n0 vss 0.3f\n\
         C3 a.n1 vss 0.3f\n\
         C4 a.n1 vss 0.2f\n\
         C5 a.n1 clk 0.1f\n\
         .ends\n",
    );
    let netlist_b = parsed(
        ".subckt m clk vss\n\
         X0 clk vss a.t0 vss nfet w=1u l=1u\n\
         X1 clk vss a.t1 vss nfet w=1u l=1u\n\
         R0 a.t0 a.n0 20\n\
         R1 a.n0 a.n1 0.05\n\
         R2 a.n1 a.t1 20\n\
         C0 a.n0 vss 0.3f\n\
         C1 a.n0 clk 0.1f\n\
         C2 a.n0 vss 0.2f\n\
         C3 a.n1 clk 0.1f\n\
         C4 a.n1 vss 0.2f\n\
         C5 a.n1 vss 0.3f\n\
         .ends\n",
    );

    let probe_of = |s: &Spice| -> HashMap<String, String> {
        // Check which resistor endpoint was renamed to bare `tail`.
        let mut res_nodes = HashMap::new();
        for card in s.cards() {
            if Card::kind(card).expect("kind") == 'R' {
                let [u, v] = net_names::two(&Card::nodes(card)).expect("two");
                res_nodes.insert(
                    Card::name(card).expect("name").to_string(),
                    format!("{u}-{v}"),
                );
            }
        }
        res_nodes
    };

    let renamed_a = named::named_nets(&netlist_a, ext, named_ext).expect("named a");
    let renamed_b = named::named_nets(&netlist_b, ext, named_ext).expect("named b");
    assert_eq!(probe_of(&renamed_a), probe_of(&renamed_b));
    // Deterministically picks the lexicographically larger tied node (`a.n1` -> `tail`).
    assert_eq!(probe_of(&renamed_a)["R1"], "tail.n0-tail");
}

#[test]
fn two_node_symmetric_net_splits_coupling_equally() {
    let before = parsed(
        ".subckt m clk vss\n\
         X0 clk vss n.t0 vss nfet w=1u l=1u\n\
         X1 clk vss n.t1 vss nfet w=1u l=1u\n\
         R0 n.t0 n.t1 12\n\
         C0 n.t0 clk 10f\n\
         .ends\n",
    );
    let (after, _) = center(&before, &kept(&["vss"])).expect("centered");
    let caps = node_pair_caps(&after);
    assert!((caps[&floating::pair("n.t0", "clk")] - 5e-15).abs() < 1e-23);
    assert!((caps[&floating::pair("n.t1", "clk")] - 5e-15).abs() < 1e-23);
}

#[test]
fn portless_net_without_device_terminals_falls_back_to_substrate_capacitance_weights() {
    let before = parsed(
        ".subckt m clk vss\n\
         R0 s.n0 s.n1 10\n\
         R1 s.n1 s.n2 10\n\
         C0 s.n0 clk 6f\n\
         C1 s.n0 vss 1f\n\
         C2 s.n1 vss 4f\n\
         C3 s.n2 vss 1f\n\
         .ends\n",
    );
    let (after, _) = center(&before, &kept(&["vss"])).expect("centered");
    let caps = node_pair_caps(&after);
    assert!(!caps.contains_key(&floating::pair("s.n0", "clk")));
    assert!((caps[&floating::pair("s.n1", "clk")] - 6e-15).abs() < 1e-23);
}

#[test]
fn net_above_max_center_nodes_is_skipped_and_counted_symmetrically() {
    // Two mirrored port-less chains each exceeding `MAX_CENTER_NODES` skip the
    // dense solve cleanly, stay untouched as Magic lumped them, and increment
    // `skipped_large` symmetrically.
    let n = MAX_CENTER_NODES + 5;
    let mut lines = vec![".subckt m clk vss".to_string()];
    let mut r_id = 0usize;
    let mut x_id = 0usize;
    for (c_id, net) in ["a", "b"].into_iter().enumerate() {
        lines.push(format!("X{x_id} clk vss {net}.n0 vss nfet w=1u l=1u"));
        x_id += 1;
        lines.push(format!(
            "X{x_id} clk vss {net}.n{} vss nfet w=1u l=1u",
            n - 1
        ));
        x_id += 1;
        for i in 0..(n - 1) {
            lines.push(format!("R{r_id} {net}.n{i} {net}.n{} 1", i + 1));
            r_id += 1;
        }
        lines.push(format!("C{c_id} {net}.n0 clk 10f"));
    }
    lines.push(".ends".to_string());
    let before = parsed(&lines.join("\n"));
    let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
    assert_eq!(after, before);
    assert_eq!(
        stats,
        Centered {
            moved: 0,
            skipped_large: 2,
            tie_broken: 0,
            skipped_ties: 0,
        }
    );
}

#[test]
fn second_best_node_between_0p1_and_1_percent_gets_single_attachment() {
    // Symmetric odd bus with an inner pair flanking the unique centre:
    //   tail.t0 --100-- tail.n0 --r_in-- tail.n1 --r_in-- tail.n2 --100-- tail.t1
    // Equal terminal weights on `t0`, `n1`, and `t1` give
    //   cost(n1) = (200 + 2 * r_in) / 3
    //   cost(n0) = cost(n2) = (200 + 3 * r_in) / 3,
    // so the relative gap is `r_in / (200 + 2 * r_in)`.
    // - At `r_in = 0.5 Ω`, the gap is `+0.249 %` (between 0.1 % and 1 %):
    //   `REL_TOL = 0.1 %` must keep a single attachment on `tail.n1` rather
    //   than splitting across `n0`/`n1`/`n2`.
    // - At `r_in = 0.1 Ω`, the gap is `+0.050 %` (within 0.1 %, as on
    //   `fd_ota` `sky130A`'s `na`/`nb` at `+0.053 %`): all three still split
    //   equally so mirrored nets stay symmetric.
    let netlist = |r_in: f64| {
        parsed(&format!(
            ".subckt m inp inn clk vss\n\
             X0 inp clk tail.t0 vss nfet w=1u l=1u\n\
             X1 inn clk tail.t1 vss nfet w=1u l=1u\n\
             X2 tail.n1 clk vss vss nfet w=1u l=1u\n\
             R0 tail.t0 tail.n0 100\n\
             R1 tail.n0 tail.n1 {r_in}\n\
             R2 tail.n1 tail.n2 {r_in}\n\
             R3 tail.n2 tail.t1 100\n\
             C0 tail.t0 clk 12f\n\
             C1 tail.t0 vss 0.5f\n\
             C2 tail.t1 vss 0.5f\n\
             .ends\n"
        ))
    };

    // +0.249 %: strictly above 0.1 %, strictly below 1 % -> single attachment.
    let (single, stats) = center(&netlist(0.5), &kept(&["vss"])).expect("centered single");
    assert_eq!(
        stats,
        Centered {
            moved: 1,
            skipped_large: 0,
            tie_broken: 0,
            skipped_ties: 0,
        }
    );
    let single_caps = node_pair_caps(&single);
    assert!(!single_caps.contains_key(&floating::pair("tail.t0", "clk")));
    assert!(!single_caps.contains_key(&floating::pair("tail.n0", "clk")));
    assert!(!single_caps.contains_key(&floating::pair("tail.n2", "clk")));
    assert!(
        (single_caps[&floating::pair("tail.n1", "clk")] - 12e-15).abs() < 1e-24,
        "all 12 fF must land on unique centre tail.n1"
    );

    // +0.050 %: within 0.1 % -> symmetric 3-way split.
    let (split, split_stats) = center(&netlist(0.1), &kept(&["vss"])).expect("centered split");
    assert_eq!(split_stats.moved, 1);
    let split_caps = node_pair_caps(&split);
    assert!(!split_caps.contains_key(&floating::pair("tail.t0", "clk")));
    for node in ["tail.n0", "tail.n1", "tail.n2"] {
        assert!(
            (split_caps[&floating::pair(node, "clk")] - 4e-15).abs() < 1e-23,
            "expected 4 fF on {node}"
        );
    }
}

#[test]
fn long_equal_endpoint_chain_uses_symmetric_secondary_tie_break() {
    // On a uniform resistive chain with equal terminal weights at its two ends,
    // every subnode ties for the primary 1-median.
    // On node `i` of an N-node chain of 1 Ω resistors, the secondary score
    // `Σ_k R_eff(i, k)` is `Σ_k |i - k|`.
    // - At N = 90 (> MAX_TIE_SET = 16), node `44 - j` (and its mirror image
    //   `45 + j`) scores `2025 + j + j²`, so the 0.1 % secondary band
    //   (`<= 2027.025`) holds exactly the four middle nodes `n043`-`n046`.
    // - At N = 600 (even) and N = 601 (odd), the 0.1 % secondary band holds 20
    //   and 19 nodes (> 16), so the tight secondary fallback narrows to the
    //   exact midpoint pair (`n299`, `n300`) or unique centre (`n300`).
    for (n, expected) in [
        (90usize, &["ch.n043", "ch.n044", "ch.n045", "ch.n046"][..]),
        (600, &["ch.n299", "ch.n300"][..]),
        (601, &["ch.n300"][..]),
    ] {
        let mut lines = vec![".subckt m clk vss".to_string()];
        lines.push("X0 clk vss ch.n000 vss nfet w=1u l=1u".to_string());
        lines.push(format!("X1 clk vss ch.n{:03} vss nfet w=1u l=1u", n - 1));
        for i in 0..(n - 1) {
            lines.push(format!("R{i} ch.n{i:03} ch.n{:03} 1", i + 1));
        }
        lines.push("C0 ch.n000 clk 12f".to_string());
        lines.push(".ends".to_string());

        let before = parsed(&lines.join("\n"));
        let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
        assert_eq!(
            stats,
            Centered {
                moved: 1,
                skipped_large: 0,
                tie_broken: 1,
                skipped_ties: 0,
            },
            "N={n}"
        );
        let caps = node_pair_caps(&after);
        let clk_caps: BTreeMap<String, f64> = caps
            .into_iter()
            .filter_map(|((u, v), val)| {
                if v == "clk" {
                    Some((u, val))
                } else if u == "clk" {
                    Some((v, val))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            clk_caps.keys().map(String::as_str).collect::<Vec<_>>(),
            expected,
            "N={n}: the centres chosen"
        );
        // Every chosen node's mirror image `n - 1 - i` carries the exact same share.
        for (node, &val) in &clk_caps {
            let idx: usize = node.strip_prefix("ch.n").unwrap().parse().unwrap();
            let mirror = format!("ch.n{:03}", n - 1 - idx);
            let mval = clk_caps.get(&mirror).copied().unwrap_or(0.0);
            assert!(
                (val - mval).abs() < 1e-24,
                "N={n}: asymmetric share on {node} ({val}) vs {mirror} ({mval})"
            );
        }
        let total: f64 = clk_caps.values().sum();
        assert!((total - 12e-15).abs() < 1e-22, "N={n}: total={total}");
    }
}

#[test]
fn symmetric_ring_exceeding_max_tie_set_falls_back_cleanly() {
    // Two mirrored uniform rings with `MAX_TIE_SET + 4` identical nodes and
    // identical terminal weights: every node is isomorphic under both primary
    // and secondary criteria, so both rings fall back to Magic's lumping with
    // `skipped_ties = 2` instead of exploding into a Cartesian product.
    let n = MAX_TIE_SET + 4;
    let mut lines = vec![".subckt m clk vss".to_string()];
    let mut r_id = 0usize;
    let mut x_id = 0usize;
    let mut c_id = 0usize;
    for net in ["a", "b"] {
        for i in 0..n {
            lines.push(format!("X{x_id} clk vss {net}.n{i:02} vss nfet w=1u l=1u"));
            x_id += 1;
            let next = (i + 1) % n;
            lines.push(format!("R{r_id} {net}.n{i:02} {net}.n{next:02} 5"));
            r_id += 1;
        }
        lines.push(format!("C{c_id} {net}.n00 clk 8f"));
        c_id += 1;
    }
    lines.push(format!("C{c_id} a.n00 b.n00 6f"));
    lines.push(".ends".to_string());

    let before = parsed(&lines.join("\n"));
    let (after, stats) = center(&before, &kept(&["vss"])).expect("centered");
    assert_eq!(after, before);
    assert_eq!(
        stats,
        Centered {
            moved: 0,
            skipped_large: 0,
            tie_broken: 0,
            skipped_ties: 2,
        }
    );
}

#[test]
fn centering_is_deterministic_across_runs_and_card_orders() {
    // Repeated calls must yield identical `Spice`, and reversing parallel
    // coupling cards must yield identical emitted capacitances.
    let base = ".subckt m clk vss\n\
         X0 clk vss a.t0 vss nfet w=1u l=1u\n\
         X1 clk vss a.t1 vss nfet w=1u l=1u\n\
         X2 a.n0 clk vss vss nfet w=1u l=1u\n\
         X3 a.n1 clk vss vss nfet w=1u l=1u\n\
         R0 a.t0 a.n0 20\n\
         R1 a.n0 a.n1 0.05\n\
         R2 a.n1 a.t1 20\n";
    let caps = [
        "C0 a.t0 clk 0.11f",
        "C1 a.t0 clk 0.13f",
        "C2 a.t0 clk 0.17f",
        "C3 a.t0 clk 0.19f",
        "C4 a.t0 clk 0.23f",
        "C5 a.t0 clk 0.29f",
    ];
    let fwd = parsed(&format!("{base}{}\n.ends\n", caps.join("\n")));
    let rev = parsed(&format!(
        "{base}{}\n.ends\n",
        caps.iter().copied().rev().collect::<Vec<_>>().join("\n")
    ));
    let (first, stats) = center(&fwd, &kept(&["vss"])).expect("first");
    assert_eq!(stats.moved, 1);
    for _ in 0..20 {
        let (again, _) = center(&fwd, &kept(&["vss"])).expect("again");
        assert_eq!(again, first);
    }
    let (from_rev, _) = center(&rev, &kept(&["vss"])).expect("rev");
    assert_eq!(node_pair_caps(&from_rev), node_pair_caps(&first));
}
