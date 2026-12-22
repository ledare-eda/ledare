// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exhaustive graph-partition parity (877 partitions: 15,786 + 13,155 + 448
//! comparisons against brute-force subset enumeration), and terminal pieces as
//! choices and endpoints.

use std::collections::BTreeSet;

use geometry::Transform;
use physical_interface_rust_proto::ledare::ConnectForm;

use crate::choices::{check_exported_policy_choices, common_component, is_public_choice_redundant};
use crate::net_graph::CompId;
use crate::testing::{ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, test_pdk};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

/// Generates all set partitions of `0..n` as restricted growth strings
/// (`part[i]` = component id of element `i`). For `n = 7`, produces Bell(7) = 877.
fn all_set_partitions(n: usize) -> Vec<Vec<usize>> {
    fn rec(
        n: usize,
        idx: usize,
        max_block: usize,
        cur: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        if idx == n {
            out.push(cur.clone());
            return;
        }
        for b in 0..=max_block {
            cur.push(b);
            let next_max = if b == max_block {
                max_block + 1
            } else {
                max_block
            };
            rec(n, idx + 1, next_max, cur, out);
            cur.pop();
        }
    }
    let mut out = Vec::new();
    let mut cur = Vec::with_capacity(n);
    rec(n, 0, 0, &mut cur, &mut out);
    out
}

fn to_comp_choices(partition: &[usize], raw: &[&[usize]]) -> Vec<BTreeSet<CompId>> {
    raw.iter()
        .map(|grp| grp.iter().map(|&elem| partition[elem]).collect())
        .collect()
}

/// Brute-force oracle for an exported net: every subset `S ⊆ all_exports` that
/// satisfies every public choice (`∀ P: S ∩ P ≠ ∅`) must share a component with
/// every internal choice (`∀ I: comp(S) ∩ comp(I) ≠ ∅`).
fn brute_force_exported_holds(
    partition: &[usize],
    internal_raw: &[&[usize]],
    public_raw: &[&[usize]],
    all_exports: &[usize],
) -> bool {
    let internal_comps = to_comp_choices(partition, internal_raw);
    let m = all_exports.len();
    for mask in 0u32..(1u32 << m) {
        let mut chosen_exports: BTreeSet<usize> = BTreeSet::new();
        for (bit, &ex) in all_exports.iter().enumerate() {
            if (mask & (1 << bit)) != 0 {
                chosen_exports.insert(ex);
            }
        }
        // Does `chosen_exports` satisfy every published public choice?
        let meets_public = public_raw
            .iter()
            .all(|p| p.iter().any(|ex| chosen_exports.contains(ex)));
        if !meets_public {
            continue;
        }
        let hookup_comps: BTreeSet<CompId> =
            chosen_exports.iter().map(|&ex| partition[ex]).collect();
        let reaches_all = internal_comps
            .iter()
            .all(|ic| ic.iter().any(|c| hookup_comps.contains(c)));
        if !reaches_all {
            return false;
        }
    }
    true
}

