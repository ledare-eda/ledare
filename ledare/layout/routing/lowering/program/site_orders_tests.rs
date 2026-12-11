// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for cross-orbit order grouping (`cross_held`) and cross-orbit
//! cut-array cluster witness handling (`cross_clusters`).

use super::*;
use buffa::MessageField;
use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Pdk, Rule};
use placing::Footprint;

fn synthetic_cross_layer_tech(same_space: i64, cross_space: i64) -> Tech {
    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "l1".into(),
                    min_width_nm: 40,
                    min_space_nm: same_space,
                    ..Default::default()
                },
                Layer {
                    name: "l2".into(),
                    min_width_nm: 40,
                    min_space_nm: same_space,
                    ..Default::default()
                },
            ],
            rules: vec![Rule {
                layer: "l1".into(),
                other: "l2".into(),
                space_nm: Some(cross_space),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    Tech::new(pdk).expect("synthetic tech")
}

fn pad(owner: &str, layer: &str, net: &str, vx: &str, vy: &str, hx: i128, hy: i128) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new(vx, -hx),
        y0: Expr::new(vy, -hy),
        x1: Expr::new(vx, hx),
        y1: Expr::new(vy, hy),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

#[test]
fn cross_held_keeps_same_layer_orders_independent_when_cross_layer_clears() {
    // Two objects offset by (150, 150) nm, each with an 80x160 nm pad on l1
    // and a 160x80 nm pad on l2, with 50 nm same-layer spacing and 20 nm
    // cross-layer spacing: l1 clears only in x (70 >= 50), l2 clears only
    // in y (70 >= 50), and both cross-layer pairs clear (30 >= 20). Because
    // layer-scoped SpatialOrders check only same-layer pairs, cross_held
    // must not link l1 and l2 into one direction and bar coexistence.
    let tech = synthetic_cross_layer_tech(50, 20);
    let spaced = Asked::default();
    let spacing = Spacing {
        tech: &tech,
        spaced: &spaced,
    };
    let mut constraints = Constraints::new(
        5,
        &[("ax", 0), ("ay", 0), ("bx", 150), ("by", 150)],
        metric::Native,
    );
    let a_l1 = pad("a", "l1", "na", "ax", "ay", 40, 80);
    let a_l2 = pad("a", "l2", "na", "ax", "ay", 80, 40);
    let b_l1 = pad("b", "l1", "nb", "bx", "by", 40, 80);
    let b_l2 = pad("b", "l2", "nb", "bx", "by", 80, 40);
    let a_shapes = vec![(a_l1.clone(), false), (a_l2.clone(), false)];
    let b_shapes = vec![(b_l1.clone(), false), (b_l2.clone(), false)];
    let a_boxes = precompute_boxes(&mut constraints, &a_shapes).expect("a boxes");
    let b_boxes = precompute_boxes(&mut constraints, &b_shapes).expect("b boxes");
    let clusters = Clusters::default();
    let widths = PieceWidths::default();
    let first = Side {
        guard: "$alt.0",
        site: "s1",
        shapes: vec![(&a_l1, false), (&a_l2, false)],
        boxes: &a_boxes,
        clusters: &clusters,
        widths: &widths,
    };
    let second = Side {
        guard: "$alt.1",
        site: "s2",
        shapes: vec![(&b_l1, false), (&b_l2, false)],
        boxes: &b_boxes,
        clusters: &clusters,
        widths: &widths,
    };
    let mut out = Ordering::default();
    cross_held(
        &mut constraints,
        &spacing,
        &first,
        &second,
        &clusters,
        &mut out,
    )
    .expect("cross_held");
    assert!(
        constraints.sums().is_empty(),
        "already-clear same-layer and cross-layer pads must not bar coexistence: {:?}",
        constraints.sums()
    );
    assert!(out.taken.is_empty());

    // Now give b a [125, 160] range on both axes with 5 nm cross-layer
    // spacing (so both cross-layer pairs still clear unconditionally at
    // >= 5 nm, while l1 needs LEFT_TO_RIGHT and l2 needs BOTTOM_TO_TOP):
    // cross_held must emit independent [l1] and [l2] orders instead of
    // barring coexistence.
    let tech_free = synthetic_cross_layer_tech(50, 5);
    let spacing_free = Spacing {
        tech: &tech_free,
        spaced: &spaced,
    };
    let mut free_c = Constraints::new(5, &[("ax", 0), ("ay", 0)], metric::Native);
    for v in ["bx", "by"] {
        free_c
            .add("$zero", v, 125, "min", &["b".to_string()], "")
            .expect("min");
        free_c
            .add(v, "$zero", -160, "max", &["b".to_string()], "")
            .expect("max");
    }
    let a_boxes_f = precompute_boxes(&mut free_c, &a_shapes).expect("a boxes");
    let b_boxes_f = precompute_boxes(&mut free_c, &b_shapes).expect("b boxes");
    let first_f = Side {
        boxes: &a_boxes_f,
        ..first
    };
    let second_f = Side {
        boxes: &b_boxes_f,
        ..second
    };
    let mut out_f = Ordering::default();
    cross_held(
        &mut free_c,
        &spacing_free,
        &first_f,
        &second_f,
        &clusters,
        &mut out_f,
    )
    .expect("cross_held free");
    let emitted: Vec<(Direction, Vec<String>)> = out_f
        .taken
        .iter()
        .map(|t| {
            (
                t.order.direction.as_known().expect("dir"),
                t.order.layers.clone(),
            )
        })
        .collect();
    assert_eq!(
        emitted,
        vec![
            (Direction::LEFT_TO_RIGHT, vec!["l1".to_string()]),
            (Direction::BOTTOM_TO_TOP, vec!["l2".to_string()]),
        ]
    );
}

fn synthetic_arrayed_cut_tech() -> Tech {
    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "m2".into(),
                    min_width_nm: 280,
                    min_space_nm: 280,
                    ..Default::default()
                },
                Layer {
                    name: "m3".into(),
                    min_width_nm: 280,
                    min_space_nm: 280,
                    ..Default::default()
                },
            ],
            metals: vec!["m2".into(), "m3".into()],
            cuts: vec![Cut {
                name: "via2".into(),
                below: vec!["m2".into()],
                above: "m3".into(),
                size_nm: 260,
                space_nm: 260,
                array_space_nm: 405,
                array_cuts: 4,
                array_reach_nm: 540,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    Tech::new(pdk).expect("synthetic arrayed cut tech")
}

fn cuts_2x2(owner: &str, vx: &str, vy: &str) -> Vec<Footprint> {
    // 2x2 array of 260 nm cuts spaced 260 nm apart: centers at ±260 nm,
    // cut bbox spans [-390, +390] (780x780 nm).
    let mut out = Vec::with_capacity(4);
    for dx in [-260i128, 260] {
        for dy in [-260i128, 260] {
            out.push(Footprint {
                owner: owner.into(),
                layer: "via2".into(),
                net: "n".into(),
                x0: Expr::new(vx, dx - 130),
                y0: Expr::new(vy, dy - 130),
                x1: Expr::new(vx, dx + 130),
                y1: Expr::new(vy, dy + 130),
                joins: BTreeSet::new(),
                of: Vec::new(),
            });
        }
    }
    out
}

fn minimal_local(
    orbit: usize,
    guard: &str,
    site: &str,
    alt: &str,
    via_name: &str,
    footprints: Vec<Footprint>,
) -> Local<metric::Native> {
    Local {
        orbit,
        guard: guard.into(),
        choice: vec![(site.into(), alt.into())],
        dead: None,
        private: BTreeSet::from([via_name.into()]),
        own_nodes: Ordered::new(),
        probe: None,
        variables: BTreeSet::new(),
        edges: Vec::new(),
        sums: Vec::new(),
        objective: Ordered::new(),
        extent: Ordered::new(),
        cell_box: Ordered::new(),
        ties: Vec::new(),
        footprints,
        rooms: Vec::new(),
        choices: Vec::new(),
        coupled: Vec::new(),
        targets: Ordered::new(),
        stated: BTreeSet::new(),
        option_rows: Default::default(),
        guarded_joint: Vec::new(),
        guarded_barred: Vec::new(),
        edge_vars: Ordered::new(),
        pads: None,
        read_bounds: None,
        clusters: Clusters::default(),
        offered: Vec::new(),
        near: Vec::new(),
        widths: None,
        slot_extents: Ordered::new(),
        slot_own: Ordered::new(),
        slot_rooms: Ordered::new(),
        slot_widened: Ordered::new(),
        default_space: None,
        widths_used: BTreeSet::new(),
    }
}

#[test]
fn cross_clusters_drops_unenforced_empty_witness_so_bridge_survives() {
    // Four base 2x2 blocks (16 cuts total) within `past = 545 nm` in the
    // difference graph, while `base_clusters` is empty (simulating a
    // tighter base proof that excluded the base-only component). Two
    // independent site alternatives `s1` and `s2` each add a 2x2 block
    // within 300 nm of `b1`/`b2`. The unenforced empty witness `∅` for
    // `(b1, b2)` must NOT be recorded or subsume the non-empty bridge
    // witness: `(b1, b2)` must still be enforced and projected when both
    // sites are active.
    let tech = synthetic_arrayed_cut_tech();
    let mut constraints = Constraints::new(
        5,
        &[
            ("b1.x", 0),
            ("b1.y", 0),
            ("b2.x", 0),
            ("b2.y", 1080),
            ("b3.x", 0),
            ("b3.y", 2160),
            ("b4.x", 0),
            ("b4.y", 3240),
            ("p1.x", -1080),
            ("p1.y", 0),
            ("p2.x", 1080),
            ("p2.y", 0),
        ],
        metric::Native,
    );
    let mut uncond_probe = constraints.copy_of_differences();
    let mut base_footprints = Vec::new();
    for (name, vx, vy) in [
        ("b1", "b1.x", "b1.y"),
        ("b2", "b2.x", "b2.y"),
        ("b3", "b3.x", "b3.y"),
        ("b4", "b4.x", "b4.y"),
    ] {
        base_footprints.extend(cuts_2x2(name, vx, vy));
    }
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s1",
            "add",
            "p1",
            cuts_2x2("p1", "p1.x", "p1.y"),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s2",
            "add",
            "p2",
            cuts_2x2("p2", "p2.x", "p2.y"),
        ),
    ];
    let live = vec![0usize, 1usize];
    let mut probes = vec![
        constraints.copy_of_differences(),
        constraints.copy_of_differences(),
    ];
    let probe_of = HashMap::from([(0usize, 0usize), (1usize, 1usize)]);
    let mut ordering = Ordering::default();
    let cross_cl = cross_clusters(
        &tech,
        &mut constraints,
        &mut uncond_probe,
        &Ordered::new(),
        &base_footprints,
        &[],
        &Clusters::default(),
        &locals,
        &live,
        &mut probes,
        &probe_of,
        &[],
        &mut ordering,
    )
    .expect("cross_clusters");
    let mut proj_both = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut proj_both);
    let b12 = (
        "via2".to_string(),
        BTreeSet::from(["b1".to_string(), "b2".to_string()]),
    );
    assert!(
        proj_both.pairs.contains(&b12),
        "unenforced empty witness must not erase non-empty witness for (b1, b2): {:?}",
        proj_both.pairs
    );
    let mut proj_none = Clusters::default();
    cross_cl.project(&HashSet::new(), &mut proj_none);
    assert!(
        !proj_none.pairs.contains(&b12),
        "with no active site alternatives, empty base_clusters must remain empty"
    );
    assert!(
        constraints
            .sums()
            .iter()
            .any(|r| r.reason.contains("b1 and b2 on via2")),
        "cross_clusters must emit a guarded array-spacing constraint for (b1, b2): {:?}",
        constraints.sums()
    );
}
