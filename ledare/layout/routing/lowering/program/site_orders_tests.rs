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
    let no_runs = Ordered::new();
    let first = Side {
        guard: "$alt.0",
        site: "s1",
        shapes: vec![(&a_l1, false), (&a_l2, false)],
        boxes: &a_boxes,
        order_shapes: vec![(&a_l1, false), (&a_l2, false)],
        order_boxes: &a_boxes,
        run_ends: &no_runs,
        clusters: &clusters,
        widths: &widths,
    };
    let second = Side {
        guard: "$alt.1",
        site: "s2",
        shapes: vec![(&b_l1, false), (&b_l2, false)],
        boxes: &b_boxes,
        order_shapes: vec![(&b_l1, false), (&b_l2, false)],
        order_boxes: &b_boxes,
        run_ends: &no_runs,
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
        order_boxes: &a_boxes_f,
        ..first
    };
    let second_f = Side {
        boxes: &b_boxes_f,
        order_boxes: &b_boxes_f,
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

#[test]
fn cross_held_unlayered_order_matches_draw_grid_floor_on_zero_spacing_pairs() {
    // On a 5 nm grid with 20 nm l1-l2 spacing and 0 nm l3-l2 spacing:
    // `a` has l1 ending at x=40 and l3 ending at x=100 (both y in [0, 40]);
    // `b` has l2 starting at bx with width 40 and y in [0, 40].
    // Draw's unlayered SpatialOrder (`layers: []`) enforces >= 1 grid step (5 nm)
    // on l3-l2 too, requiring bx >= 105.
    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "l1".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
                Layer {
                    name: "l2".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
                Layer {
                    name: "l3".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
            ],
            rules: vec![Rule {
                layer: "l1".into(),
                other: "l2".into(),
                space_nm: Some(20),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let tech = Tech::new(pdk).expect("synthetic 3-layer tech");
    let spaced = Asked::default();
    let spacing = Spacing {
        tech: &tech,
        spaced: &spaced,
    };
    let rect = |owner: &str, layer: &str, net: &str, vx: &str, x0: i128, x1: i128| Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new(vx, x0),
        y0: Expr::new("$zero", 0),
        x1: Expr::new(vx, x1),
        y1: Expr::new("$zero", 40),
        joins: BTreeSet::new(),
        of: Vec::new(),
    };
    let a_l1 = rect("a", "l1", "na", "$zero", 0, 40);
    let a_l3 = rect("a", "l3", "na", "$zero", 60, 100);
    let b_l2 = rect("b", "l2", "nb", "bx", 0, 40);
    let a_shapes = vec![(a_l1.clone(), false), (a_l3.clone(), false)];
    let b_shapes = vec![(b_l2.clone(), false)];
    let clusters = Clusters::default();
    let widths = PieceWidths::default();
    let widened_by = Ordered::new();
    let objects = Ordered::new();
    let mut extents = Ordered::new();
    extents.insert("a".into(), vec![a_l1.clone(), a_l3.clone()]);
    extents.insert("b".into(), vec![b_l2.clone()]);
    let order_spaces = OrderSpaces {
        tech: &tech,
        extents,
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &widened_by,
        objects: &objects,
        default_space: 0,
        spaced: &spaced,
        clustered: Clusters::default(),
        gaps: RefCell::new(HashMap::new()),
        wide: RefCell::new(HashMap::new()),
        widths: PieceWidths::default(),
    };

    // Case 1: bx in [55, 70]. Decide must NOT emit LEFT_TO_RIGHT (which Draw
    // rejects at bx >= 105); it must bar coexistence of $alt.0 and $alt.1.
    let mut c_tight = Constraints::new(5, &[], metric::Native);
    c_tight
        .add("$zero", "bx", 55, "bx min", &["b".into()], "")
        .expect("min");
    c_tight
        .add("bx", "$zero", -70, "bx max", &["b".into()], "")
        .expect("max");
    for g in ["$site.s1.0", "$site.s2.0"] {
        c_tight.add_row(row(vec![(g.into(), 1)], 1, Some(1), "active", &[], "", "").expect("row"));
    }
    let a_boxes_t = precompute_boxes(&mut c_tight, &a_shapes).expect("a boxes");
    let b_boxes_t = precompute_boxes(&mut c_tight, &b_shapes).expect("b boxes");
    let no_runs = Ordered::new();
    let first_t = Side {
        guard: "$site.s1.0",
        site: "s1",
        shapes: vec![(&a_l1, false), (&a_l3, false)],
        boxes: &a_boxes_t,
        order_shapes: vec![(&a_l1, false), (&a_l3, false)],
        order_boxes: &a_boxes_t,
        run_ends: &no_runs,
        clusters: &clusters,
        widths: &widths,
    };
    let second_t = Side {
        guard: "$site.s2.0",
        site: "s2",
        shapes: vec![(&b_l2, false)],
        boxes: &b_boxes_t,
        order_shapes: vec![(&b_l2, false)],
        order_boxes: &b_boxes_t,
        run_ends: &no_runs,
        clusters: &clusters,
        widths: &widths,
    };
    let mut out_t = Ordering::default();
    cross_held(
        &mut c_tight,
        &spacing,
        &first_t,
        &second_t,
        &clusters,
        &mut out_t,
    )
    .expect("cross_held tight");
    assert!(
        out_t.taken.is_empty(),
        "Decide must not emit an unlayered order Draw rejects (got {} orders)",
        out_t.taken.len()
    );
    assert!(
        c_tight.solve().is_err(),
        "Decide must reject coexistence when bx in [55, 70] cannot meet Draw's 105 nm l3-l2 floor"
    );
    // Confirm Draw's order_differences also rejects bx in [55, 70] for LEFT_TO_RIGHT.
    let l2r = SpatialOrder {
        direction: EnumValue::from(Direction::LEFT_TO_RIGHT),
        items: vec!["a".into(), "b".into()],
        layers: Vec::new(),
        own: true,
        ..Default::default()
    };
    let draw_diffs = graph_rows::order_differences(&order_spaces, &l2r, "test").expect("draw");
    let mut draw_tight = Constraints::new(5, &[], metric::Native);
    draw_tight
        .add("$zero", "bx", 55, "bx min", &["b".into()], "")
        .expect("min");
    draw_tight
        .add("bx", "$zero", -70, "bx max", &["b".into()], "")
        .expect("max");
    for d in &draw_diffs {
        draw_tight
            .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")
            .expect("draw diff");
    }
    assert!(
        draw_tight.solve().is_err(),
        "Draw's unlayered order must also reject bx in [55, 70]"
    );

    // Case 2: bx in [55, 120]. Decide must emit unlayered LEFT_TO_RIGHT and
    // enforce bx >= 105 (not 60), so Draw accepts Decide's solved point.
    let mut c_wide = Constraints::new(5, &[], metric::Native);
    c_wide
        .add("$zero", "bx", 55, "bx min", &["b".into()], "")
        .expect("min");
    c_wide
        .add("bx", "$zero", -120, "bx max", &["b".into()], "")
        .expect("max");
    for g in ["$site.s1.0", "$site.s2.0"] {
        c_wide.add_row(row(vec![(g.into(), 1)], 1, Some(1), "active", &[], "", "").expect("row"));
    }
    c_wide.objective.insert("bx".into(), 1);
    let a_boxes_w = precompute_boxes(&mut c_wide, &a_shapes).expect("a boxes");
    let b_boxes_w = precompute_boxes(&mut c_wide, &b_shapes).expect("b boxes");
    let first_w = Side {
        boxes: &a_boxes_w,
        order_boxes: &a_boxes_w,
        ..first_t
    };
    let second_w = Side {
        boxes: &b_boxes_w,
        order_boxes: &b_boxes_w,
        ..second_t
    };
    let mut out_w = Ordering::default();
    cross_held(
        &mut c_wide,
        &spacing,
        &first_w,
        &second_w,
        &clusters,
        &mut out_w,
    )
    .expect("cross_held wide");
    assert_eq!(out_w.taken.len(), 1);
    assert!(out_w.taken[0].order.layers.is_empty());
    assert_eq!(
        out_w.taken[0].order.direction.as_known(),
        Some(Direction::LEFT_TO_RIGHT)
    );
    let solved: HashMap<String, i128> =
        c_wide.solve().expect("Decide solves").into_iter().collect();
    assert_eq!(
        solved["bx"], 105,
        "Decide must enforce Draw's 105 nm grid floor for l3-l2"
    );
    let emitted_diffs =
        graph_rows::order_differences(&order_spaces, &out_w.taken[0].order, "emitted")
            .expect("draw emitted");
    let mut draw_wide = Constraints::new(5, &[("bx", solved["bx"] as i64)], metric::Native);
    for d in &emitted_diffs {
        draw_wide
            .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")
            .expect("draw diff");
    }
    draw_wide
        .solve()
        .expect("Draw must accept the point Decide solved");
}

#[test]
fn cross_held_skips_same_layer_group_when_each_pair_already_clears_on_its_own_side() {
    // Object `a` has two fixed l1 footprints straddling object `b`'s fixed l1
    // footprint horizontally with overlapping y ranges: `a_left` clears `b` on
    // the left (70 >= 50) and `a_right` clears `b` on the right (70 >= 50). No
    // single direction clears both pairs, yet every pair already meets spacing
    // so `cross_held` must skip the group instead of forbidding coexistence.
    let tech = synthetic_cross_layer_tech(50, 0);
    let spaced = Asked::default();
    let spacing = Spacing {
        tech: &tech,
        spaced: &spaced,
    };
    let mut constraints = Constraints::new(
        5,
        &[("alx", 0), ("arx", 300), ("bx", 150), ("y", 0)],
        metric::Native,
    );
    let a_left = pad("a", "l1", "na", "alx", "y", 40, 40);
    let a_right = pad("a", "l1", "na", "arx", "y", 40, 40);
    let b_mid = pad("b", "l1", "nb", "bx", "y", 40, 40);
    let a_shapes = vec![(a_left.clone(), false), (a_right.clone(), false)];
    let b_shapes = vec![(b_mid.clone(), false)];
    let a_boxes = precompute_boxes(&mut constraints, &a_shapes).expect("a boxes");
    let b_boxes = precompute_boxes(&mut constraints, &b_shapes).expect("b boxes");
    let clusters = Clusters::default();
    let widths = PieceWidths::default();
    let no_runs = Ordered::new();
    let first = Side {
        guard: "$alt.0",
        site: "s1",
        shapes: vec![(&a_left, false), (&a_right, false)],
        boxes: &a_boxes,
        order_shapes: vec![(&a_left, false), (&a_right, false)],
        order_boxes: &a_boxes,
        run_ends: &no_runs,
        clusters: &clusters,
        widths: &widths,
    };
    let second = Side {
        guard: "$alt.1",
        site: "s2",
        shapes: vec![(&b_mid, false)],
        boxes: &b_boxes,
        order_shapes: vec![(&b_mid, false)],
        order_boxes: &b_boxes,
        run_ends: &no_runs,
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
        "already-clear straddling same-layer shapes must not forbid coexistence: {:?}",
        constraints.sums()
    );
    assert!(out.taken.is_empty());
}

#[test]
fn cross_held_uses_assembled_order_extents_including_wire_caps() {
    // Exercise REAL `graph_footprints::assembled` (`OrderSpaces`) for both
    // Decide (`own_order_shapes` + `cross_held`) and Draw
    // (`graph_rows::order_differences`).
    // Via `a` (`l1` -> `l2`, centered at (20, 20)) has 40x40 physical pads
    // ending at x = 40, plus an incident 180 nm wide `l2` segment whose wire
    // cap in `OrderSpaces.extents["a"]` reaches x = 110. Junction `b` on `l3`
    // (40 nm wires, y in [0, 40]) has left edge `b.x - 20`. With 20 nm l1-l3
    // spacing and 0 nm l2-l3 spacing on a 5 nm grid, Draw's unlayered order
    // requires `b.x - 20 >= 115` (`b.x >= 135`), not `b.x - 20 >= 60`.
    use geometry::Rect;
    use graph_rust_proto::ledare::routing::{
        Junction, Pin, Segment, Via, node::Kind as NodeKind, pin::NativeArea,
        segment::Direction as SegDir,
    };
    use request::Request;

    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "l1".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
                Layer {
                    name: "l2".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
                Layer {
                    name: "l3".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
            ],
            metals: vec!["l1".into(), "l2".into(), "l3".into()],
            cuts: vec![
                Cut {
                    name: "v12".into(),
                    below: vec!["l1".into()],
                    above: "l2".into(),
                    size_nm: 20,
                    space_nm: 20,
                    ..Default::default()
                },
                Cut {
                    name: "v23".into(),
                    below: vec!["l2".into()],
                    above: "l3".into(),
                    size_nm: 20,
                    space_nm: 20,
                    ..Default::default()
                },
            ],
            rules: vec![
                Rule {
                    layer: "l1".into(),
                    other: "v12".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
                Rule {
                    layer: "l2".into(),
                    other: "v12".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
                Rule {
                    layer: "l2".into(),
                    other: "v23".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
                Rule {
                    layer: "l3".into(),
                    other: "v23".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
                Rule {
                    layer: "l1".into(),
                    other: "l3".into(),
                    space_nm: Some(20),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let tech = Tech::new(pdk.clone()).expect("synthetic assembled tech");

    let run_case = |pb_x1: i64| {
        let mut pins = Ordered::new();
        pins.insert(
            "pa".into(),
            Shape::new("l1", Rect::checked(0, 0, 40, 40).unwrap(), "na"),
        );
        pins.insert(
            "pa_top".into(),
            Shape::new("l2", Rect::checked(-70, 300, 110, 500).unwrap(), "na"),
        );
        pins.insert(
            "pb_bot".into(),
            Shape::new("l3", Rect::checked(55, -200, pb_x1, -160).unwrap(), "nb"),
        );
        pins.insert(
            "pb_right".into(),
            Shape::new("l3", Rect::checked(400, 0, 440, 40).unwrap(), "nb"),
        );
        let pin_node = |name: &str| Node {
            kind: Some(NodeKind::Pin(Box::new(Pin {
                name: name.into(),
                source: name.into(),
                native_area: EnumValue::from(NativeArea::OFF),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let graph = Graph {
            nodes: vec![
                pin_node("pa"),
                pin_node("pa_top"),
                pin_node("pb_bot"),
                pin_node("pb_right"),
                Node {
                    kind: Some(NodeKind::Via(Box::new(Via {
                        name: "a".into(),
                        bottom: "l1".into(),
                        top: "l2".into(),
                        at: Some("pa".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(NodeKind::Junction(Box::new(Junction {
                        name: "b".into(),
                        layer: "l3".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![
                Segment {
                    name: "sa".into(),
                    layer: "l2".into(),
                    start: "a".into(),
                    end: "pa_top".into(),
                    direction: EnumValue::from(SegDir::UP),
                    width: 180,
                    ..Default::default()
                },
                Segment {
                    name: "sb_up".into(),
                    layer: "l3".into(),
                    start: "pb_bot".into(),
                    end: "b".into(),
                    direction: EnumValue::from(SegDir::UP),
                    width: 40,
                    ..Default::default()
                },
                Segment {
                    name: "sb_right".into(),
                    layer: "l3".into(),
                    start: "b".into(),
                    end: "pb_right".into(),
                    direction: EnumValue::from(SegDir::RIGHT),
                    width: 40,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let req = Request {
            rules: pdk.clone(),
            circuit: request::Circuit {
                name: "test".into(),
                module: Default::default(),
                edges: Ordered::new(),
                cut: false,
            },
            stated: Vec::new(),
            placed: request::Placed {
                shapes: Vec::new(),
                extent: None,
                abutting: BTreeSet::new(),
                pin_positions: Ordered::new(),
                matched_terminals: HashSet::new(),
                frozen: false,
                native_rows: None,
                bound_lines: Vec::new(),
            },
            graph: graph.clone(),
            pins: pins.clone(),
            objects: None,
            widen: false,
            completion: request::Rule::Rule,
            parts: Default::default(),
        };
        let objects = Ordered::new();
        let mut read = reading::read(&req, &graph, &pins, Some(&objects), &tech).expect("read");
        let held_rows =
            reading::rows_held(&req, &read.graph, &pins, &read.objects, true).expect("rows");
        let mut asm = graph_footprints::assembled(
            &mut read,
            &held_rows,
            &pins,
            &[],
            None,
            true,
            false,
            false,
            None,
            metric::Native,
        )
        .expect("assembled");
        // Verify physical footprints of `a` only reach x1 = 40, while assembled
        // `OrderSpaces.extents["a"]` reaches x1 = 110 via `sa`'s l3 wire cap.
        let a_phys: Vec<(Footprint, bool)> = asm
            .footprints
            .iter()
            .filter(|f| f.object() == "a")
            .map(|f| (f.clone(), false))
            .collect();
        let a_phys_boxes = precompute_boxes(&mut asm.constraints, &a_phys).expect("a phys");
        assert_eq!(
            a_phys_boxes.iter().filter_map(|b| b[2].1).max(),
            Some(40),
            "physical footprints of `a` alone end at x = 40"
        );
        let a_ord = own_order_shapes(&asm.order_spaces, &BTreeSet::from(["a".into()]));
        let a_ord_boxes = precompute_boxes(&mut asm.constraints, &a_ord).expect("a ord");
        assert_eq!(
            a_ord_boxes.iter().filter_map(|b| b[2].1).max(),
            Some(110),
            "assembled extents of `a` must include sa's l3 wire cap reaching x = 110"
        );
        let b_ord = own_order_shapes(&asm.order_spaces, &BTreeSet::from(["b".into()]));
        let b_ord_boxes = precompute_boxes(&mut asm.constraints, &b_ord).expect("b ord");
        let spacing = Spacing {
            tech: &tech,
            spaced: &asm.read.spaced,
        };
        let clusters = Clusters::default();
        let widths = &asm.order_spaces.widths;
        let mut c = asm.constraints.copy_of_differences();
        for g in ["$site.s1.0", "$site.s2.0"] {
            c.add_row(row(vec![(g.into(), 1)], 1, Some(1), "active", &[], "", "").expect("row"));
        }
        c.objective.insert("b.x".into(), 1);
        let no_runs = Ordered::new();
        let first = Side {
            guard: "$site.s1.0",
            site: "s1",
            shapes: a_phys.iter().map(|(f, r)| (f, *r)).collect(),
            boxes: &a_phys_boxes,
            order_shapes: a_ord.iter().map(|(f, r)| (f, *r)).collect(),
            order_boxes: &a_ord_boxes,
            run_ends: &no_runs,
            clusters: &clusters,
            widths,
        };
        let second = Side {
            guard: "$site.s2.0",
            site: "s2",
            shapes: b_ord.iter().map(|(f, r)| (f, *r)).collect(),
            boxes: &b_ord_boxes,
            order_shapes: b_ord.iter().map(|(f, r)| (f, *r)).collect(),
            order_boxes: &b_ord_boxes,
            run_ends: &no_runs,
            clusters: &clusters,
            widths,
        };
        let mut out = Ordering::default();
        cross_held(&mut c, &spacing, &first, &second, &clusters, &mut out).expect("cross_held");
        let decide_res = c.solve().map(|v| v.into_iter().collect::<HashMap<_, _>>());
        let l2r = SpatialOrder {
            direction: EnumValue::from(Direction::LEFT_TO_RIGHT),
            items: vec!["a".into(), "b".into()],
            layers: Vec::new(),
            own: true,
            ..Default::default()
        };
        let draw_diffs =
            graph_rows::order_differences(&asm.order_spaces, &l2r, "draw").expect("draw diffs");
        let mut draw_c = asm.constraints.copy_of_differences();
        for d in &draw_diffs {
            draw_c
                .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")
                .expect("draw diff");
        }
        if let Ok(ref pts) = decide_res {
            let bx = pts["b.x"];
            draw_c
                .add("$zero", "b.x", bx, "at decide", &[], "")
                .expect("pin bx");
            draw_c
                .add("b.x", "$zero", -bx, "at decide", &[], "")
                .expect("pin bx");
        }
        let draw_res = draw_c.solve();
        (out.taken.len(), decide_res, draw_res)
    };

    // Case 1: pb_bot in [55, 145] => b.x in [75, 125], b.x0 in [55, 105].
    // Both Decide and Draw must reject coexistence because `a`'s assembled l3
    // wire cap ends at 110 (needing b.x0 >= 115, i.e. b.x >= 135).
    let (taken_tight, decide_tight, draw_tight) = run_case(145);
    assert_eq!(taken_tight, 0, "Decide must not emit an infeasible order");
    assert!(decide_tight.is_err(), "Decide must reject b.x in [75, 125]");
    assert!(draw_tight.is_err(), "Draw must reject b.x in [75, 125]");

    // Case 2: pb_bot in [55, 175] => b.x in [75, 155], b.x0 in [55, 135].
    // Decide must emit the unlayered order and place b.x = 135 (b.x0 = 115),
    // which Draw's order_differences accepts.
    let (taken_wide, decide_wide, draw_wide) = run_case(175);
    assert_eq!(taken_wide, 1, "Decide must emit unlayered LEFT_TO_RIGHT");
    let pts = decide_wide.expect("Decide solves wide case");
    assert_eq!(
        pts["b.x"], 135,
        "Decide must enforce Draw's 115 nm wire-cap floor (b.x = 135)"
    );
    draw_wide.expect("Draw must accept Decide's solved point");
}

#[test]
fn cross_held_uses_facing_end_of_straight_run() {
    // Exercise REAL `graph_footprints::assembled` + `run_ends_of` +
    // `own_order_shapes` + `cross_held` + `graph_rows::order_differences` on a
    // two-segment horizontal straight run `[s1, s2]` on `l1` (s1: x=0..50,
    // s2: x=10..300, merged physical footprint owned by `s1` spanning x=0..300)
    // against a different-net `l1` pad `b` (y in [0, 40], l1 min_space = 50).
    // When `b` starts at x=150 (clearing `s1`'s own footprint at x=50 while
    // overlapping `s2`), Decide must test/enforce the run's tail `s2` (via
    // `facing_end`) rather than emitting `s1 LEFT_TO_RIGHT b`.
    use geometry::Rect;
    use graph_rust_proto::ledare::routing::{
        Junction, Pin, Segment, Via, node::Kind as NodeKind, pin::NativeArea,
        segment::Direction as SegDir,
    };
    use request::Request;

    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "l1".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
                Layer {
                    name: "l2".into(),
                    min_width_nm: 40,
                    min_space_nm: 50,
                    ..Default::default()
                },
            ],
            metals: vec!["l1".into(), "l2".into()],
            cuts: vec![Cut {
                name: "v12".into(),
                below: vec!["l1".into()],
                above: "l2".into(),
                size_nm: 20,
                space_nm: 20,
                ..Default::default()
            }],
            rules: vec![
                Rule {
                    layer: "l1".into(),
                    other: "v12".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
                Rule {
                    layer: "l2".into(),
                    other: "v12".into(),
                    enclosure_nm: Some(10),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let tech = Tech::new(pdk.clone()).expect("synthetic straight-run tech");

    let run_case = |pb_x1: i64| {
        let mut pins = Ordered::new();
        pins.insert(
            "p_start".into(),
            Shape::new("l1", Rect::checked(0, 0, 40, 40).unwrap(), "na"),
        );
        pins.insert(
            "p_mid_l2".into(),
            Shape::new("l2", Rect::checked(10, 200, 50, 240).unwrap(), "na"),
        );
        pins.insert(
            "p_end".into(),
            Shape::new("l1", Rect::checked(260, 0, 300, 40).unwrap(), "na"),
        );
        pins.insert(
            "pb_bot".into(),
            Shape::new("l1", Rect::checked(150, -200, pb_x1, -160).unwrap(), "nb"),
        );
        pins.insert(
            "pb_right".into(),
            Shape::new("l1", Rect::checked(600, 0, 640, 40).unwrap(), "nb"),
        );
        let pin_node = |name: &str| Node {
            kind: Some(NodeKind::Pin(Box::new(Pin {
                name: name.into(),
                source: name.into(),
                native_area: EnumValue::from(NativeArea::OFF),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let graph = Graph {
            nodes: vec![
                pin_node("p_start"),
                pin_node("p_mid_l2"),
                pin_node("p_end"),
                pin_node("pb_bot"),
                pin_node("pb_right"),
                Node {
                    kind: Some(NodeKind::Via(Box::new(Via {
                        name: "v_mid".into(),
                        bottom: "l1".into(),
                        top: "l2".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(NodeKind::Junction(Box::new(Junction {
                        name: "b".into(),
                        layer: "l1".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![
                Segment {
                    name: "s1".into(),
                    layer: "l1".into(),
                    start: "p_start".into(),
                    end: "v_mid".into(),
                    direction: EnumValue::from(SegDir::RIGHT),
                    width: 40,
                    ..Default::default()
                },
                Segment {
                    name: "s2".into(),
                    layer: "l1".into(),
                    start: "v_mid".into(),
                    end: "p_end".into(),
                    direction: EnumValue::from(SegDir::RIGHT),
                    width: 40,
                    ..Default::default()
                },
                Segment {
                    name: "s_mid_up".into(),
                    layer: "l2".into(),
                    start: "v_mid".into(),
                    end: "p_mid_l2".into(),
                    direction: EnumValue::from(SegDir::UP),
                    width: 40,
                    ..Default::default()
                },
                Segment {
                    name: "sb_up".into(),
                    layer: "l1".into(),
                    start: "pb_bot".into(),
                    end: "b".into(),
                    direction: EnumValue::from(SegDir::UP),
                    width: 40,
                    ..Default::default()
                },
                Segment {
                    name: "sb_right".into(),
                    layer: "l1".into(),
                    start: "b".into(),
                    end: "pb_right".into(),
                    direction: EnumValue::from(SegDir::RIGHT),
                    width: 40,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let req = Request {
            rules: pdk.clone(),
            circuit: request::Circuit {
                name: "test".into(),
                module: Default::default(),
                edges: Ordered::new(),
                cut: false,
            },
            stated: Vec::new(),
            placed: request::Placed {
                shapes: Vec::new(),
                extent: None,
                abutting: BTreeSet::new(),
                pin_positions: Ordered::new(),
                matched_terminals: HashSet::new(),
                frozen: false,
                native_rows: None,
                bound_lines: Vec::new(),
            },
            graph: graph.clone(),
            pins: pins.clone(),
            objects: None,
            widen: false,
            completion: request::Rule::Rule,
            parts: Default::default(),
        };
        let objects = Ordered::new();
        let mut read = reading::read(&req, &graph, &pins, Some(&objects), &tech).expect("read");
        let held_rows =
            reading::rows_held(&req, &read.graph, &pins, &read.objects, true).expect("rows");
        let mut asm = graph_footprints::assembled(
            &mut read,
            &held_rows,
            &pins,
            &[],
            None,
            true,
            false,
            false,
            None,
            metric::Native,
        )
        .expect("assembled");
        // Verify merged physical footprint of `[s1, s2]` is owned by `s1` and
        // spans [0, 300], while `own["s1"]` alone only reaches x1 = 50.
        let run_phys: Vec<(Footprint, bool)> = asm
            .footprints
            .iter()
            .filter(|f| f.object() == "s1")
            .map(|f| (f.clone(), false))
            .collect();
        let run_phys_boxes = precompute_boxes(&mut asm.constraints, &run_phys).expect("run phys");
        assert_eq!(
            run_phys_boxes.iter().filter_map(|b| b[2].1).max(),
            Some(300)
        );
        let mut a_items = BTreeSet::from(["s1".into()]);
        let a_run_ends = run_ends_of(&asm.read.runs, &mut a_items);
        assert_eq!(a_run_ends.get("s1"), Some(&("s2".to_string(), true)));
        let a_ord = own_order_shapes(&asm.order_spaces, &a_items);
        let a_ord_boxes = precompute_boxes(&mut asm.constraints, &a_ord).expect("a ord");
        let s1_own_x1 = a_ord
            .iter()
            .zip(&a_ord_boxes)
            .filter(|((f, _), _)| f.object() == "s1")
            .filter_map(|(_, b)| b[2].1)
            .max();
        assert_eq!(s1_own_x1, Some(50), "s1 own footprint ends at x = 50");
        let b_ord = own_order_shapes(&asm.order_spaces, &BTreeSet::from(["b".into()]));
        let b_ord_boxes = precompute_boxes(&mut asm.constraints, &b_ord).expect("b ord");
        let no_runs = Ordered::new();
        let spacing = Spacing {
            tech: &tech,
            spaced: &asm.read.spaced,
        };
        let clusters = Clusters::default();
        let widths = &asm.order_spaces.widths;
        let mut c = asm.constraints.copy_of_differences();
        for g in ["$site.s1.0", "$site.s2.0"] {
            c.add_row(row(vec![(g.into(), 1)], 1, Some(1), "active", &[], "", "").expect("row"));
        }
        c.objective.insert("b.x".into(), 1);
        let first = Side {
            guard: "$site.s1.0",
            site: "s1",
            shapes: run_phys.iter().map(|(f, r)| (f, *r)).collect(),
            boxes: &run_phys_boxes,
            order_shapes: a_ord.iter().map(|(f, r)| (f, *r)).collect(),
            order_boxes: &a_ord_boxes,
            run_ends: &a_run_ends,
            clusters: &clusters,
            widths,
        };
        let second = Side {
            guard: "$site.s2.0",
            site: "s2",
            shapes: b_ord.iter().map(|(f, r)| (f, *r)).collect(),
            boxes: &b_ord_boxes,
            order_shapes: b_ord.iter().map(|(f, r)| (f, *r)).collect(),
            order_boxes: &b_ord_boxes,
            run_ends: &no_runs,
            clusters: &clusters,
            widths,
        };
        let mut out = Ordering::default();
        cross_held(&mut c, &spacing, &first, &second, &clusters, &mut out).expect("cross_held");
        let decide_res = c.solve().map(|v| v.into_iter().collect::<HashMap<_, _>>());
        let emitted: Vec<SpatialOrder> = out.taken.into_iter().map(|t| t.order).collect();
        let draw_res = emitted.first().map(|order| {
            let diffs = graph_rows::order_differences(&asm.order_spaces, order, "draw")
                .expect("draw diffs");
            let mut draw_c = asm.constraints.copy_of_differences();
            for d in &diffs {
                draw_c
                    .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")
                    .expect("draw diff");
            }
            if let Ok(ref pts) = decide_res {
                let bx = pts["b.x"];
                draw_c
                    .add("$zero", "b.x", bx, "at decide", &[], "")
                    .expect("pin bx");
                draw_c
                    .add("b.x", "$zero", -bx, "at decide", &[], "")
                    .expect("pin bx");
            }
            draw_c.solve()
        });
        (emitted, decide_res, draw_res)
    };

    // Case 1: pb_bot in [150, 190] => b.x = 170, b.x0 = 150 (clears s1 at 50
    // but overlaps s2 at 10..300). Decide must bar coexistence instead of
    // emitting `s1 LEFT_TO_RIGHT b`.
    let (emitted_overlap, decide_overlap, _) = run_case(190);
    assert!(
        emitted_overlap.is_empty(),
        "Decide must not emit an order using head s1 when b overlaps tail s2: {emitted_overlap:?}"
    );
    assert!(
        decide_overlap.is_err(),
        "Decide must reject coexistence when b at x0=150 overlaps s2"
    );

    // Case 2: pb_bot in [150, 440] => b.x in [170, 420], b.x0 in [150, 400].
    // Decide must emit `s2 LEFT_TO_RIGHT b` (naming tail `s2`), solve
    // b.x = 370 (b.x0 = 350 = 300 + 50), and Draw must accept it.
    let (emitted_wide, decide_wide, draw_wide) = run_case(440);
    assert_eq!(emitted_wide.len(), 1);
    assert_eq!(
        emitted_wide[0].direction.as_known(),
        Some(Direction::LEFT_TO_RIGHT)
    );
    assert_eq!(
        emitted_wide[0].items,
        vec!["s2".to_string(), "b".to_string()],
        "LEFT_TO_RIGHT with straight run [s1, s2] first must name its facing tail s2"
    );
    let pts = decide_wide.expect("Decide solves wide straight-run case");
    assert_eq!(
        pts["b.x"], 370,
        "Decide must place b past s2's right edge 300 + 50 space (b.x = 370)"
    );
    draw_wide
        .expect("emitted order")
        .expect("Draw must accept Decide's solved point");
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
        order_shapes: Vec::new(),
        run_ends: Ordered::new(),
        choices: Vec::new(),
        coupled: Vec::new(),
        dropped_base_choices: BTreeSet::new(),
        dropped_base_cuts: Ordered::new(),
        partial_base_option_rows: Ordered::new(),
        partial_base_option_dropped: Ordered::new(),
        changed_base_vias: BTreeSet::new(),
        changed_base_cuts: Ordered::new(),
        priv_edges: Vec::new(),
        priv_vias: Vec::new(),
        own_segments: Vec::new(),
        own_alias: Ordered::new(),
        base_joined_layers: Ordered::new(),
        changed_order_extents: Ordered::new(),
        changed_order_own: Ordered::new(),
        changed_order_rooms: Ordered::new(),
        changed_order_widened: Ordered::new(),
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
        base_orders: Vec::new(),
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

#[test]
fn cross_clusters_selects_single_column_and_rectangular_arrays_across_orbits() {
    // Orbit 0 owns a 3x4 (12-cut) via and orbit 1 owns a 1x4 (4-cut) via
    // within reach on an arrayed cut layer (n = 4, n*n = 16). Because
    // `is_block` admits single-column multi-cut arrays, `cross_clusters` must
    // select and guard their pair across orbits.
    let tech = synthetic_arrayed_cut_tech();
    let grid_cuts = |owner: &str, vx: &str, vy: &str, cols: i128, rows: i128| -> Vec<Footprint> {
        let mut out = Vec::new();
        for c in 0..cols {
            for r in 0..rows {
                let x = c * 520;
                let y = r * 520;
                out.push(Footprint {
                    owner: owner.into(),
                    layer: "via2".into(),
                    net: "n".into(),
                    x0: Expr::new(vx, x),
                    y0: Expr::new(vy, y),
                    x1: Expr::new(vx, x + 260),
                    y1: Expr::new(vy, y + 260),
                    joins: BTreeSet::from([owner.into()]),
                    of: Vec::new(),
                });
            }
        }
        out
    };
    let mut constraints =
        Constraints::new(5, &[("w.x", 0), ("w.y", 0), ("s.y", 0)], metric::Native);
    // `s.x` can move freely in [1580, 2100] (gap from `w`'s right edge 1300 is
    // 280..800 nm, crossing reach = 540 nm).
    constraints
        .add("$zero", "s.x", 1580, "min", &[], "")
        .unwrap();
    constraints
        .add("s.x", "$zero", -2100, "max", &[], "")
        .unwrap();
    let mut uncond_probe = constraints.copy_of_differences();
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "slim",
            "s",
            grid_cuts("s", "s.x", "s.y", 1, 4),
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
        &[],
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
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let pair = (
        "via2".to_string(),
        BTreeSet::from(["s".to_string(), "w".to_string()]),
    );
    assert!(
        projected.pairs.contains(&pair),
        "3x4 + 1x4 across orbits must project into clusters.pairs: {:?}",
        projected.pairs
    );
    assert!(
        cross_cl.held.pairs.contains(&pair),
        "cross_clusters must record distinct-orbit (w, s) in held.pairs for cross_held: {:?}",
        cross_cl.held.pairs
    );
}

#[test]
fn cross_clusters_selects_mixed_block_component_near_completion_with_single_cut() {
    // Orbit 0 owns a 3x4 (12-cut) block, orbit 1 owns a 1x3 (3-cut) block
    // within reach of orbit 0, and base owns a 1x1 (1-cut) via within reach of
    // orbit 1 (total 16 cuts). Near-completion discovery in `cross_clusters`
    // must select and project both `(w, m)` and `(m, s)`.
    let tech = synthetic_arrayed_cut_tech();
    let grid_cuts = |owner: &str, vx: &str, vy: &str, cols: i128, rows: i128| -> Vec<Footprint> {
        let mut out = Vec::new();
        for c in 0..cols {
            for r in 0..rows {
                let x = c * 520;
                let y = r * 520;
                out.push(Footprint {
                    owner: owner.into(),
                    layer: "via2".into(),
                    net: "n".into(),
                    x0: Expr::new(vx, x),
                    y0: Expr::new(vy, y),
                    x1: Expr::new(vx, x + 260),
                    y1: Expr::new(vy, y + 260),
                    joins: BTreeSet::from([owner.into()]),
                    of: Vec::new(),
                });
            }
        }
        out
    };
    let mut constraints = Constraints::new(
        5,
        &[("w.x", 0), ("w.y", 0), ("m.y", 0), ("s.y", 0)],
        metric::Native,
    );
    // `w` right edge is 1300; `m.x` in [1600, 2000] (gap 300..700); `s.x` in
    // [2160, 2600] (gap from `m` right edge `m.x+260` can be <= 300).
    constraints
        .add("$zero", "m.x", 1600, "m min", &[], "")
        .unwrap();
    constraints
        .add("m.x", "$zero", -2000, "m max", &[], "")
        .unwrap();
    constraints
        .add("$zero", "s.x", 2160, "s min", &[], "")
        .unwrap();
    constraints
        .add("s.x", "$zero", -2600, "s max", &[], "")
        .unwrap();
    let mut uncond_probe = constraints.copy_of_differences();
    let base_footprints = grid_cuts("s", "s.x", "s.y", 1, 1);
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "mid",
            "m",
            grid_cuts("m", "m.x", "m.y", 1, 3),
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
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let wm = (
        "via2".to_string(),
        BTreeSet::from(["m".to_string(), "w".to_string()]),
    );
    let ms = (
        "via2".to_string(),
        BTreeSet::from(["m".to_string(), "s".to_string()]),
    );
    assert!(
        projected.pairs.contains(&wm) && projected.pairs.contains(&ms),
        "3x4 + 1x3 + 1x1 across orbits must project both (w, m) and (m, s): {:?}",
        projected.pairs
    );
}

#[test]
fn cross_clusters_selects_single_cut_bridging_two_orbit_blocks() {
    // Orbit 0 owns a 3x4 (12-cut) block `w`, orbit 1 owns a 1x3 (3-cut) block
    // `m` separated past `reach` from `w`, and base owns a 1x1 via `b` between
    // them within reach of both (3x4 + 1x1 + 1x3 = 16 cuts). `cross_clusters`
    // must discover the single-cut bridge and project both `(w, b)` and `(m, b)`.
    let tech = synthetic_arrayed_cut_tech();
    let grid_cuts = |owner: &str, vx: &str, vy: &str, cols: i128, rows: i128| -> Vec<Footprint> {
        let mut out = Vec::new();
        for c in 0..cols {
            for r in 0..rows {
                let x = c * 520;
                let y = r * 520;
                out.push(Footprint {
                    owner: owner.into(),
                    layer: "via2".into(),
                    net: "n".into(),
                    x0: Expr::new(vx, x),
                    y0: Expr::new(vy, y),
                    x1: Expr::new(vx, x + 260),
                    y1: Expr::new(vy, y + 260),
                    joins: BTreeSet::from([owner.into()]),
                    of: Vec::new(),
                });
            }
        }
        out
    };
    // `w` right edge is 1300; `b` sits at x=1700 (cut [1700, 1960], grown
    // [1440, 2220], within 400 of `w`); `m` sits at x=2360 (gap from `w` =
    // 1060 > 405, gap from `b` = 400 <= reach, within bridge_space = 1585).
    let mut constraints = Constraints::new(
        5,
        &[
            ("w.x", 0),
            ("w.y", 0),
            ("b.x", 1700),
            ("b.y", 0),
            ("m.x", 2360),
            ("m.y", 0),
        ],
        metric::Native,
    );
    let mut uncond_probe = constraints.copy_of_differences();
    let base_footprints = grid_cuts("b", "b.x", "b.y", 1, 1);
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "mid",
            "m",
            grid_cuts("m", "m.x", "m.y", 1, 3),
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
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let wb = (
        "via2".to_string(),
        BTreeSet::from(["b".to_string(), "w".to_string()]),
    );
    let mb = (
        "via2".to_string(),
        BTreeSet::from(["b".to_string(), "m".to_string()]),
    );
    assert!(
        projected.pairs.contains(&wb) && projected.pairs.contains(&mb),
        "single-cut bridge between orbit blocks must project both (w, b) and (m, b): {:?}",
        projected.pairs
    );
}

#[test]
fn separate_bbox_guarded_never_emits_order_for_unheld_existing_geometry() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let via_fp = pad("v1", "via3", "vref", "v1.x", "v1.y", 100, 100);
    let unheld_fp = pad(UNHELD, "via3", "obs", "$zero", "$zero", 100, 100);
    let named_fp = pad("obj0", "via3", "obs", "$zero", "$zero", 100, 100);
    let open_box: Boxed = [(None, None); 4];
    let fixed_box: Boxed = [
        (Some(-100), Some(-100)),
        (Some(-100), Some(-100)),
        (Some(100), Some(100)),
        (Some(100), Some(100)),
    ];

    let mut out_unheld = Ordering::default();
    separate_bbox_guarded(
        &mut c,
        &via_fp,
        &open_box,
        &unheld_fp,
        &fixed_box,
        405,
        None,
        &[],
        &["v1".into(), UNHELD.into()],
        &mut out_unheld,
    )
    .expect("separate against unheld");
    // Separation rows are enforced (4 sides + 1 one-hot), but no `SpatialOrder`
    // naming `"existing geometry"` is emitted into `out.taken`.
    assert_eq!(c.sums().len(), 5);
    assert!(out_unheld.taken.is_empty());

    let mut out_named = Ordering::default();
    separate_bbox_guarded(
        &mut c,
        &via_fp,
        &open_box,
        &named_fp,
        &fixed_box,
        405,
        None,
        &[],
        &["v1".into(), "obj0".into()],
        &mut out_named,
    )
    .expect("separate against named object");
    assert_eq!(out_named.taken.len(), 4);
    assert!(
        out_named
            .taken
            .iter()
            .all(|t| t.order.items.contains(&"obj0".to_string()))
    );
}

#[test]
fn hull_and_intersect_boxed_and_anchor_rel_combine_orbit_bounds() {
    let a: Boxed = [
        (Some(100), Some(200)),
        (Some(0), None),
        (Some(300), Some(400)),
        (None, Some(500)),
    ];
    let b: Boxed = [
        (Some(150), Some(250)),
        (Some(50), Some(80)),
        (Some(280), Some(350)),
        (Some(10), Some(600)),
    ];
    assert_eq!(
        hull_boxed(&a, &b),
        [
            (Some(100), Some(250)),
            (Some(0), None),
            (Some(280), Some(400)),
            (None, Some(600)),
        ]
    );
    assert_eq!(
        intersect_boxed(&a, &b),
        [
            (Some(150), Some(200)),
            (Some(50), Some(80)),
            (Some(300), Some(350)),
            (Some(10), Some(500)),
        ]
    );

    let ra = vec![(0, Some(10), Some(50)), (1, Some(0), None)];
    let rb = vec![(0, Some(20), Some(40)), (2, Some(-5), Some(5))];
    assert_eq!(hull_anchor_rel(&ra, &rb), vec![(0, Some(10), Some(50))]);
    let mut dst = vec![(0, Some(10), Some(60))];
    intersect_anchor_rel(&mut dst, &[(0, Some(15), Some(55)), (2, Some(-5), Some(5))]);
    assert_eq!(dst, vec![(0, Some(15), Some(55)), (2, Some(-5), Some(5))]);
}
