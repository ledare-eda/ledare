// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Scene-level tests of what limits a free track up and down: the entities
//! that the view marks as its order-only neighbours, the overlays that it
//! draws for each limit, and where in Proportional they reach
//! (docs/internal/decisions/layout_library.md, "The layout view calls a free item's
//! nearest limit ..."), and the region drawn where it may stand ("The layout
//! view draws where a free item may stand ...").

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::{Expanded, FrameIndex, TrackIndex, WireIndex};
use graph_rust_proto::ledare::routing::{
    Graph, Node, Segment, SpatialOrder, Via, node, segment, spatial_order,
};
use layout_view::scene::{EntityItem, OverlayKind, RangeAxes, Scene};
use lowering_rust_proto::ledare::lowering::{Drawn, DrawnPoint};
use placed_rust_proto::ledare::rows::{Gap, Object, Row, Rows, gap};

fn via(name: &str) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_owned(),
            bottom: "m1".to_owned(),
            top: "m2".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn order(items: &[&str]) -> SpatialOrder {
    SpatialOrder {
        name: "o".to_owned(),
        direction: EnumValue::from(spatial_order::Direction::TOP_TO_BOTTOM),
        items: items.iter().map(|&i| i.to_owned()).collect(),
        ..Default::default()
    }
}

/// Rows `(name, y0)`, each 1200 nm high and 1000 nm wide, top to bottom, with
/// the gaps `stated`.
fn rows(placed: &[(&str, i64)], stated: &[gap::Gap]) -> Rows {
    let mut rows = Rows::default();
    for &(name, y0) in placed {
        rows.rows.push(Row {
            name: name.to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0,
                x1: 1000,
                y1: y0 + 1200,
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    for g in stated {
        rows.stated.push(Gap {
            gap: Some(g.clone()),
            ..Default::default()
        });
    }
    rows
}

/// A stick diagram's track `t`, through via `v`, ordered by `items`.
fn track_ordered(items: &[&str]) -> Expanded {
    let mut graph = Graph::default();
    graph.nodes.push(via("v"));
    graph.orders.push(order(items));
    Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            tracks: vec![TrackIndex {
                label: "t".to_owned(),
                wires: vec![WireIndex {
                    name: "t.a".to_owned(),
                    net: "a".to_owned(),
                    layer: "m2".to_owned(),
                    stops: vec!["v".to_owned()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn render(expanded: &Expanded, rows: &Rows, drawn: &Drawn) -> layout_view::Rendered {
    layout_view::render_all(
        &layout_view::RawInputs {
            title: "limits",
            pdk_name: "demo",
            expanded: Some(&expanded.encode_to_vec()),
            rows_initial: Some(&rows.encode_to_vec()),
            rows_lowered: Some(&rows.encode_to_vec()),
            drawn: Some(&drawn.encode_to_vec()),
            ..Default::default()
        },
        Path::new("limits.stk"),
        true,
        &layout_view::html::Options {
            id: Some("limits".to_owned()),
            height: Some(400),
        },
    )
    .expect("renders")
}

fn entity<'a>(scene: &'a Scene, name: &str, kind: &str) -> (usize, &'a EntityItem) {
    scene
        .entities
        .iter()
        .enumerate()
        .find(|(_, e)| e.name == name && e.kind.contains(kind))
        .unwrap_or_else(|| panic!("no {kind} entity {name}"))
}

/// A limit's overlay: its label and its Proportional end up and down.
type LimitDrawn = (String, f64);

/// The order-only arrows' and the hard limits' labels, with their
/// Proportional ends up and down.
fn limits(e: &EntityItem) -> (Vec<LimitDrawn>, Vec<LimitDrawn>) {
    let mut arrows = Vec::new();
    let mut hard = Vec::new();
    for ov in &e.overlays {
        match ov {
            OverlayKind::OrderArrow { p, label, .. } => arrows.push((label.clone(), p[3])),
            OverlayKind::HardLimit { p, label, .. } => hard.push((label.clone(), p[1])),
            _ => {}
        }
    }
    (arrows, hard)
}

#[test]
fn rows_at_a_gap_that_can_widen_are_order_only_neighbours() {
    let rows = rows(&[("upper", 2000), ("lower", 0)], &[gap::Gap::AtLeast(0)]);
    let out = render(
        &track_ordered(&["row.upper", "v", "row.lower"]),
        &rows,
        &Drawn::default(),
    );
    let s = &out.scene;
    let (upper, _) = entity(s, "upper", "row");
    let (lower, _) = entity(s, "lower", "row");
    let (_, t) = entity(s, "t", "track");
    assert!(t.nbrs.contains(&upper), "{:?}", t.nbrs);
    assert!(t.nbrs.contains(&lower), "{:?}", t.nbrs);
    let (arrows, hard) = limits(t);
    assert!(hard.is_empty(), "{hard:?}");
    // Each arrow reaches its row's edge as placed: the upper's bottom, the
    // lower's top.
    assert!(
        arrows.contains(&("↑ row upper (order only)".to_owned(), 2000.0)),
        "{arrows:?}"
    );
    assert!(
        arrows.contains(&("↓ row lower (order only)".to_owned(), 1200.0)),
        "{arrows:?}"
    );
}

#[test]
fn rows_at_a_pinned_gap_are_hard_limits_at_the_gap_as_placed() {
    // Stated at 800 nm, placed at 1000 nm, as placement widens a gap.
    let rows = rows(&[("upper", 2200), ("lower", 0)], &[gap::Gap::Nm(800)]);
    let out = render(
        &track_ordered(&["row.upper", "v", "row.lower"]),
        &rows,
        &Drawn::default(),
    );
    let s = &out.scene;
    let (upper, _) = entity(s, "upper", "row");
    let (_, t) = entity(s, "t", "track");
    assert!(!t.nbrs.contains(&upper), "{:?}", t.nbrs);
    let (arrows, hard) = limits(t);
    assert!(arrows.is_empty(), "{arrows:?}");
    assert!(
        hard.contains(&("hard limit: row upper".to_owned(), 2200.0)),
        "{hard:?}"
    );
    let pinned = "pinned at 1000 nm (stated 800 nm)";
    assert!(
        t.left_open.iter().any(|l| l.contains(pinned)),
        "{:?}",
        t.left_open
    );
    let (_, lower) = entity(s, "lower", "row");
    assert!(
        lower.held_by.iter().any(|l| l.contains(pinned)),
        "{:?}",
        lower.held_by
    );
    assert!(out.summary.contains(pinned), "{}", out.summary);
}

#[test]
fn the_only_rows_outward_edge_is_a_hard_limit() {
    // The lowering moves no row of a layout of one row.
    let rows = rows(&[("r", 0)], &[]);
    let out = render(&track_ordered(&["v", "row.r"]), &rows, &Drawn::default());
    let s = &out.scene;
    let (r, _) = entity(s, "r", "row");
    let (_, t) = entity(s, "t", "track");
    assert!(!t.nbrs.contains(&r), "{:?}", t.nbrs);
    let (arrows, hard) = limits(t);
    assert!(arrows.is_empty(), "{arrows:?}");
    assert!(
        hard.contains(&("hard limit: row r".to_owned(), 1200.0)),
        "{hard:?}"
    );
    assert!(
        t.left_open
            .iter()
            .any(|l| l.contains("the layout's only row, which the lowering doesn't move")),
        "{:?}",
        t.left_open
    );
}

#[test]
fn the_top_rows_outward_edge_is_order_only_where_the_row_can_move() {
    // Over two rows at an open gap the top row moves; the bottom one stays.
    let rows = rows(&[("upper", 2000), ("lower", 0)], &[gap::Gap::AtLeast(0)]);
    let out = render(
        &track_ordered(&["v", "row.upper"]),
        &rows,
        &Drawn::default(),
    );
    let s = &out.scene;
    let (upper, _) = entity(s, "upper", "row");
    let (_, t) = entity(s, "t", "track");
    assert!(t.nbrs.contains(&upper), "{:?}", t.nbrs);
    let (arrows, _) = limits(t);
    assert!(
        arrows.contains(&("↓ row upper (order only)".to_owned(), 3200.0)),
        "{arrows:?}"
    );

    let out = render(
        &track_ordered(&["row.lower", "v"]),
        &rows,
        &Drawn::default(),
    );
    let (_, t) = entity(&out.scene, "t", "track");
    let (_, hard) = limits(t);
    assert!(
        hard.contains(&("hard limit: row lower".to_owned(), 0.0)),
        "{hard:?}"
    );
}

#[test]
fn a_solo_lane_is_named_by_its_via_which_the_view_marks_and_reaches() {
    // A procedural layout's horizontal wire a→b, its end a's run down to v,
    // and the wire ordered above v: v's lane holds no wire, so no track
    // entity stands for it.
    let mut graph = Graph::default();
    for n in ["a", "b", "v"] {
        graph.nodes.push(via(n));
    }
    graph.segments.push(Segment {
        name: "w".to_owned(),
        layer: "m2".to_owned(),
        start: "a".to_owned(),
        end: "b".to_owned(),
        direction: EnumValue::from(segment::Direction::RIGHT),
        ..Default::default()
    });
    graph.segments.push(Segment {
        name: "d".to_owned(),
        layer: "m1".to_owned(),
        start: "a".to_owned(),
        end: "v".to_owned(),
        direction: EnumValue::from(segment::Direction::DOWN),
        ..Default::default()
    });
    graph.orders.push(order(&["w", "v"]));
    let expanded = Expanded {
        graph: MessageField::some(graph),
        ..Default::default()
    };
    let point = |name: &str, x: i64, y: i64| DrawnPoint {
        name: name.to_owned(),
        x,
        y,
        ..Default::default()
    };
    let drawn = Drawn {
        points: vec![
            point("a", 0, 2500),
            point("b", 1000, 2500),
            point("v", 0, 1000),
        ],
        ..Default::default()
    };
    let out = render(&expanded, &Rows::default(), &drawn);
    let s = &out.scene;
    let (v, _) = entity(s, "v", "via");
    let (_, t) = s
        .entities
        .iter()
        .enumerate()
        .find(|(_, e)| e.kind.contains("track"))
        .expect("the wire's track");
    assert!(t.nbrs.contains(&v), "{:?}", t.nbrs);
    let (arrows, _) = limits(t);
    assert!(
        arrows.contains(&("↓ v (order only)".to_owned(), 1000.0)),
        "{arrows:?}"
    );
    assert!(
        t.left_open
            .iter()
            .any(|l| l.contains("must stay above via `v`, which the lowering places too")),
        "{:?}",
        t.left_open
    );
}

/// An entity's range overlays: each one's L and P boxes and its directions.
fn ranges(e: &EntityItem) -> Vec<([f64; 4], [f64; 4], RangeAxes)> {
    e.overlays
        .iter()
        .filter_map(|ov| match ov {
            OverlayKind::RangeBand { l, p, axes, .. } => Some((*l, *p, *axes)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_node_fixed_across_gets_one_range_up_and_down_as_wide_as_itself() {
    let (expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let out = render(&expanded, &rows, &Drawn::default());
    let (_, v) = entity(&out.scene, "x@t0", "via");
    let r = ranges(v);
    assert_eq!(r.len(), 1, "{r:?}");
    let (l, p, axes) = r[0];
    assert_eq!(axes, RangeAxes::UpDown);
    // Across, the via's own extent, no pad: an edge that means nothing.
    assert_eq!([l[0], l[2]], [v.l_box[0], v.l_box[2]], "{l:?}");
    assert_eq!([p[0], p[2]], [v.p_box[0], v.p_box[2]], "{p:?}");
    // Up and down, its limits: the cell's edges, to which it is open.
    assert_eq!([l[1], l[3]], [out.scene.cell_l[1], out.scene.cell_l[3]]);
    // A fixed direction draws nothing across, and the inspector says what
    // fixes it.
    assert!(
        !v.overlays.iter().any(|ov| matches!(
            ov,
            OverlayKind::OrderArrow { l, .. } if l[1] == l[3]
        )),
        "no arrow across: {:?}",
        v.overlays
    );
    assert!(
        v.held_by
            .iter()
            .any(|h| h == "Across: Stands on `pair.x.sd.0`, placed by the rows."),
        "{:?}",
        v.held_by
    );
}

#[test]
fn a_node_free_both_ways_gets_one_rectangle_whose_edges_are_its_limits() {
    let rows = rows(&[("upper", 2000), ("lower", 0)], &[gap::Gap::AtLeast(0)]);
    let out = render(
        &track_ordered(&["row.upper", "v", "row.lower"]),
        &rows,
        &Drawn::default(),
    );
    let (_, v) = entity(&out.scene, "v", "via");
    let r = ranges(v);
    assert_eq!(r.len(), 1, "one rectangle, never two crossing bands: {r:?}");
    let (l, p, axes) = r[0];
    assert_eq!(axes, RangeAxes::Both);
    // Up and down, the rows' edges, where its arrows end: the lower's top
    // and the upper's bottom.
    let (arrows, _) = limits(v);
    assert!(arrows.contains(&("↑ row upper (order only)".to_owned(), 2000.0)));
    assert!(arrows.contains(&("↓ row lower (order only)".to_owned(), 1200.0)));
    assert_eq!([p[1], p[3]], [1200.0, 2000.0], "{p:?}");
    // Across, the cell's edges, to which it is open on both sides.
    assert_eq!([l[0], l[2]], [out.scene.cell_l[0], out.scene.cell_l[2]]);

    // Its track, free up and down only, is drawn exactly as long as itself:
    // its one wire runs at its via, at x 0, no pad past it nor short of it.
    let (_, t) = entity(&out.scene, "t", "track");
    let r = ranges(t);
    assert_eq!(r.len(), 1, "{r:?}");
    let (l, _, axes) = r[0];
    assert_eq!(axes, RangeAxes::UpDown);
    let vx = (v.l_box[0] + v.l_box[2]) * 0.5;
    assert_eq!([l[0], l[2]], [vx, vx], "{l:?}");
}

#[test]
fn a_rows_limit_is_its_bound_and_a_node_stands_within_its_region_as_placed() {
    // Each row's bound, which the lowering orders a track's wire against,
    // stands 100 nm within its envelope, top and bottom.
    let mut rows = rows(&[("upper", 2000), ("lower", 0)], &[gap::Gap::AtLeast(0)]);
    for (name, y0) in [("upper", 2000), ("lower", 0)] {
        rows.objects.push(Object {
            name: format!("row.{name}"),
            rect: MessageField::some(Rect {
                x0: 0,
                y0: y0 + 100,
                x1: 1000,
                y1: y0 + 1100,
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    // The via, lowered between them, nearer the lower row's bound than its
    // envelope: below the envelope's top (1200), above the bound's (1100).
    let drawn = Drawn {
        points: vec![DrawnPoint {
            name: "v".to_owned(),
            x: 500,
            y: 1150,
            ..Default::default()
        }],
        ..Default::default()
    };
    let out = render(
        &track_ordered(&["row.upper", "v", "row.lower"]),
        &rows,
        &drawn,
    );
    let (_, v) = entity(&out.scene, "v", "via");
    let (arrows, _) = limits(v);
    assert!(
        arrows.contains(&("↑ row upper (order only)".to_owned(), 2100.0)),
        "{arrows:?}"
    );
    assert!(
        arrows.contains(&("↓ row lower (order only)".to_owned(), 1100.0)),
        "{arrows:?}"
    );
    let r = ranges(v);
    assert_eq!(r.len(), 1, "{r:?}");
    let (_, p, _) = r[0];
    assert_eq!([p[1], p[3]], [1100.0, 2100.0], "{p:?}");
    // It stands within its region as placed.
    let cy = (v.p_box[1] + v.p_box[3]) * 0.5;
    assert_eq!(cy, 1150.0, "{:?}", v.p_box);
    assert!(p[1] <= cy && cy <= p[3], "{cy} in {p:?}");
}

#[test]
fn two_renders_of_a_symmetric_layout_are_equal_and_mirrored() {
    // The minimal row's two contacts mirror each other about their midpoint,
    // so that the folded solve places them as one pair.
    use graph_rust_proto::ledare::routing::{Correspondence, Pair, Pin, correspondence};
    let (mut expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let mut graph = expanded.graph.take().unwrap_or_default();
    graph.nodes.push(Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: "pair.out.sd.1".to_owned(),
            source: "pair.out.sd.1".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let pair = Pair {
        first: "pair.x.sd.0".to_owned(),
        second: "pair.out.sd.1".to_owned(),
        ..Default::default()
    };
    graph.correspondences.push(Correspondence {
        name: "mirror_x".to_owned(),
        pairs: vec![pair.clone()],
        about: MessageField::some(pair),
        transform: EnumValue::from(correspondence::Transform::MIRROR_X),
        ..Default::default()
    });
    expanded.graph = MessageField::some(graph);
    let first = render(&expanded, &rows, &Drawn::default());
    let second = render(&expanded, &rows, &Drawn::default());
    assert_eq!(first.html, second.html);
    assert_eq!(first.summary, second.summary);
    assert!(
        !first.summary.contains("Order Conflicts"),
        "{}",
        first.summary
    );
    assert!(
        first
            .summary
            .contains("0 reversed, 0 off their row's mapping"),
        "{}",
        first.summary
    );
    // The symmetry's axis is drawn, so the folded solve placed it.
    assert_eq!(first.scene.axes.len(), 1, "{:?}", first.scene.axes);
}

#[test]
fn exclude_fill_by_passive_rows_renders_row_entities_and_overlays() {
    use expansion_rust_proto::ledare::stick::FillExclusion;
    let placed = rows(&[("r0", 2000), ("r1", 0)], &[gap::Gap::AtLeast(0)]);
    let expanded = Expanded {
        fill_exclusions: vec![FillExclusion {
            members: Vec::new(),
            rows: vec!["r0".to_owned(), "r1".to_owned()],
            why: "merged capacitor rows".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let out = render(&expanded, &placed, &Drawn::default());
    let st = out
        .scene
        .statements
        .iter()
        .find(|st| st.kind == "exclude_fill")
        .expect("exclude_fill statement");
    assert_eq!(st.title, "exclude_fill(r0, r1)");
    assert_eq!(st.why, "merged capacitor rows");
    assert_eq!(
        st.entities.len(),
        2,
        "both passive rows linked: {:?}",
        st.entities
    );
    assert_eq!(st.overlays.len(), 2, "overlay band for each passive row");
    for &ei in &st.entities {
        assert!(
            !out.scene.entities[ei].statements.is_empty(),
            "row entity links back to exclude_fill statement"
        );
    }
}