#[test]
fn exhaustive_877_partition_parity_internal_exported_optional_and_redundancy() {
    // Elements 0..4 are internal sites a, b, c, d; elements 4..7 are exports e, f, g.
    let partitions = all_set_partitions(7);
    assert_eq!(partitions.len(), 877, "Bell(7) must be exactly 877");

    let internal_families: [&[&[usize]]; 3] = [
        &[&[0], &[1], &[2], &[3]], // (a)(b)(c)(d)
        &[&[0], &[1], &[2, 3]],    // (a)(b)(cd)
        &[&[0, 1], &[2, 3]],       // (ab)(cd)
    ];

    // Part 1: 877 * 3 * 6 = 15,786 comparisons (internal net + 5 exported configs).
    let exported_families: [&[&[usize]]; 5] = [
        &[&[4]],             // (e)
        &[&[4], &[5], &[6]], // (e)(f)(g)
        &[&[4, 5, 6]],       // (efg)
        &[&[4, 5], &[6]],    // (ef)(g)
        &[&[4, 5], &[5, 6]], // (ef)(fg)
    ];
    let all_exports = [4usize, 5, 6];
    let mut main_comparisons = 0usize;

    for part in &partitions {
        for &int_fam in &internal_families {
            let int_comps = to_comp_choices(part, int_fam);

            // (a) Internal net: compare `common_component` against trying every component.
            let algo_internal = common_component(&int_comps).is_some();
            let max_c = *part.iter().max().unwrap();
            let brute_internal = (0..=max_c).any(|c| int_comps.iter().all(|ic| ic.contains(&c)));
            assert_eq!(
                algo_internal, brute_internal,
                "internal net mismatch on partition {part:?}, internal {int_fam:?}"
            );
            main_comparisons += 1;

            // (b) 5 exported configs: compare `check_exported_policy_choices` against
            //     brute-force enumeration of all permitted export subsets.
            for &pub_fam in &exported_families {
                let pub_comps = to_comp_choices(part, pub_fam);
                let algo_res = check_exported_policy_choices(&int_comps, &pub_comps);
                let brute = brute_force_exported_holds(part, int_fam, pub_fam, &all_exports);
                assert_eq!(
                    algo_res.is_ok(),
                    brute,
                    "exported parity mismatch on partition {part:?}, internal {int_fam:?}, \
                     public {pub_fam:?}"
                );
                // Whenever `check_exported_policy_choices` rejects uncovered choice `bad_i`,
                // verify picking one export outside `I` from each `P` yields a valid
                // counterexample meeting every public choice while missing `I`!
                if let Err(bad_i) = algo_res {
                    let bad_ic = &int_comps[bad_i];
                    let mut ce_exports: BTreeSet<usize> = BTreeSet::new();
                    for p in pub_fam {
                        let picked = p
                            .iter()
                            .copied()
                            .find(|&ex| !bad_ic.contains(&part[ex]))
                            .expect("uncovered public choice must have an export outside I");
                        ce_exports.insert(picked);
                    }
                    assert!(
                        pub_fam
                            .iter()
                            .all(|p| p.iter().any(|ex| ce_exports.contains(ex))),
                        "counterexample must meet every published choice"
                    );
                    assert!(
                        ce_exports.iter().all(|&ex| !bad_ic.contains(&part[ex])),
                        "counterexample must miss uncovered internal choice I"
                    );
                }
                main_comparisons += 1;
            }
        }
    }
    assert_eq!(main_comparisons, 15_786);

    // Part 2: Optional exports (877 * 3 * 5 = 13,155 comparisons). Unlisted
    // exports in {e, f, g} are optional and may still appear in parent hookups.
    let optional_public_families: [&[&[usize]]; 5] = [
        &[&[4]],             // (e)        [f, g optional]
        &[&[4], &[5]],       // (e)(f)     [g optional]
        &[&[4, 5]],          // (ef)       [g optional]
        &[&[4, 5], &[5, 6]], // (ef)(fg)
        &[&[4], &[5, 6]],    // (e)(fg)
    ];
    let mut optional_comparisons = 0usize;
    for part in &partitions {
        for &int_fam in &internal_families {
            let int_comps = to_comp_choices(part, int_fam);
            for &pub_fam in &optional_public_families {
                let pub_comps = to_comp_choices(part, pub_fam);
                let algo = check_exported_policy_choices(&int_comps, &pub_comps).is_ok();
                let brute = brute_force_exported_holds(part, int_fam, pub_fam, &all_exports);
                assert_eq!(
                    algo, brute,
                    "optional export parity mismatch on partition {part:?}, internal {int_fam:?}, \
                     public {pub_fam:?}"
                );
                optional_comparisons += 1;
            }
        }
    }
    assert_eq!(optional_comparisons, 13_155);

    // Part 3: Choice redundancy (448 comparisons across all 127 nonempty
    // families of distinct nonempty subsets of {e, f, g}).
    let nonempty_choices: Vec<BTreeSet<CompId>> = (1u8..8u8)
        .map(|mask| {
            let mut s = BTreeSet::new();
            for bit in 0..3 {
                if (mask & (1 << bit)) != 0 {
                    s.insert(bit);
                }
            }
            s
        })
        .collect();
    let allowed_subsets = |fam: &[BTreeSet<CompId>]| -> u16 {
        let mut bits = 0u16;
        // Include empty subset (mask = 0) through full subset (mask = 7).
        for sub_mask in 0u8..8u8 {
            let meets_all = fam
                .iter()
                .all(|choice| choice.iter().any(|&elem| (sub_mask & (1u8 << elem)) != 0));
            if meets_all {
                bits |= 1u16 << sub_mask;
            }
        }
        bits
    };
    let mut redundancy_comparisons = 0usize;
    for fam_mask in 1u32..(1u32 << nonempty_choices.len()) {
        let fam: Vec<BTreeSet<CompId>> = nonempty_choices
            .iter()
            .enumerate()
            .filter(|&(i, _)| (fam_mask & (1 << i)) != 0)
            .map(|(_, c)| c.clone())
            .collect();
        let full_allowed = allowed_subsets(&fam);
        for idx in 0..fam.len() {
            let without: Vec<BTreeSet<CompId>> = fam
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != idx)
                .map(|(_, c)| c.clone())
                .collect();
            let brute_redundant = allowed_subsets(&without) == full_allowed;
            let algo_redundant = is_public_choice_redundant(&fam, idx);
            assert_eq!(
                algo_redundant, brute_redundant,
                "redundancy mismatch on family {fam:?} idx {idx}"
            );
            redundancy_comparisons += 1;
        }
    }
    assert_eq!(redundancy_comparisons, 448);
}

#[test]
fn split_transistor_fingers_capacitor_units_bare_tap_and_guard_ring() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child offers `any_of = ["left", "right"]` (internally connected inside X).
    let child = mk_iface(
        vec![mk_port(
            "s",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "s",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "s",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("X1", "s", "left")],
            )],
        )],
        vec![],
    );
    let module = mk_module(&["s"], &[("X1", &[("s", "s")])]);

    // (a) Two split source islands of `M1.s` attached to opposite sites `left` and
    //     `right`, exporting only `left` -> FAILS (second island unreached externally)!
    for (label, ep1, ep2) in [
        ("split_mosfet_fingers", "M1.s", "M1.s"),
        ("capacitor_units", "C1.a", "C1.a"),
        ("mosfet_plus_bare_tap", "M1.s", "tap:0"),
        ("guard_ring_pair", "tap:ring", "tap:ring"),
    ] {
        let mut pb = ParentBuilder::default();
        pb.add_terminal("p1", &[ep1], "m2", "s", (0, 0, 200, 300));
        pb.add_terminal("p2", &[ep2], "m2", "s", (600, 0, 800, 300));
        let (tree, db) = pb.finish();
        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            !res.passed,
            "{label}: unbridged second terminal piece must fail"
        );

        // Route both branches together -> PASSES!
        let mut pb_ok = ParentBuilder::default();
        pb_ok.add_terminal("p1", &[ep1], "m2", "s", (0, 0, 200, 300));
        pb_ok.add_terminal("p2", &[ep2], "m2", "s", (600, 0, 800, 300));
        pb_ok.add_wire("m2", "s", (0, 0, 800, 300));
        let (tree_ok, db_ok) = pb_ok.finish();
        let res_ok = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree_ok,
            pdk: &pdk,
            drawing_bindings: &db_ok,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            res_ok.passed,
            "{label}: bridged branches must pass: {:?}",
            res_ok.entries
        );
    }

    // (b) Subdividing one tap `tap:0` into two touching pieces counts as ONE
    //     logical endpoint, so an internal net with ONLY `tap:0` + `X1.s` works (2
    //     endpoints), whereas two touching pieces of `tap:0` alone never invent a
    //     second endpoint.
    let mut pb_tap = ParentBuilder::default();
    pb_tap.add_terminal("tap_a", &["tap:0"], "m2", "n", (0, 0, 100, 300));
    pb_tap.add_terminal("tap_b", &["tap:0"], "m2", "n", (100, 0, 200, 300));
    let (tree_tap, db_tap) = pb_tap.finish();
    let res_tap = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_tap,
        pdk: &pdk,
        drawing_bindings: &db_tap,
        top_module: &mk_module(&[], &[("X1", &[("s", "n")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_tap.passed,
        "subdivided tap + child pin has 2 distinct endpoints: {:?}",
        res_tap.entries
    );
}
