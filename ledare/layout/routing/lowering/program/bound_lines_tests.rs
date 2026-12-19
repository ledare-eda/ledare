// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Step 0 dual-PDK (`gf180mcuD` and `sky130A`) positioning solver prototype
//! experiments and verification tests (`docs/proposals/physical_interface.md`,
//! `docs/proposals/physical_interface_checks.md`).
//!
//! Covers:
//! - Check 1: coordinate frame consistency between `least_gaps` and
//!   `row_places` across `single_cut`, `decide`, `drawing`, `room_of`,
//!   `needed_room`, `site_room_of`, and `Top`/`Bottom`/`Named`/`Links`.
//! - Check 2: `Constraints::summed` / `freed` replay when terms are
//!   temporarily pinned (pinned upper row in a sum, all-pinned sum, later
//!   frame moving in x, order discovery, access bounds, single-cut trial).
//! - All bound-line source forms (single conductor, unequal-width bisector,
//!   free/fixed rail, placed child line, mixed bisectors, all mirror axis
//!   sources matching `strips.rs`, multi-source agreement/disagreement, and
//!   missing/unavailable source diagnostics).
//! - Brute-force grid enumeration feasibility comparison on small grids.
//! - Negative shifts, all 8 orthogonal orientations, off-grid & quarter-nm
//!   residue conflicts, incompatible fixed lines, and disconnected frame groups.
//! - Matched and mismatched ADC preamp analogues with independent `early` wire.
//! - Four-stage comparator analogue (switch, preamp, latch, charge pump),
//!   confirming child solves are never reopened.

use std::collections::{BTreeMap, HashMap};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::{module, port};
use constructions::{Bindings, DIRECT};
use exact::Ordered;
use failures::{Failure, RefusedKind};
use geometry::{Rect, Transform};
use graph_rows::bound_lines::{
    MeasuredLine, measure_midpoint_quarter_nm, measure_term, placed_line_from_child, verify,
};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side as BoundarySide;
use graph_rust_proto::ledare::routing::correspondence::{
    Axis as CorrAxis, Transform as CorrTransform,
};
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::bound_line::Source as BoundSource;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::line_term::Kind as TermKind;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::mirror_source::Kind as MirrorKind;
use metric::{Held, Limits};
use passes::{Lowered, Stopped, drawing, first, needed_room, room_of};
use placed_rust_proto::ledare::rows as placed;
use placed_rust_proto::ledare::rows::__buffa::oneof::align::Align as ProtoAlign;
use placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap as ProtoGap;
use request::{Drawing, LineAxis, LineTerm, Request, RoomRequest};
use results::{Decision, Drawn, Room};
use shapes::Shape;
use tech::Tech;
use traces::Untraced;

#[path = "../testing/request_testing.rs"]
mod request_testing;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

// ---------------------------------------------------------------------------
// Request builders & end-to-end lowering + place_again + verify harness
// ---------------------------------------------------------------------------

fn empty_request(pdk: &str) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    m.pins.clear();
    m.objects = MessageField::none();
    m.stated.clear();
    m.circuit.get_or_insert_default().edges.clear();
    let p = m.placed.get_or_insert_default();
    p.native_rows = MessageField::none();
    p.shapes.clear();
    p.extent = MessageField::none();
    p.abutting.clear();
    p.pin_positions.clear();
    p.matched_terminals.clear();
    p.bound_lines.clear();
    p.frozen = false;
    m.graph = MessageField::some(graph::Graph::default());
    m
}

fn add_net(m: &mut lowering::Request, name: &str) {
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !module.ports.iter().any(|p| p.name == name) {
        module.ports.push(circuit_rust_proto::ledare::Port {
            name: name.into(),
            direction: EnumValue::from(port::Direction::INPUT),
            role: EnumValue::from(port::Role::SIGNAL),
            ..Default::default()
        });
    }
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    if let Some(module::Body::Netlist(netlist)) = &mut module.body
        && !netlist.nets.iter().any(|n| n == name)
    {
        netlist.nets.push(name.into());
        netlist.nets.sort();
    }
}

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn proto_shape(layer: &str, net: &str, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> ShapeMessage {
    ShapeMessage {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn add_pin(
    m: &mut lowering::Request,
    name: &str,
    net: &str,
    layer: &str,
    at: (i64, i64, i64, i64),
) {
    add_net(m, net);
    m.pins.push(placed::Pin {
        name: name.into(),
        shape: MessageField::some(proto_shape(layer, net, at)),
        ..Default::default()
    });
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::pin(
            name,
            name,
            graph::pin::NativeArea::OFF,
        ));
}

fn add_pin_with_source(
    m: &mut lowering::Request,
    node_name: &str,
    source_name: &str,
    net: &str,
    layer: &str,
    at: (i64, i64, i64, i64),
) {
    add_net(m, net);
    if !m.pins.iter().any(|p| p.name == source_name) {
        m.pins.push(placed::Pin {
            name: source_name.into(),
            shape: MessageField::some(proto_shape(layer, net, at)),
            ..Default::default()
        });
    }
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::pin(
            node_name,
            source_name,
            graph::pin::NativeArea::OFF,
        ));
}

fn add_boundary(m: &mut lowering::Request, name: &str, side: BoundarySide, layer: &str) {
    m.graph.get_or_insert_default().nodes.push(graph::Node {
        kind: Some(graph::__buffa::oneof::node::Kind::Boundary(Box::new(
            graph::Boundary {
                name: name.into(),
                side: EnumValue::from(side),
                layer: layer.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
}

fn add_segment(
    m: &mut lowering::Request,
    name: &str,
    layer: &str,
    start: &str,
    end: &str,
    dir: Direction,
    width: i64,
) {
    m.graph
        .get_or_insert_default()
        .segments
        .push(request_testing::segment(
            name, layer, start, end, dir, width, false,
        ));
}

fn add_junction(m: &mut lowering::Request, name: &str, layer: &str) {
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::junction(name, layer, false));
}

fn add_via(
    m: &mut lowering::Request,
    name: &str,
    bottom: &str,
    top: &str,
    at: Option<&str>,
    on: Option<(&str, &str)>,
) {
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::via(name, bottom, top, at, on));
}

fn add_placed_shape(m: &mut lowering::Request, layer: &str, net: &str, at: (i64, i64, i64, i64)) {
    if !net.is_empty() {
        add_net(m, net);
    }
    let s = proto_shape(layer, net, at);
    let p = m.placed.get_or_insert_default();
    p.shapes.push(s);
    let mut x0 = at.0;
    let mut y0 = at.1;
    let mut x1 = at.2;
    let mut y1 = at.3;
    if let Some(ext) = p.extent.as_option() {
        x0 = x0.min(ext.x0);
        y0 = y0.min(ext.y0);
        x1 = x1.max(ext.x1);
        y1 = y1.max(ext.y1);
    }
    p.extent = MessageField::some(proto_rect(x0, y0, x1, y1));
}

fn proto_gap(nm: i64, free: bool) -> placed::Gap {
    placed::Gap {
        gap: Some(if free {
            ProtoGap::AtLeast(nm)
        } else {
            ProtoGap::Nm(nm)
        }),
        ..Default::default()
    }
}

fn term_segment(name: &str) -> lowering::LineTerm {
    lowering::LineTerm {
        kind: Some(TermKind::Segment(name.into())),
        ..Default::default()
    }
}

fn term_node(name: &str) -> lowering::LineTerm {
    lowering::LineTerm {
        kind: Some(TermKind::Node(name.into())),
        ..Default::default()
    }
}

fn term_rail(row: &str) -> lowering::LineTerm {
    lowering::LineTerm {
        kind: Some(TermKind::RailRow(row.into())),
        ..Default::default()
    }
}

fn term_placed(row: &str, frame: &str, local_quarter_nm: i64) -> lowering::LineTerm {
    lowering::LineTerm {
        kind: Some(TermKind::Placed(Box::new(lowering::PlacedLine {
            row: row.into(),
            frame: frame.into(),
            local_quarter_nm,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn bound_single(
    label: &str,
    axis: LineAxis,
    at_nm: i64,
    term: lowering::LineTerm,
) -> lowering::BoundLine {
    lowering::BoundLine {
        label: label.into(),
        axis: EnumValue::from(match axis {
            LineAxis::X => lowering::LineAxis::X,
            LineAxis::Y => lowering::LineAxis::Y,
        }),
        at_nm,
        source: Some(BoundSource::Single(Box::new(term))),
        ..Default::default()
    }
}

fn bound_midpoint(
    label: &str,
    axis: LineAxis,
    at_nm: i64,
    first: lowering::LineTerm,
    second: lowering::LineTerm,
) -> lowering::BoundLine {
    lowering::BoundLine {
        label: label.into(),
        axis: EnumValue::from(match axis {
            LineAxis::X => lowering::LineAxis::X,
            LineAxis::Y => lowering::LineAxis::Y,
        }),
        at_nm,
        source: Some(BoundSource::Midpoint(Box::new(lowering::LineMidpoint {
            first: MessageField::some(first),
            second: MessageField::some(second),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn bound_mirror(
    label: &str,
    axis: LineAxis,
    at_nm: i64,
    name: &str,
    sources: Vec<lowering::MirrorSource>,
) -> lowering::BoundLine {
    lowering::BoundLine {
        label: label.into(),
        axis: EnumValue::from(match axis {
            LineAxis::X => lowering::LineAxis::X,
            LineAxis::Y => lowering::LineAxis::Y,
        }),
        at_nm,
        source: Some(BoundSource::Mirror(Box::new(lowering::MirrorAxis {
            name: name.into(),
            sources,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn shift_rect(r: Rect, dx: i64, dy: i64) -> Rect {
    Rect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy)
}

fn shift_shape(s: &Shape, dx: i64, dy: i64) -> Shape {
    Shape::new(&s.layer, shift_rect(s.rect, dx, dy), &s.net)
}

/// Rigidly apply a `Decision`'s row and frame offsets to `first`'s native rows,
/// base shapes, and pins (the Step 0 equivalent of `place_again`), without
/// reopening any child solve.
fn apply_decision(
    first_req: &Request,
    decision: &Decision,
) -> (
    lowered_rows::Rows,
    Vec<Shape>,
    Option<Rect>,
    Ordered<String, Shape>,
) {
    let original = first_req
        .placed
        .native_rows
        .as_ref()
        .expect("decision requires native rows");
    let mut row_dy: HashMap<String, i64> = HashMap::new();
    for r in &original.rows {
        let new_off = decision
            .row_offsets
            .get(r.name.as_str())
            .copied()
            .unwrap_or(r.offset);
        row_dy.insert(r.name.clone(), new_off - r.offset);
    }
    let mut frame_dx: HashMap<String, i64> = HashMap::new();
    for f in &original.frames {
        let new_off = decision
            .frame_offsets
            .get(f.name.as_str())
            .copied()
            .unwrap_or(f.offset);
        frame_dx.insert(f.name.clone(), new_off - f.offset);
    }
    let delta_for_row = |row_name: &str| -> (i64, i64) {
        let dy = row_dy.get(row_name).copied().unwrap_or(0);
        let dx = original
            .rows
            .iter()
            .find(|r| r.name == row_name)
            .and_then(|r| frame_dx.get(&r.frame).copied())
            .unwrap_or(0);
        (dx, dy)
    };

    let mut moved = original.clone();
    for r in &mut moved.rows {
        let (dx, dy) = delta_for_row(&r.name);
        r.offset += dy;
        r.envelope = shift_rect(r.envelope, dx, dy);
        if let Some(rail) = &mut r.rail {
            rail.shape = shift_shape(&rail.shape, dx, dy);
            rail.region = shift_rect(rail.region, dx, dy);
        }
        for c in &mut r.contacts {
            c.shape = shift_shape(&c.shape, dx, dy);
            c.region = shift_rect(c.region, dx, dy);
        }
    }
    // Rebuild `owners`, `shapes`, `pins`, and `frames`.
    let mut new_owners = Ordered::new();
    for (s, owner) in original.owners.iter() {
        let (dx, dy) = delta_for_row(owner);
        new_owners.insert(shift_shape(s, dx, dy), owner.clone());
    }
    moved.owners = new_owners;

    let mut shape_shift: HashMap<Shape, (i64, i64)> = HashMap::new();
    for (s, owner) in original.owners.iter() {
        shape_shift.insert(s.clone(), delta_for_row(owner));
    }
    moved.shapes = original
        .shapes
        .iter()
        .map(|s| {
            let (dx, dy) = shape_shift.get(s).copied().unwrap_or((0, 0));
            shift_shape(s, dx, dy)
        })
        .collect();

    let mut new_row_pins = Ordered::new();
    for (name, s) in original.pins.iter() {
        let (dx, dy) = original
            .anchors
            .get(name.as_str())
            .map(|row| delta_for_row(row))
            .unwrap_or((0, 0));
        new_row_pins.insert(name.clone(), shift_shape(s, dx, dy));
    }
    moved.pins = new_row_pins;

    for f in &mut moved.frames {
        let dx = frame_dx.get(&f.name).copied().unwrap_or(0);
        f.offset += dx;
        let envs: Vec<Rect> = moved
            .rows
            .iter()
            .filter(|r| r.frame == f.name)
            .map(|r| r.envelope)
            .collect();
        f.shapes = f
            .shapes
            .iter()
            .map(|s| {
                let (sdx, sdy) = shape_shift.get(s).copied().unwrap_or((dx, 0));
                shift_shape(s, sdx, sdy)
            })
            .collect();
        if let Some(env) = Rect::bounding(envs) {
            f.envelope = env;
        } else {
            f.envelope = shift_rect(f.envelope, dx, 0);
        }
        let ext_rects = std::iter::once(f.envelope).chain(f.shapes.iter().map(|s| s.rect));
        f.extent = Rect::bounding(ext_rects).unwrap_or(f.envelope);
    }

    let moved_base_shapes: Vec<Shape> = first_req
        .placed
        .shapes
        .iter()
        .map(|s| {
            let (dx, dy) = shape_shift.get(s).copied().unwrap_or((0, 0));
            shift_shape(s, dx, dy)
        })
        .collect();
    let moved_extent = Rect::bounding(moved_base_shapes.iter().map(|s| s.rect));

    let mut moved_pins = Ordered::new();
    for (name, s) in first_req.pins.iter() {
        let (dx, dy) = original
            .anchors
            .get(name.as_str())
            .map(|row| delta_for_row(row))
            .unwrap_or((0, 0));
        moved_pins.insert(name.clone(), shift_shape(s, dx, dy));
    }
    (moved, moved_base_shapes, moved_extent, moved_pins)
}

#[derive(Debug)]
struct FullResult {
    drawn: Drawn,
    decision: Option<Decision>,
    final_rows: Option<lowered_rows::Rows>,
    verified: Vec<MeasuredLine>,
}

fn failure_of(stopped: &Stopped) -> &Failure {
    let Stopped::Failed(f) = stopped;
    f
}

/// Run the full `first -> (place_again + drawing) -> independent post-draw verify`
/// pipeline on `proto_req`.
fn lower_and_verify(proto_req: &lowering::Request) -> Result<FullResult, Stopped> {
    let req = messages::request_of_message(proto_req).expect("valid lowering request");
    match first(&req, Limits::DEFAULT, &mut Untraced)? {
        Lowered::Drawn(drawn) => {
            let drawn = *drawn;
            let verified = verify(
                &req.placed.bound_lines,
                &req.graph,
                &drawn,
                req.placed.native_rows.as_ref(),
                &req.pins,
            )
            .expect("independent post-draw bound-line verification");
            Ok(FullResult {
                drawn,
                decision: None,
                final_rows: req.placed.native_rows.clone(),
                verified,
            })
        }
        Lowered::Decision(decision) => {
            let decision = *decision;
            let (moved_rows, moved_shapes, moved_extent, moved_pins) =
                apply_decision(&req, &decision);
            let mut draw_first = req.clone();
            draw_first.pins = moved_pins.clone();
            let draw_req = Drawing {
                first: draw_first,
                decision: decision.clone(),
                native_rows: moved_rows.clone(),
                shapes: moved_shapes,
                extent: moved_extent,
            };
            let drawn = match drawing(&draw_req, Limits::DEFAULT, &mut Untraced)? {
                Lowered::Drawn(d) => *d,
                other => panic!("drawing did not draw: {other:?}"),
            };
            let verified = verify(
                &req.placed.bound_lines,
                &req.graph,
                &drawn,
                Some(&moved_rows),
                &moved_pins,
            )
            .expect("independent post-draw bound-line verification after redraw");
            Ok(FullResult {
                drawn,
                decision: Some(decision),
                final_rows: Some(moved_rows),
                verified,
            })
        }
        other => panic!("unexpected first result: {other:?}"),
    }
}

/// Ask `room_of` for a failed `first` request (returns `Room`).
fn room_for_failed(proto_req: &lowering::Request) -> (Stopped, Option<Room>) {
    let req = messages::request_of_message(proto_req).expect("valid lowering request");
    let stopped = first(&req, Limits::DEFAULT, &mut Untraced).expect_err("expected failure");
    let room = match failure_of(&stopped) {
        Failure::Constraint(cf) => cf.conflict.as_ref().and_then(|conflict| {
            let room_req = RoomRequest {
                request: req,
                conflict: conflict.clone(),
                orders: cf.orders.clone(),
                crossings: cf.crossings.clone().unwrap_or_default(),
            };
            match room_of(&room_req, Limits::DEFAULT, &mut Untraced)
                .expect("room_of runs without fault")
            {
                Lowered::Room(r) => Some(*r),
                Lowered::NoRoom => None,
                other => panic!("unexpected room_of result: {other:?}"),
            }
        }),
        _ => None,
    };
    (stopped, room)
}

/// Ask `needed_room` directly on a request.
fn needed_room_for(proto_req: &lowering::Request) -> Option<Room> {
    let req = messages::request_of_message(proto_req).expect("valid lowering request");
    match needed_room(&req, Limits::DEFAULT, &mut Untraced).expect("needed_room runs without fault")
    {
        Lowered::Room(r) => Some(*r),
        Lowered::NoRoom => None,
        other => panic!("unexpected needed_room result: {other:?}"),
    }
}

/// Helper to build a two-frame stack with a free (or pinned) gap below a
/// middle rail `left_mid` in frame `left` and a second frame `right` aligned
/// to `left_mid` under `Align::Named` or `Align::Links` (or `Top` / `Bottom`).
fn build_two_frame_middle_rail(
    pdk: &str,
    align_mode: &str,
    lower_gap_free: bool,
    with_site: bool,
) -> lowering::Request {
    let mut m = empty_request(pdk);
    add_net(&mut m, "vss");
    add_net(&mut m, "vdd");
    add_net(&mut m, "mid_net");
    add_net(&mut m, "sig");

    // Frame `left` (x = 0..1600):
    //   left_top: offset 3200, envelope y = 3200..4000
    //   left_mid: offset 1600, envelope y = 1600..2400, rail y = 1700..2300 (centre 2000)
    //   left_bot: offset 0,    envelope y = 0..800,     rail y = 100..700   (centre 400)
    // Frame `right` (x = 3400..5000):
    //   right_mid: offset 1600, envelope y = 1600..2400, rail y = 1700..2300 (centre 2000)
    //   right_bot: offset 0,    envelope y = 0..800
    // Gaps (envelope-to-envelope):
    //   left_top..left_mid = 800, left_mid..left_bot = 800, right_mid..right_bot = 800.
    // Rails are 600 nm tall (exceeding both sky130A and gf180mcuD m1 via pads).
    let left_mid_rail = proto_shape("m1", "mid_net", (0, 1700, 1600, 2300));
    let left_bot_rail = proto_shape("m1", "vss", (0, 100, 1600, 700));
    let right_mid_rail = proto_shape("m1", "mid_net", (3400, 1700, 5000, 2300));
    let left_top_pin = proto_shape("m1", "vdd", (200, 3300, 1000, 3900));
    let right_bot_pin = proto_shape("m1", "sig", (3600, 100, 4400, 700));

    let shapes = vec![
        left_top_pin.clone(),
        left_mid_rail.clone(),
        left_bot_rail.clone(),
        right_mid_rail.clone(),
        right_bot_pin.clone(),
    ];
    let owners = vec![
        placed::Owner {
            shape: 0,
            row: "left_top".into(),
            ..Default::default()
        },
        placed::Owner {
            shape: 1,
            row: "left_mid".into(),
            ..Default::default()
        },
        placed::Owner {
            shape: 2,
            row: "left_bot".into(),
            ..Default::default()
        },
        placed::Owner {
            shape: 3,
            row: "right_mid".into(),
            ..Default::default()
        },
        placed::Owner {
            shape: 4,
            row: "right_bot".into(),
            ..Default::default()
        },
    ];

    let align = match align_mode {
        "named" => ProtoAlign::Rows(Box::new(placed::align::Named {
            rows: vec!["left_mid".into(), "right_mid".into()],
            ..Default::default()
        })),
        "links" => ProtoAlign::Links(Box::new(placed::align::Links {
            links: vec![placed::align::Link {
                frame: 1,
                reference: 0,
                row: "right_mid".into(),
                ref_row: "left_mid".into(),
                ..Default::default()
            }],
            ..Default::default()
        })),
        "top" => ProtoAlign::Side(EnumValue::from(placed::align::Side::TOP)),
        "bottom" => ProtoAlign::Side(EnumValue::from(placed::align::Side::BOTTOM)),
        other => panic!("unknown align_mode {other}"),
    };

    let rows = placed::Rows {
        rows: vec![
            placed::Row {
                name: "left_top".into(),
                frame: "left".into(),
                offset: 3200,
                envelope: MessageField::some(proto_rect(0, 3200, 1600, 4000)),
                ..Default::default()
            },
            placed::Row {
                name: "left_mid".into(),
                frame: "left".into(),
                offset: 1600,
                envelope: MessageField::some(proto_rect(0, 1600, 1600, 2400)),
                rail: MessageField::some(placed::Contact {
                    name: "left_mid.rail".into(),
                    shape: MessageField::some(left_mid_rail.clone()),
                    region: MessageField::some(proto_rect(0, 1700, 1600, 2300)),
                    kind: EnumValue::from(placed::contact::Kind::RAIL),
                    ..Default::default()
                }),
                ..Default::default()
            },
            placed::Row {
                name: "left_bot".into(),
                frame: "left".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(0, 0, 1600, 800)),
                rail: MessageField::some(placed::Contact {
                    name: "left_bot.rail".into(),
                    shape: MessageField::some(left_bot_rail.clone()),
                    region: MessageField::some(proto_rect(0, 100, 1600, 700)),
                    kind: EnumValue::from(placed::contact::Kind::RAIL),
                    ..Default::default()
                }),
                ..Default::default()
            },
            placed::Row {
                name: "right_mid".into(),
                frame: "right".into(),
                offset: 1600,
                envelope: MessageField::some(proto_rect(3400, 1600, 5000, 2400)),
                rail: MessageField::some(placed::Contact {
                    name: "right_mid.rail".into(),
                    shape: MessageField::some(right_mid_rail.clone()),
                    region: MessageField::some(proto_rect(3400, 1700, 5000, 2300)),
                    kind: EnumValue::from(placed::contact::Kind::RAIL),
                    ..Default::default()
                }),
                ..Default::default()
            },
            placed::Row {
                name: "right_bot".into(),
                frame: "right".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(3400, 0, 5000, 800)),
                ..Default::default()
            },
        ],
        frames: vec![
            placed::Frame {
                name: "left".into(),
                rows: vec!["left_top".into(), "left_mid".into(), "left_bot".into()],
                offset: 0,
                envelope: MessageField::some(proto_rect(0, 0, 1600, 4000)),
                extent: MessageField::some(proto_rect(0, 0, 1600, 4000)),
                shapes: vec![
                    left_top_pin.clone(),
                    left_mid_rail.clone(),
                    left_bot_rail.clone(),
                ],
                ..Default::default()
            },
            placed::Frame {
                name: "right".into(),
                rows: vec!["right_mid".into(), "right_bot".into()],
                offset: 3400,
                envelope: MessageField::some(proto_rect(3400, 0, 5000, 2400)),
                extent: MessageField::some(proto_rect(3400, 0, 5000, 2400)),
                shapes: vec![right_mid_rail.clone(), right_bot_pin.clone()],
                ..Default::default()
            },
        ],
        pins: vec![
            placed::Pin {
                name: "left_mid.rail".into(),
                shape: MessageField::some(left_mid_rail.clone()),
                ..Default::default()
            },
            placed::Pin {
                name: "right_mid.rail".into(),
                shape: MessageField::some(right_mid_rail.clone()),
                ..Default::default()
            },
            placed::Pin {
                name: "left_top.pin".into(),
                shape: MessageField::some(left_top_pin.clone()),
                ..Default::default()
            },
            placed::Pin {
                name: "right_bot.pin".into(),
                shape: MessageField::some(right_bot_pin.clone()),
                ..Default::default()
            },
        ],
        anchors: vec![
            placed::Anchor {
                name: "left_mid.rail".into(),
                row: "left_mid".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "right_mid.rail".into(),
                row: "right_mid".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "left_top.pin".into(),
                row: "left_top".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "right_bot.pin".into(),
                row: "right_bot".into(),
                ..Default::default()
            },
        ],
        owners,
        shapes: shapes.clone(),
        least: vec![800, 800, 800],
        stated: vec![
            proto_gap(800, true),
            proto_gap(800, lower_gap_free),
            proto_gap(800, true),
        ],
        frame_gaps: vec![proto_gap(1800, true)],
        align: MessageField::some(placed::Align {
            align: Some(align),
            ..Default::default()
        }),
        ..Default::default()
    };

    let p = m.placed.get_or_insert_default();
    p.native_rows = MessageField::some(rows);
    p.shapes = shapes;
    p.extent = MessageField::some(proto_rect(0, 0, 5000, 4000));

    // A routed wire on m2 bridging `left_mid.rail` (via m1->m2, stated single cut
    // so `single_cut`, `decide`, `room_of`, and `needed_room` share the exact same
    // pad geometry) to a RIGHT boundary `b_out`.
    add_pin_with_source(
        &mut m,
        "p_lmid",
        "left_mid.rail",
        "mid_net",
        "m1",
        (0, 1700, 1600, 2300),
    );
    add_via(&mut m, "v_lmid", "m1", "m2", Some("p_lmid"), None);
    m.stated.push(statements_rust_proto::ledare::Statement {
        kind: Some(
            statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(Box::new(
                parameters_rust_proto::ledare::SingleCuts {
                    nets: vec!["mid_net".into()],
                    at: vec!["v_lmid".into()],
                    why: Some("hold via at one cut for stage-to-stage room parity".into()),
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    });
    add_boundary(&mut m, "b_out", BoundarySide::RIGHT, "m2");
    add_segment(
        &mut m,
        "w_mid",
        "m2",
        "v_lmid",
        "b_out",
        Direction::RIGHT,
        0,
    );

    if with_site {
        // Add an independent `DIRECT` site on `sig` well above frame `left` even after widening
        // so `site_decide` and `site_room_of` exercise the site lowering path too.
        add_pin(&mut m, "s_up", "sig", "m1", (200, 7200, 1000, 7800));
        add_pin(&mut m, "s_lo", "sig", "m1", (200, 6000, 1000, 6600));
        let fam = constructions::family(DIRECT).expect("direct family");
        let b = Bindings::new(
            "site_sig",
            "sig",
            &[
                ("upper_pin", "s_up"),
                ("lower_pin", "s_lo"),
                ("escape", "m1"),
                ("wire", "m2"),
            ],
        );
        let site = constructions::site(fam, &b).expect("direct site");
        m.graph.get_or_insert_default().sites.push(site);
    }

    m
}

// ---------------------------------------------------------------------------
// 1. Step 0 Check 1: Coordinate frame consistency (`least_gaps` vs `row_places`)
// ---------------------------------------------------------------------------

#[test]
fn check1_aligned_middle_rail_consistency_across_all_stages_both_pdks() {
    for pdk in PDKS {
        for align_mode in ["named", "links"] {
            // Initial `left_mid` rail centre is 2000 nm (`left_mid` offset = 1600, rail 1700..2300).
            // Requesting y = 2600 nm requires raising `left_mid` (and aligned `right_mid`) by +600 nm,
            // widening the lower gap of frame `left` from 800 nm to 1400 nm while keeping
            // `left_bot` anchored at offset 0!
            let target_y = 2600;
            let expected_gaps = vec![800, 1400, 800];

            let variants: [(&str, lowering::BoundLine); 4] = [
                (
                    "track_alone",
                    bound_single("track_y", LineAxis::Y, target_y, term_segment("w_mid")),
                ),
                (
                    "boundary_anchor",
                    bound_single("bound_y", LineAxis::Y, target_y, term_node("b_out")),
                ),
                (
                    "middle_rail",
                    bound_single("rail_y", LineAxis::Y, target_y, term_rail("left_mid")),
                ),
                (
                    "aligned_frame_row",
                    bound_single("aligned_y", LineAxis::Y, target_y, term_rail("right_mid")),
                ),
            ];

            for (kind, line) in &variants {
                // (a) Free lower gap: single-cut -> decide -> redraw -> verify.
                let mut free_req = build_two_frame_middle_rail(pdk, align_mode, true, false);
                free_req.placed.get_or_insert_default().bound_lines = vec![line.clone()];
                let res = lower_and_verify(&free_req)
                    .unwrap_or_else(|e| panic!("{pdk}/{align_mode}/{kind} failed: {e:?}"));
                let dec = res
                    .decision
                    .as_ref()
                    .expect("widening lower gap returns Decision");
                // For `track_alone` and `boundary_anchor`, the wire can sit anywhere inside the
                // 600 nm tall `left_mid.rail` window, so we check `middle_rail` and `aligned_frame_row`
                // for exact +600 nm shift, and for `track_alone`/`boundary_anchor` we check that
                // `decision.gaps == room_of.gaps == needed_room.gaps` identically!
                let decided_gaps = dec.gaps.clone();
                if matches!(*kind, "middle_rail" | "aligned_frame_row") {
                    assert_eq!(
                        decided_gaps, expected_gaps,
                        "{pdk}/{align_mode}/{kind} decision gaps"
                    );
                }
                assert_eq!(
                    res.verified[0].measured_quarter_nm,
                    i128::from(target_y) * 4
                );
                let final_rows = res.final_rows.as_ref().expect("final rows");
                let off = |name: &str| {
                    final_rows
                        .rows
                        .iter()
                        .find(|r| r.name == name)
                        .expect("row")
                        .offset
                };
                assert_eq!(off("left_bot"), 0, "{pdk}/{align_mode}/{kind}");
                assert_eq!(
                    off("left_mid"),
                    off("right_mid"),
                    "{pdk}/{align_mode}/{kind}: aligned middle rows stay level"
                );

                // (b) `needed_room` on the free-gap request AND `room_of` on the pinned-gap
                // request must BOTH recommend the EXACT SAME gaps as `decide`!
                let needed = needed_room_for(&free_req)
                    .unwrap_or_else(|| panic!("{pdk}/{align_mode}/{kind}: needed_room None"));
                let needed_gaps: Vec<i64> = needed
                    .gaps
                    .as_ref()
                    .expect("needed_room gaps")
                    .iter()
                    .map(|g| g.least)
                    .collect();
                assert_eq!(
                    needed_gaps, decided_gaps,
                    "{pdk}/{align_mode}/{kind} needed_room matches decide gaps"
                );

                let mut pinned_req = build_two_frame_middle_rail(pdk, align_mode, false, false);
                pinned_req.placed.get_or_insert_default().bound_lines = vec![line.clone()];
                let (_stopped, room) = room_for_failed(&pinned_req);
                let room = room
                    .unwrap_or_else(|| panic!("{pdk}/{align_mode}/{kind}: room_of returned None"));
                let room_gaps: Vec<i64> = room
                    .gaps
                    .as_ref()
                    .expect("room_of gaps")
                    .iter()
                    .map(|g| g.least)
                    .collect();
                assert_eq!(
                    room_gaps, decided_gaps,
                    "{pdk}/{align_mode}/{kind} room_of matches decide gaps"
                );
            }

            // (c) Site lowering + `site_room_of` consistency on the same middle-rail stack!
            let mut site_free = build_two_frame_middle_rail(pdk, align_mode, true, true);
            site_free.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "site_aligned_y",
                LineAxis::Y,
                target_y,
                term_rail("right_mid"),
            )];
            let site_res = lower_and_verify(&site_free)
                .unwrap_or_else(|e| panic!("{pdk}/{align_mode}/site_free failed: {e:?}"));
            assert_eq!(
                site_res.decision.as_ref().expect("site decision").gaps,
                expected_gaps,
                "{pdk}/{align_mode} site decision gaps"
            );

            let mut site_pinned = build_two_frame_middle_rail(pdk, align_mode, false, true);
            site_pinned.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "site_aligned_y",
                LineAxis::Y,
                target_y,
                term_rail("right_mid"),
            )];
            let (_stopped, site_room) = room_for_failed(&site_pinned);
            let site_room = site_room
                .unwrap_or_else(|| panic!("{pdk}/{align_mode}: site_room_of returned None"));
            let site_gaps: Vec<i64> = site_room
                .gaps
                .as_ref()
                .expect("site_room_of gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                site_gaps, expected_gaps,
                "{pdk}/{align_mode} site_room_of gaps"
            );
        }

        // Also confirm `Top` and `Bottom` alignments work cleanly under unified bottom-row anchor.
        for align_mode in ["top", "bottom"] {
            let mut m = build_two_frame_middle_rail(pdk, align_mode, true, false);
            m.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "mid_y",
                LineAxis::Y,
                2600,
                term_rail("left_mid"),
            )];
            let res =
                lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk}/{align_mode} failed: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 2600 * 4);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Step 0 Check 2: Pinned sums, `freed` replay, frame x, orders, accesses,
//    and single-cut trial
// ---------------------------------------------------------------------------

#[test]
fn check2_pinned_sums_freed_replay_later_frame_orders_accesses_and_single_cut_both_pdks() {
    for pdk in PDKS {
        // (a) Pinned upper row in a sum: midpoint(w_bot, rail(left_mid)) == target_y.
        // With lower gap pinned, `first` yields a certified conflict (not eager Held::NotWhere)
        // and `room_of` + `needed_room` replay the sum via `freed` to recommend the exact gap!
        {
            let mut m = build_two_frame_middle_rail(pdk, "named", false, false);
            add_pin_with_source(
                &mut m,
                "p_lbot",
                "left_bot.rail",
                "vss",
                "m1",
                (0, 100, 1600, 700),
            );
            m.placed
                .get_or_insert_default()
                .native_rows
                .as_option_mut()
                .expect("rows")
                .pins
                .push(placed::Pin {
                    name: "left_bot.rail".into(),
                    shape: MessageField::some(proto_shape("m1", "vss", (0, 100, 1600, 700))),
                    ..Default::default()
                });
            m.placed
                .get_or_insert_default()
                .native_rows
                .as_option_mut()
                .expect("rows")
                .anchors
                .push(placed::Anchor {
                    name: "left_bot.rail".into(),
                    row: "left_bot".into(),
                    ..Default::default()
                });
            add_via(&mut m, "v_lbot", "m1", "m2", Some("p_lbot"), None);
            m.stated.push(statements_rust_proto::ledare::Statement {
                kind: Some(
                    statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(
                        Box::new(parameters_rust_proto::ledare::SingleCuts {
                            nets: vec!["vss".into()],
                            at: vec!["v_lbot".into()],
                            why: Some("hold via at one cut for room parity".into()),
                            ..Default::default()
                        }),
                    ),
                ),
                ..Default::default()
            });
            add_boundary(&mut m, "b_bot", BoundarySide::RIGHT, "m2");
            add_segment(
                &mut m,
                "w_bot",
                "m2",
                "v_lbot",
                "b_bot",
                Direction::RIGHT,
                0,
            );
            // w_bot is in left_bot.rail (100..700), left_mid.rail starts at 2000 ->
            // initial midpoint <= (700 + 2000)/2 = 1350. Request target_y = 1800 -> needs
            // left_mid to rise well above 2000!
            m.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "pinned_upper_sum",
                LineAxis::Y,
                1800,
                term_segment("w_bot"),
                term_rail("left_mid"),
            )];
            let (stopped, room) = room_for_failed(&m);
            assert!(
                matches!(
                    failure_of(&stopped),
                    Failure::Constraint(cf) if cf.conflict.is_some()
                ),
                "{pdk}: pinned upper sum must produce certified conflict, got {:?}",
                failure_of(&stopped)
            );
            let room = room.expect("room_of replays pinned upper sum via freed");
            let room_gaps: Vec<i64> = room
                .gaps
                .as_ref()
                .expect("room gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert!(
                room_gaps[1] > 800,
                "{pdk}: lower gap must widen beyond 800 nm, got {room_gaps:?}"
            );

            // Now free the lower gap -> `needed_room` recommends the exact same gaps,
            // and `first` -> `drawing` -> `verify` lowers cleanly!
            m.placed
                .get_or_insert_default()
                .native_rows
                .as_option_mut()
                .expect("rows")
                .stated[1] = proto_gap(800, true);
            let needed = needed_room_for(&m).expect("needed_room replays sum on free gap");
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(needed_gaps, room_gaps, "{pdk}: needed_room matches room_of");
            let res = lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} freed sum: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 1800 * 4);
        }

        // (b) All-pinned sum released via `freed`: pin EVERY gap so BOTH `left_mid` and
        // `left_bot` are in `constraints.pinned` during `first` (`left_mid` at 2000 and
        // `left_bot` at 400 -> initial midpoint 1200; target 1500 requires `left_mid` moving
        // to 2600, i.e., +600 nm, lower gap 800 -> 1400 nm).
        {
            let mut m = build_two_frame_middle_rail(pdk, "named", false, false);
            {
                let rows = m
                    .placed
                    .get_or_insert_default()
                    .native_rows
                    .as_option_mut()
                    .expect("rows");
                rows.stated = vec![
                    proto_gap(800, false),
                    proto_gap(800, false),
                    proto_gap(800, false),
                ];
                rows.frame_gaps = vec![proto_gap(1800, false)];
            }
            m.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "all_pinned_sum",
                LineAxis::Y,
                1500,
                term_rail("left_mid"),
                term_rail("left_bot"),
            )];
            let (stopped, room) = room_for_failed(&m);
            let Failure::Constraint(cf) = failure_of(&stopped) else {
                panic!(
                    "{pdk}: all-pinned sum must yield certified conflict, got {:?}",
                    failure_of(&stopped)
                );
            };
            let conflict = cf.conflict.as_ref().expect("certified conflict");
            assert!(
                conflict
                    .rows
                    .iter()
                    .any(|r| r.reason.contains("all_pinned_sum"))
                    && conflict.rows.iter().any(|r| r.reason.contains("pinned")),
                "{pdk}: conflict names both all_pinned_sum and pinned gap: {:?}",
                conflict.rows
            );
            let room = room.expect("room_of frees all-pinned sum");
            let room_gaps: Vec<i64> = room
                .gaps
                .as_ref()
                .expect("gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(room_gaps, vec![800, 1400, 800], "{pdk}: all-pinned room_of");

            // Also verify direct all-pinned `Constraints` build (`free_gaps = false`) via
            // `reading::rows_held(..., false)` + `graph_footprints::assembled` + `freed`:
            // all terms of the sum are in `constraints.pinned`, assembly succeeds without
            // eager `Held::NotWhere`, pinned solve yields a 1-row certified conflict, and
            // `freed` replays the sum cleanly!
            let decoded_req = messages::request_of_message(&m).expect("decoded");
            let tech = Tech::new(decoded_req.rules.clone()).expect("tech");
            let mut read = reading::read(
                &decoded_req,
                &decoded_req.graph,
                &decoded_req.pins,
                None,
                &tech,
            )
            .expect("read");
            let held = reading::rows_held(
                &decoded_req,
                &read.graph,
                &decoded_req.pins,
                &read.objects,
                false,
            )
            .expect("pinned rows_held");
            assert!(held.free_rows.is_empty(), "{pdk}: all rows pinned");
            let mut asm = graph_footprints::assembled(
                &mut read,
                &held,
                &decoded_req.pins,
                &[],
                None,
                false,
                true,
                false,
                None,
                metric::Native,
            )
            .expect("all-pinned sum does not abort assembly");
            let metric::Error::Constraint {
                conflict: Some(pinned_conflict),
                ..
            } = asm.constraints.solve().expect_err("pinned solve conflicts")
            else {
                panic!("{pdk}: expected 1-row certified conflict on all-pinned solve");
            };
            assert_eq!(
                pinned_conflict.rows.len(),
                1,
                "{pdk}: 1-row all-pinned sum conflict"
            );
            assert!(
                pinned_conflict.rows[0].reason.contains("all_pinned_sum"),
                "{pdk}: {:?}",
                pinned_conflict.rows
            );
            let mut unpinned = asm
                .constraints
                .freed(&["$row.left_mid".into(), "$row.right_mid".into()], None)
                .expect("freed replays all-pinned sum");
            assert!(
                unpinned.solve().is_ok(),
                "{pdk}: freed all-pinned sum solves cleanly"
            );

            // With gaps free, `needed_room` agrees identically!
            {
                let rows = m
                    .placed
                    .get_or_insert_default()
                    .native_rows
                    .as_option_mut()
                    .expect("rows");
                rows.stated = vec![
                    proto_gap(800, true),
                    proto_gap(800, true),
                    proto_gap(800, true),
                ];
                rows.frame_gaps = vec![proto_gap(1800, true)];
            }
            let needed = needed_room_for(&m).expect("needed_room on free gap");
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                needed_gaps,
                vec![800, 1400, 800],
                "{pdk}: all-pinned needed_room"
            );
        }

        // (c) Later frame moving in X: bind frame `right`'s `mirror_x` origin from 3400 -> 4800.
        {
            let mut m = build_two_frame_middle_rail(pdk, "named", true, false);
            m.placed.get_or_insert_default().bound_lines = vec![bound_mirror(
                "right_frame_x",
                LineAxis::X,
                4800,
                "right_mx",
                vec![lowering::MirrorSource {
                    kind: Some(MirrorKind::FrameOrigin("right".into())),
                    ..Default::default()
                }],
            )];
            let res = lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} frame x move: {e:?}"));
            let dec = res
                .decision
                .as_ref()
                .expect("frame x move produces Decision");
            assert_eq!(
                dec.frame_offsets.get("right").copied(),
                Some(4800),
                "{pdk}: right frame moved to 4800"
            );
            assert_eq!(res.verified[0].measured_quarter_nm, 4800 * 4);
        }

        // (d) Order discovery (`open_orders`): two parallel m2 wires whose vertical order
        // is left open, with `midline(w1, w2) == 2000` forcing them symmetric around 2000.
        {
            let mut m = empty_request(pdk);
            add_pin(&mut m, "a1", "n1", "m2", (0, 0, 800, 4000));
            add_pin(&mut m, "a2", "n1", "m2", (2400, 0, 3200, 4000));
            add_pin(&mut m, "b1", "n2", "m2", (0, 0, 800, 4000));
            add_pin(&mut m, "b2", "n2", "m2", (2400, 0, 3200, 4000));
            add_segment(&mut m, "w1", "m2", "a1", "a2", Direction::RIGHT, 0);
            add_segment(&mut m, "w2", "m2", "b1", "b2", Direction::RIGHT, 0);
            m.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "open_order_mid",
                LineAxis::Y,
                2000,
                term_segment("w1"),
                term_segment("w2"),
            )];
            let res =
                lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} order discovery: {e:?}"));
            assert!(
                !res.drawn.orders.is_empty(),
                "{pdk}: open_orders discovered vertical separation order between w1 and w2"
            );
            assert_eq!(res.verified[0].measured_quarter_nm, 2000 * 4);
        }

        // (e) Access bounds (`access_bounds`) + single-cut trial (`choices_of`):
        // A landing via (`Via.on`) with a `NativeAccess` onto an m2 horizontal track
        // constrained by a `BoundLine`.
        {
            let mut m = empty_request(pdk);
            let bar = (1000, 0, 1800, 800);
            add_placed_shape(&mut m, "m1", "sig", bar);
            add_placed_shape(&mut m, "m1", "blk", (1000, 2400, 1800, 3000));
            add_pin(&mut m, "p_bar", "sig", "m1", bar);
            add_pin(&mut m, "t_l.pin", "sig", "m3", (0, 800, 800, 2600));
            add_pin(&mut m, "t_r.pin", "sig", "m3", (2200, 800, 3000, 2600));
            add_via(&mut m, "t_l", "m2", "m3", Some("t_l.pin"), None);
            add_via(&mut m, "t_r", "m2", "m3", Some("t_r.pin"), None);
            add_segment(&mut m, "trk", "m2", "t_l", "t_r", Direction::RIGHT, 0);
            m.graph.get_or_insert_default().nodes.push(graph::Node {
                kind: Some(graph::__buffa::oneof::node::Kind::Via(Box::new(
                    graph::Via {
                        name: "v_land".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        on: MessageField::some(graph::Landing {
                            first: "t_l".into(),
                            second: "t_r".into(),
                            layer: "m2".into(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
            add_segment(&mut m, "esc", "m1", "p_bar", "v_land", Direction::UP, 0);
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_sig".into(),
                    pin: "p_bar".into(),
                    landing: "v_land".into(),
                    side: EnumValue::from(AccessSide::UP),
                    ..Default::default()
                });
            // Bind `trk` at y = 1600 nm (between bar top 800 and obstacle bottom 2400).
            m.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "track_access_y",
                LineAxis::Y,
                1600,
                term_segment("trk"),
            )];
            let res = lower_and_verify(&m)
                .unwrap_or_else(|e| panic!("{pdk} access_bounds + single_cut: {e:?}"));
            assert!(
                !res.drawn.choices.rooms.is_empty(),
                "{pdk}: single_cut / via room choice exercised"
            );
            assert_eq!(res.verified[0].measured_quarter_nm, 1600 * 4);
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Complete Matrix of Bound-Line Source Forms (both PDKs)
// ---------------------------------------------------------------------------

#[test]
fn all_source_forms_matrix_both_pdks() {
    for pdk in PDKS {
        let tech = Tech::new(request_testing::descriptor(pdk)).expect("tech");
        let m1_min = tech.width("m1").expect("m1 width");
        let m2_min = tech.width("m2").expect("m2 width");

        // (1) Single horizontal & vertical routed segments + multi-segment straight run
        //     + unequal-width bisector (`1x` and `2x` min-width tracks).
        {
            let mut m = empty_request(pdk);
            // Multi-segment horizontal run: s1 + s2 on m2 (width = m2_min).
            add_pin(&mut m, "h_l", "n_h", "m2", (0, 0, 800, 4000));
            add_junction(&mut m, "h_m", "m2");
            add_pin(&mut m, "h_r", "n_h", "m2", (3000, 0, 3800, 4000));
            add_segment(&mut m, "s1", "m2", "h_l", "h_m", Direction::RIGHT, m2_min);
            add_segment(&mut m, "s2", "m2", "h_m", "h_r", Direction::RIGHT, m2_min);
            // Wide parallel horizontal wire s_wide (width = 2 * m2_min) on another net.
            add_pin(&mut m, "w_l", "n_w", "m2", (0, 0, 800, 4000));
            add_pin(&mut m, "w_r", "n_w", "m2", (3000, 0, 3800, 4000));
            add_segment(
                &mut m,
                "s_wide",
                "m2",
                "w_l",
                "w_r",
                Direction::RIGHT,
                2 * m2_min,
            );
            // Vertical wire on m1.
            add_pin(&mut m, "v_b", "n_v", "m1", (0, 0, 3800, 800));
            add_pin(&mut m, "v_t", "n_v", "m1", (0, 3000, 3800, 3800));
            add_segment(&mut m, "v_seg", "m1", "v_b", "v_t", Direction::UP, m1_min);

            m.placed.get_or_insert_default().bound_lines = vec![
                bound_single("run_y", LineAxis::Y, 1000, term_segment("s2")),
                bound_midpoint(
                    "unequal_mid_y",
                    LineAxis::Y,
                    1800,
                    term_segment("s1"),
                    term_segment("s_wide"),
                ),
                bound_single("vert_x", LineAxis::X, 1800, term_segment("v_seg")),
            ];
            let res = lower_and_verify(&m)
                .unwrap_or_else(|e| panic!("{pdk} conductors + unequal bisector: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 1000 * 4);
            assert_eq!(res.verified[1].measured_quarter_nm, 1800 * 4);
            assert_eq!(res.verified[2].measured_quarter_nm, 1800 * 4);
            // Check s_wide landed at 2600 nm so (1000 + 2600)/2 == 1800!
            let w_l_y = res
                .drawn
                .points
                .iter()
                .find(|(n, _, _)| n == "w_l")
                .expect("w_l")
                .2;
            assert_eq!(w_l_y, 2600, "{pdk}: unequal-width bisector exact placement");
        }

        // (2) Mixed bisectors: (a) two placed child lines (fixed + movable row),
        //     (b) native rail + routed track.
        {
            let mut m = build_two_frame_middle_rail(pdk, "named", true, false);
            // Fixed child line on left_bot at local_q = 4 * 400 = 1600 (absolute y = 400),
            // movable child line on left_top at local_q = 4 * 400 = 1600 (initial abs y = 3600).
            // Request midpoint(left_bot child, left_top child) == 2200 -> needs left_top child at 4000
            // (so left_top offset moves from 3200 -> 3600, widening top gap 800 -> 1200).
            m.placed.get_or_insert_default().bound_lines = vec![
                bound_midpoint(
                    "two_placed_mid",
                    LineAxis::Y,
                    2200,
                    term_placed("left_bot", "left", 1600),
                    term_placed("left_top", "left", 1600),
                ),
                bound_midpoint(
                    "rail_plus_track",
                    LineAxis::Y,
                    2000,
                    term_rail("left_mid"),
                    term_segment("w_mid"),
                ),
            ];
            let res =
                lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} mixed bisectors: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 2200 * 4);
            assert_eq!(res.verified[1].measured_quarter_nm, 2000 * 4);
        }

        // (3) All `mirror_y` and `mirror_x` sources matching `ledare/layout/draw/strips.rs`:
        //     - unframed `mirror_x` at x = 0
        //     - self-image tap rail
        //     - self-image passive row (`upper == lower`)
        //     - paired passive rows (`upper != lower`, symbolic sum!)
        //     - self-image private subcell axis (`Placed`)
        //     - correspondence with `about` pair (moving with its rows!)
        //     - correspondence with free centre (`$centre.<name>.y`)
        //     - multi-source mirror axis agreeing on all sources!
        {
            let mut m = empty_request(pdk);
            add_net(&mut m, "vss");
            add_net(&mut m, "cp");
            add_net(&mut m, "cn");
            add_net(&mut m, "dp");
            add_net(&mut m, "dn");

            // Single stack of 3 rows (800 nm envelopes, 600 nm tall shapes):
            //   cap_u (offset 2800, envelope 2800..3600, netted shape y = 2900..3500)
            //   mid   (offset 1400, envelope 1400..2200, rail y = 1500..2100 -> centre 1800)
            //   cap_l (offset 0,    envelope 0..800,     netted shape y = 100..700)
            // Initial paired passive midpoint: (cap_u.y0 + cap_l.y1)/2 = (2900 + 700)/2 = 1800!
            // Initial `about` pin midpoint: pu (2900..3500, mid 3200) & pl (100..700, mid 400) -> 1800!
            // Requesting mirror_y at y = 2000 nm (+200 nm) requires:
            //   - `mid` moving +200 nm (offset 1400 -> 1600, lower gap 600 -> 800)
            //   - `cap_u` moving +400 nm (offset 2800 -> 3200, upper gap 600 -> 800) so
            //     (cap_u.y0 + cap_l.y1)/2 = (3300 + 700)/2 = 2000!
            let cap_u_shape = proto_shape("m1", "cp", (0, 2900, 1200, 3500));
            let mid_rail = proto_shape("m1", "vss", (0, 1500, 1200, 2100));
            let cap_l_shape = proto_shape("m1", "cn", (0, 100, 1200, 700));
            let p_u = proto_shape("m1", "dp", (1800, 2900, 2600, 3500));
            let p_l = proto_shape("m1", "dn", (1800, 100, 2600, 700));
            let all_shapes = vec![
                cap_u_shape.clone(),
                mid_rail.clone(),
                cap_l_shape.clone(),
                p_u.clone(),
                p_l.clone(),
            ];
            let rows = placed::Rows {
                rows: vec![
                    placed::Row {
                        name: "cap_u".into(),
                        offset: 2800,
                        envelope: MessageField::some(proto_rect(0, 2800, 2600, 3600)),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "mid".into(),
                        offset: 1400,
                        envelope: MessageField::some(proto_rect(0, 1400, 2600, 2200)),
                        rail: MessageField::some(placed::Contact {
                            name: "mid.rail".into(),
                            shape: MessageField::some(mid_rail.clone()),
                            region: MessageField::some(proto_rect(0, 1500, 1200, 2100)),
                            kind: EnumValue::from(placed::contact::Kind::RAIL),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "cap_l".into(),
                        offset: 0,
                        envelope: MessageField::some(proto_rect(0, 0, 2600, 800)),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    placed::Pin {
                        name: "pu".into(),
                        shape: MessageField::some(p_u.clone()),
                        ..Default::default()
                    },
                    placed::Pin {
                        name: "pl".into(),
                        shape: MessageField::some(p_l.clone()),
                        ..Default::default()
                    },
                ],
                anchors: vec![
                    placed::Anchor {
                        name: "pu".into(),
                        row: "cap_u".into(),
                        ..Default::default()
                    },
                    placed::Anchor {
                        name: "pl".into(),
                        row: "cap_l".into(),
                        ..Default::default()
                    },
                ],
                owners: vec![
                    placed::Owner {
                        shape: 0,
                        row: "cap_u".into(),
                        ..Default::default()
                    },
                    placed::Owner {
                        shape: 1,
                        row: "mid".into(),
                        ..Default::default()
                    },
                    placed::Owner {
                        shape: 2,
                        row: "cap_l".into(),
                        ..Default::default()
                    },
                    placed::Owner {
                        shape: 3,
                        row: "cap_u".into(),
                        ..Default::default()
                    },
                    placed::Owner {
                        shape: 4,
                        row: "cap_l".into(),
                        ..Default::default()
                    },
                ],
                shapes: all_shapes.clone(),
                least: vec![600, 600],
                stated: vec![proto_gap(600, true), proto_gap(600, true)],
                ..Default::default()
            };
            let p = m.placed.get_or_insert_default();
            p.native_rows = MessageField::some(rows);
            p.shapes = all_shapes;
            p.extent = MessageField::some(proto_rect(0, 0, 2600, 3600));

            // Graph nodes & correspondences for both `about` and `free` mirror_y.
            add_pin_with_source(&mut m, "pu", "pu", "dp", "m1", (1800, 2900, 2600, 3500));
            add_pin_with_source(&mut m, "pl", "pl", "dn", "m1", (1800, 100, 2600, 700));
            add_via(&mut m, "vu", "m1", "m2", Some("pu"), None);
            add_via(&mut m, "vl", "m1", "m2", Some("pl"), None);
            add_boundary(&mut m, "bu", BoundarySide::RIGHT, "m2");
            add_boundary(&mut m, "bl", BoundarySide::RIGHT, "m2");
            add_segment(&mut m, "wu", "m2", "vu", "bu", Direction::RIGHT, 0);
            add_segment(&mut m, "wl", "m2", "vl", "bl", Direction::RIGHT, 0);

            // Second independent pair for free-centre correspondence (on m3 to avoid crossing wu/wl).
            add_pin(&mut m, "f_u", "cp", "m3", (3200, 0, 4000, 4400));
            add_pin(&mut m, "f_l", "cn", "m3", (3200, 0, 4000, 4400));
            add_boundary(&mut m, "fb_u", BoundarySide::RIGHT, "m3");
            add_boundary(&mut m, "fb_l", BoundarySide::RIGHT, "m3");
            add_segment(&mut m, "fw_u", "m3", "f_u", "fb_u", Direction::RIGHT, 0);
            add_segment(&mut m, "fw_l", "m3", "f_l", "fb_l", Direction::RIGHT, 0);

            let g = m.graph.get_or_insert_default();
            g.correspondences.push(graph::Correspondence {
                name: "about_c".into(),
                transform: EnumValue::from(CorrTransform::MIRROR_Y),
                about: MessageField::some(graph::Pair {
                    first: "pu".into(),
                    second: "pl".into(),
                    ..Default::default()
                }),
                pairs: vec![graph::Pair {
                    first: "bu".into(),
                    second: "bl".into(),
                    ..Default::default()
                }],
                ..Default::default()
            });
            g.correspondences.push(graph::Correspondence {
                name: "free_c".into(),
                transform: EnumValue::from(CorrTransform::MIRROR_Y),
                about: MessageField::some(graph::Pair {
                    first: "pu".into(),
                    second: "pl".into(),
                    ..Default::default()
                }),
                pairs: vec![graph::Pair {
                    first: "fb_u".into(),
                    second: "fb_l".into(),
                    ..Default::default()
                }],
                free: vec![EnumValue::from(CorrAxis::Y)],
                ..Default::default()
            });

            m.placed.get_or_insert_default().bound_lines = vec![
                // Unframed `mirror_x` at x = 0.
                bound_mirror(
                    "unframed_mx",
                    LineAxis::X,
                    0,
                    "mx",
                    vec![lowering::MirrorSource {
                        kind: Some(MirrorKind::FrameOrigin(String::new())),
                        ..Default::default()
                    }],
                ),
                // Multi-source `mirror_y` combining ALL 6 mirror_y source kinds at y = 2000!
                bound_mirror(
                    "all_mirror_y_sources",
                    LineAxis::Y,
                    2000,
                    "my",
                    vec![
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::RailRow("mid".into())),
                            ..Default::default()
                        },
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::PassiveRows(Box::new(
                                lowering::PassiveRowPair {
                                    upper: "mid".into(),
                                    lower: "mid".into(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        },
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::PassiveRows(Box::new(
                                lowering::PassiveRowPair {
                                    upper: "cap_u".into(),
                                    lower: "cap_l".into(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        },
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::Placed(Box::new(lowering::PlacedLine {
                                row: "mid".into(),
                                frame: String::new(),
                                local_quarter_nm: 400 * 4,
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::Correspondence("about_c".into())),
                            ..Default::default()
                        },
                        lowering::MirrorSource {
                            kind: Some(MirrorKind::Correspondence("free_c".into())),
                            ..Default::default()
                        },
                    ],
                ),
            ];
            let res =
                lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} all mirror sources: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 0);
            assert_eq!(res.verified[1].measured_quarter_nm, 2000 * 4);
            let dec = res
                .decision
                .as_ref()
                .expect("rows moved to satisfy mirror_y");
            assert_eq!(dec.gaps, vec![800, 800], "{pdk}: both gaps widened to 800");

            // Disagreeing multi-source mirror (adding a fixed subcell axis at 1800 while
            // asking for 2000) must fail with a certified conflict!
            let mut disagree = m.clone();
            if let Some(BoundSource::Mirror(mirror)) =
                disagree.placed.get_or_insert_default().bound_lines[1]
                    .source
                    .as_mut()
            {
                mirror.sources.push(lowering::MirrorSource {
                    kind: Some(MirrorKind::Placed(Box::new(lowering::PlacedLine {
                        row: "cap_l".into(),
                        frame: String::new(),
                        local_quarter_nm: 1800 * 4,
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
            let err = lower_and_verify(&disagree).expect_err("disagreeing mirror sources rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.conflict.is_some()
                ),
                "{pdk}: expected conflict on disagreeing mirror sources, got {:?}",
                failure_of(&err)
            );

            // Missing / unavailable sources rejected cleanly with `Refused(Request)` diagnostics!
            let bad_cases: [(&str, lowering::BoundLine); 5] = [
                (
                    "unknown_segment",
                    bound_single("bad", LineAxis::Y, 1000, term_segment("no_such_seg")),
                ),
                (
                    "wrong_axis_segment",
                    bound_single("bad", LineAxis::X, 1000, term_segment("wu")),
                ),
                (
                    "row_without_rail",
                    bound_single("bad", LineAxis::Y, 1000, term_rail("cap_u")),
                ),
                (
                    "non_reflecting_corr",
                    bound_mirror(
                        "bad",
                        LineAxis::X,
                        0,
                        "mx",
                        vec![lowering::MirrorSource {
                            kind: Some(MirrorKind::Correspondence("about_c".into())),
                            ..Default::default()
                        }],
                    ),
                ),
                (
                    "unknown_corr",
                    bound_mirror(
                        "bad",
                        LineAxis::Y,
                        1500,
                        "my",
                        vec![lowering::MirrorSource {
                            kind: Some(MirrorKind::Correspondence("missing_c".into())),
                            ..Default::default()
                        }],
                    ),
                ),
            ];
            for (tag, bad_line) in bad_cases {
                let mut bad_req = m.clone();
                bad_req.placed.get_or_insert_default().bound_lines = vec![bad_line];
                let err =
                    lower_and_verify(&bad_req).expect_err(&format!("{pdk}/{tag} must be rejected"));
                assert!(
                    matches!(
                        failure_of(&err),
                        Failure::Refused {
                            kind: RefusedKind::Request,
                            ..
                        }
                    ),
                    "{pdk}/{tag}: expected Refused(Request), got {:?}",
                    failure_of(&err)
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Brute-force grid enumeration feasibility comparison (both PDKs)
// ---------------------------------------------------------------------------

#[test]
fn brute_force_grid_enumeration_matches_solver_feasibility_both_pdks() {
    for pdk in PDKS {
        let tech = Tech::new(request_testing::descriptor(pdk)).expect("tech");
        let grid = tech.grid();
        let w1 = tech.width("m2").expect("m2 width");
        let w2 = w1 + 2 * grid * 10; // unequal wider track
        let space = tech
            .drawn_space("m2", None, tech::LeastRows::default())
            .expect("m2 drawn space")
            .max(tech.wide_space("m2", w2).expect("m2 wide space"));
        // Centre-to-centre minimum spacing between w1 and w2:
        let c2c = (w1 / 2) + (w2 / 2) + space;

        // Small discrete pin window domains for w1 (y1) and w2 (y2):
        let y1_min = 0_i64;
        let y1_max = 8 * grid;
        // Place w2's window overlapping part of the spacing dead-zone with w1!
        let y2_min = c2c - 4 * grid;
        let y2_max = c2c + 4 * grid;

        let half1 = w1 / 2;
        let half2 = w2 / 2;

        let mut base = empty_request(pdk);
        add_pin(
            &mut base,
            "a1",
            "n1",
            "m2",
            (0, y1_min - half1, 800, y1_max + half1),
        );
        add_pin(
            &mut base,
            "a2",
            "n1",
            "m2",
            (2400, y1_min - half1, 3200, y1_max + half1),
        );
        add_pin(
            &mut base,
            "b1",
            "n2",
            "m2",
            (0, y2_min - half2, 800, y2_max + half2),
        );
        add_pin(
            &mut base,
            "b2",
            "n2",
            "m2",
            (2400, y2_min - half2, 3200, y2_max + half2),
        );
        add_segment(&mut base, "s1", "m2", "a1", "a2", Direction::RIGHT, w1);
        add_segment(&mut base, "s2", "m2", "b1", "b2", Direction::RIGHT, w2);

        // Exhaustively enumerate all feasible (y1, y2) on the PDK grid.
        let mut feasible_targets: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
        let mut y1 = y1_min;
        while y1 <= y1_max {
            let mut y2 = y2_min;
            while y2 <= y2_max {
                if (y2 - y1).abs() >= c2c && (y1 + y2) % 2 == 0 {
                    feasible_targets.entry((y1 + y2) / 2).or_insert((y1, y2));
                }
                y2 += grid;
            }
            y1 += grid;
        }
        assert!(
            !feasible_targets.is_empty(),
            "{pdk}: enumeration found feasible targets"
        );

        let min_t = *feasible_targets.keys().next().unwrap() - 2 * grid;
        let max_t = *feasible_targets.keys().next_back().unwrap() + 2 * grid;
        // Sweep EVERY integer nm in [min_t, max_t] (including off-grid values!).
        for target in min_t..=max_t {
            let expected = feasible_targets.contains_key(&target);
            let mut req = base.clone();
            req.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "enum_mid",
                LineAxis::Y,
                target,
                term_segment("s1"),
                term_segment("s2"),
            )];
            let actual = lower_and_verify(&req);
            assert_eq!(
                actual.is_ok(),
                expected,
                "{pdk}: target={target} nm (grid={grid}, c2c={c2c}): solver={}, enum={}, err={:?}",
                actual.is_ok(),
                expected,
                actual.as_ref().err()
            );
            if let Ok(res) = actual {
                assert_eq!(res.verified[0].measured_quarter_nm, i128::from(target) * 4);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Negative shifts, all 8 orientations, grid/residue conflicts,
//    incompatible fixed lines, and disconnected frame groups (both PDKs)
// ---------------------------------------------------------------------------

#[test]
fn negative_shifts_orientations_grid_conflicts_incompatible_fixed_and_disconnected_frames_both_pdks()
 {
    for pdk in PDKS {
        // (a) Negative shifts + all 8 orientations / quarter turns:
        // Child cell has a horizontal landmark at y = 125 nm (q = 500) and a vertical
        // landmark at x = -75 nm (q = -300). Place child in a movable row/frame under
        // every (rotation, mirror) combination, verify axis swap on 90/270 and exact
        // quarter-nm coordinate matching after lowering + redraw!
        for rotation in [0, 90, 180, 270] {
            for mirror in [false, true] {
                let mut m = build_two_frame_middle_rail(pdk, "named", true, false);
                // Place child on movable `right_mid` row (initial row_offset=1600, frame_offset=3400)
                // with negative local placement shift (-200, -150) relative to (3400, 1600).
                let child_x = 3400 - 200;
                let child_y = 1600 - 150;
                let transform = Transform {
                    x: child_x,
                    y: child_y,
                    rotation,
                    mirror,
                };
                let (parent_axis, placed_line) = placed_line_from_child(
                    &transform,
                    LineAxis::Y,
                    500, // child y = 125 nm
                    "right_mid",
                    1600,
                    "right",
                    3400,
                )
                .expect("placed line from child");
                let swaps = rotation % 180 == 90;
                assert_eq!(
                    parent_axis,
                    if swaps { LineAxis::X } else { LineAxis::Y },
                    "{pdk} rot={rotation} mirror={mirror}"
                );
                // Move target +400 nm past initial position along `parent_axis`.
                let initial_nm = match parent_axis {
                    LineAxis::Y => (placed_line.local_quarter_nm / 4) + 1600,
                    LineAxis::X => (placed_line.local_quarter_nm / 4) + 3400,
                };
                let target_nm = initial_nm + 400;
                m.placed.get_or_insert_default().bound_lines = vec![bound_single(
                    "oriented_child",
                    parent_axis,
                    target_nm,
                    term_placed(
                        &placed_line.row,
                        &placed_line.frame,
                        placed_line.local_quarter_nm,
                    ),
                )];
                let res = lower_and_verify(&m).unwrap_or_else(|e| {
                    panic!("{pdk} rot={rotation} mirror={mirror} target={target_nm}: {e:?}")
                });
                assert_eq!(
                    res.verified[0].measured_quarter_nm,
                    i128::from(target_nm) * 4
                );
            }
        }

        // (b) Negative target coordinates on a routed wire:
        {
            let mut m = empty_request(pdk);
            add_pin(&mut m, "nl", "sig", "m2", (-2800, -1500, -2000, -300));
            add_pin(&mut m, "nr", "sig", "m2", (-800, -1500, 0, -300));
            add_segment(&mut m, "w_neg", "m2", "nl", "nr", Direction::RIGHT, 0);
            m.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "neg_wire",
                LineAxis::Y,
                -900,
                term_segment("w_neg"),
            )];
            let res =
                lower_and_verify(&m).unwrap_or_else(|e| panic!("{pdk} negative coordinate: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, -900 * 4);
        }

        // (c) Grid conflicts & quarter-nm residue mismatches (no rounding!) + complementary
        //     quarter-nm midpoint accepted!
        {
            let mut m = empty_request(pdk);
            add_pin(&mut m, "a", "sig", "m2", (0, 0, 800, 1200));
            add_pin(&mut m, "b", "sig", "m2", (2400, 0, 3200, 1200));
            add_segment(&mut m, "w", "m2", "a", "b", Direction::RIGHT, 0);

            // Off-grid single wire target (103 nm on 5 nm grid) -> Held::OffGrid.
            let mut off_grid = m.clone();
            off_grid.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "off_grid",
                LineAxis::Y,
                103,
                term_segment("w"),
            )];
            let err = lower_and_verify(&off_grid).expect_err("off-grid rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid, got {:?}",
                failure_of(&err)
            );

            // Quarter-nm residue mismatch (100.25 nm bound to 100 nm) -> Held::OffGrid.
            let mut q_bad = m.clone();
            q_bad.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "quarter_residue",
                LineAxis::Y,
                100,
                term_placed("", "", 401),
            )];
            let err = lower_and_verify(&q_bad).expect_err("quarter-nm residue rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid on quarter-nm mismatch, got {:?}",
                failure_of(&err)
            );

            // Half-nm residue mismatch (100.5 nm bound to 100 nm) -> Held::OffGrid.
            let mut h_bad = m.clone();
            h_bad.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "half_residue",
                LineAxis::Y,
                100,
                term_placed("", "", 402),
            )];
            let err = lower_and_verify(&h_bad).expect_err("half-nm residue rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid on half-nm mismatch, got {:?}",
                failure_of(&err)
            );

            // Complementary quarter-nm midpoint (100.25 nm + 99.75 nm = 200 nm -> 100 nm) ACCEPTED!
            let mut q_ok = m.clone();
            q_ok.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "quarter_pair_exact",
                LineAxis::Y,
                100,
                term_placed("", "", 401),
                term_placed("", "", 399),
            )];
            let res = lower_and_verify(&q_ok)
                .unwrap_or_else(|e| panic!("{pdk} complementary quarter-nm pair: {e:?}"));
            assert_eq!(res.verified[0].measured_quarter_nm, 400);

            // Eighth-nm midpoint (100.25 nm + 100.0 nm -> 100.125 nm vs 100 nm) -> Held::OffGrid.
            let mut e_bad = m.clone();
            e_bad.placed.get_or_insert_default().bound_lines = vec![bound_midpoint(
                "eighth_residue",
                LineAxis::Y,
                100,
                term_placed("", "", 401),
                term_placed("", "", 400),
            )];
            let err = lower_and_verify(&e_bad).expect_err("eighth-nm residue rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid on eighth-nm mismatch, got {:?}",
                failure_of(&err)
            );
        }

        // (d) Incompatible fixed lines: frame 0 bottom rail (fixed at y = 400) bound to 800,
        //     and frame 0 mirror_x (fixed at x = 0) bound to 500.
        {
            let mut bad_y = build_two_frame_middle_rail(pdk, "named", true, false);
            bad_y.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "fixed_bot_conflict",
                LineAxis::Y,
                800,
                term_rail("left_bot"),
            )];
            let (stopped, room) = room_for_failed(&bad_y);
            assert!(
                matches!(
                    failure_of(&stopped),
                    Failure::Constraint(cf) if cf.conflict.is_some()
                ),
                "{pdk}: incompatible fixed bottom rail must conflict"
            );
            assert!(
                room.is_none_or(|r| r.gaps.is_none()),
                "{pdk}: no gap can move frame 0 bottom rail"
            );

            let mut bad_x = build_two_frame_middle_rail(pdk, "named", true, false);
            bad_x.placed.get_or_insert_default().bound_lines = vec![bound_mirror(
                "fixed_frame0_x_conflict",
                LineAxis::X,
                500,
                "f0_mx",
                vec![lowering::MirrorSource {
                    kind: Some(MirrorKind::FrameOrigin("left".into())),
                    ..Default::default()
                }],
            )];
            let (stopped, room) = room_for_failed(&bad_x);
            assert!(
                matches!(
                    failure_of(&stopped),
                    Failure::Constraint(cf) if cf.conflict.is_some()
                ),
                "{pdk}: incompatible fixed frame 0 origin must conflict"
            );
            assert!(
                room.is_none_or(|r| r.gaps.is_none()),
                "{pdk}: no gap can move frame 0 origin"
            );
        }

        // (e) Disconnected frame groups in `Align::Links` refused cleanly at decode / alignment!
        {
            let mut disc = build_two_frame_middle_rail(pdk, "links", true, false);
            let rows = disc
                .placed
                .get_or_insert_default()
                .native_rows
                .as_option_mut()
                .expect("rows");
            rows.rows.push(placed::Row {
                name: "far_mid".into(),
                frame: "far".into(),
                offset: 1200,
                envelope: MessageField::some(proto_rect(6000, 1200, 7200, 1600)),
                ..Default::default()
            });
            rows.frames.push(placed::Frame {
                name: "far".into(),
                rows: vec!["far_mid".into()],
                offset: 6000,
                envelope: MessageField::some(proto_rect(6000, 1200, 7200, 1600)),
                extent: MessageField::some(proto_rect(6000, 1200, 7200, 1600)),
                ..Default::default()
            });
            rows.frame_gaps.push(proto_gap(1800, true));
            rows.align = MessageField::some(placed::Align {
                align: Some(ProtoAlign::Links(Box::new(placed::align::Links {
                    links: vec![placed::align::Link {
                        frame: 2,
                        reference: 1,
                        row: "far_mid".into(),
                        ref_row: "right_mid".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            });
            let decoded = messages::request_of_message(&disc);
            let rejected = match decoded {
                Err(_) => true,
                Ok(req) => first(&req, Limits::DEFAULT, &mut Untraced).is_err(),
            };
            assert!(
                rejected,
                "{pdk}: disconnected frame groups in Align::Links must be rejected"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Matched & Mismatched ADC Preamp Analogues with Independent `early`
// ---------------------------------------------------------------------------

struct SolvedChild {
    shapes: Vec<Shape>,
    bbox: Rect,
    signal_quarter_nm: i128,
}

/// Solve the private core of an ADC preamp ONCE (never reopened by the parent!),
/// producing `fp`, `fn`, and an independent `early` wire, and extracting exact
/// `midline(fp, fn)` in quarter nm from the finished core geometry.
fn solve_preamp_core(pdk: &str, matched: bool, early_y: i64) -> SolvedChild {
    let tech = Tech::new(request_testing::descriptor(pdk)).expect("tech");
    let m2_w = tech.width("m2").expect("m2 width");
    let (fp_w, fn_w, fp_y, fn_y) = if matched {
        // Matched core: equal-width symmetric differential outputs around y = 800 nm.
        (m2_w, m2_w, 1300, 300)
    } else {
        // Mismatched core: unequal widths (`1x` vs `2x`) and asymmetric offsets
        // (fp = 1550, fn = 250 -> exact midline = 900 nm, NOT at bbox centre!).
        (m2_w, 2 * m2_w, 1550, 250)
    };
    let mut m = empty_request(pdk);
    add_pin(
        &mut m,
        "fp_in",
        "fp",
        "m2",
        (0, fp_y - 500, 800, fp_y + 500),
    );
    add_pin(
        &mut m,
        "fn_in",
        "fn",
        "m2",
        (0, fn_y - 500, 800, fn_y + 500),
    );
    add_pin(
        &mut m,
        "early_in",
        "early",
        "m1",
        (0, early_y - 500, 800, early_y + 500),
    );
    add_boundary(&mut m, "fp_out", BoundarySide::RIGHT, "m2");
    add_boundary(&mut m, "fn_out", BoundarySide::RIGHT, "m2");
    add_boundary(&mut m, "early_out", BoundarySide::RIGHT, "m1");
    add_segment(
        &mut m,
        "fp",
        "m2",
        "fp_in",
        "fp_out",
        Direction::RIGHT,
        fp_w,
    );
    add_segment(
        &mut m,
        "fn",
        "m2",
        "fn_in",
        "fn_out",
        Direction::RIGHT,
        fn_w,
    );
    add_segment(
        &mut m,
        "early",
        "m1",
        "early_in",
        "early_out",
        Direction::RIGHT,
        0,
    );
    m.placed.get_or_insert_default().bound_lines = vec![
        bound_single("core_fp", LineAxis::Y, fp_y, term_segment("fp")),
        bound_single("core_fn", LineAxis::Y, fn_y, term_segment("fn")),
        bound_single("core_early", LineAxis::Y, early_y, term_segment("early")),
    ];
    let res = lower_and_verify(&m).expect("private core solves cleanly");
    let fp_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("fp".into()),
        m.graph.as_option().expect("graph"),
        &res.drawn,
        None,
    )
    .expect("fp measured");
    let fn_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("fn".into()),
        m.graph.as_option().expect("graph"),
        &res.drawn,
        None,
    )
    .expect("fn measured");
    let signal_quarter_nm =
        measure_midpoint_quarter_nm(fp_q, fn_q).expect("exact quarter-nm midline(fp, fn)");
    let shapes: Vec<Shape> = res.drawn.shapes.iter().map(|(_, s)| s.clone()).collect();
    let bbox = Rect::bounding(shapes.iter().map(|s| s.rect)).expect("core bbox");
    SolvedChild {
        shapes,
        bbox,
        signal_quarter_nm,
    }
}

#[test]
fn adc_preamp_matched_and_mismatched_analogues_with_independent_early_both_pdks() {
    for pdk in PDKS {
        for matched in [true, false] {
            let mut reexported_signals = Vec::new();
            // Vary `early` widely across runs (even extending the core's bbox far below/above!)
            // and verify `midline(fp, fn)` and parent alignment to logic rail remain identical.
            for early_y in [-800_i64, 800, 2600] {
                let core = solve_preamp_core(pdk, matched, early_y);
                let expected_core_mid_nm: i64 = if matched { 800 } else { 900 };
                assert_eq!(
                    core.signal_quarter_nm,
                    i128::from(expected_core_mid_nm) * 4,
                    "{pdk} matched={matched} early={early_y}: core midline(fp, fn)"
                );
                let frozen_core_fingerprint: Vec<(String, Rect, String)> = core
                    .shapes
                    .iter()
                    .map(|s| (s.layer.clone(), s.rect, s.net.clone()))
                    .collect();

                // Build parent preamp placing the frozen core in frame `core` (x = 0, row `core_row`
                // fixed at y_offset = 0) and a `logic` frame (x = 3400) with a movable `tie` rail
                // above a `logic_bot` row (free gap below `tie`), aligning `tie` rail AND a
                // re-exported `sig_out` wire to `core.signal`!
                let core_transform = Transform {
                    x: 0,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                };
                let (sig_axis, core_sig_placed) = placed_line_from_child(
                    &core_transform,
                    LineAxis::Y,
                    core.signal_quarter_nm,
                    "core_row",
                    0,
                    "core",
                    0,
                )
                .expect("core signal landmark");
                assert_eq!(sig_axis, LineAxis::Y);

                let mut parent = empty_request(pdk);
                add_net(&mut parent, "vss");
                add_net(&mut parent, "tie");
                add_net(&mut parent, "sig_bus");

                // Initial logic frame: `tie` (600 nm tall, y = 200..800, centre 500) starts BELOW
                // `expected_core_mid_nm` (800 or 900) so the free gap below `tie` must widen to
                // bring `tie` up to `expected_core_mid_nm`!
                let tie_rail = proto_shape("m1", "tie", (3400, 200, 5000, 800));
                let logic_bot_rail = proto_shape("m1", "vss", (3400, -1700, 5000, -1100));
                let mut rows_shapes: Vec<ShapeMessage> = core
                    .shapes
                    .iter()
                    .map(|s| {
                        add_net(&mut parent, &s.net);
                        proto_shape(
                            &s.layer,
                            &s.net,
                            (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1),
                        )
                    })
                    .collect();
                let core_count = rows_shapes.len();
                rows_shapes.push(tie_rail.clone());
                rows_shapes.push(logic_bot_rail.clone());

                let mut owners: Vec<placed::Owner> = (0..core_count)
                    .map(|i| placed::Owner {
                        shape: i32::try_from(i).expect("idx"),
                        row: "core_row".into(),
                        ..Default::default()
                    })
                    .collect();
                owners.push(placed::Owner {
                    shape: i32::try_from(core_count).expect("idx"),
                    row: "tie_row".into(),
                    ..Default::default()
                });
                owners.push(placed::Owner {
                    shape: i32::try_from(core_count + 1).expect("idx"),
                    row: "logic_bot".into(),
                    ..Default::default()
                });

                let core_env = proto_rect(core.bbox.x0, core.bbox.y0, core.bbox.x1, core.bbox.y1);
                let rows = placed::Rows {
                    rows: vec![
                        placed::Row {
                            name: "core_row".into(),
                            frame: "core".into(),
                            offset: 0,
                            envelope: MessageField::some(core_env.clone()),
                            ..Default::default()
                        },
                        placed::Row {
                            name: "tie_row".into(),
                            frame: "logic".into(),
                            offset: 100,
                            envelope: MessageField::some(proto_rect(3400, 100, 5000, 900)),
                            rail: MessageField::some(placed::Contact {
                                name: "tie_row.rail".into(),
                                shape: MessageField::some(tie_rail.clone()),
                                region: MessageField::some(proto_rect(3400, 200, 5000, 800)),
                                kind: EnumValue::from(placed::contact::Kind::RAIL),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                        placed::Row {
                            name: "logic_bot".into(),
                            frame: "logic".into(),
                            offset: -1800,
                            envelope: MessageField::some(proto_rect(3400, -1800, 5000, -1000)),
                            rail: MessageField::some(placed::Contact {
                                name: "logic_bot.rail".into(),
                                shape: MessageField::some(logic_bot_rail.clone()),
                                region: MessageField::some(proto_rect(3400, -1700, 5000, -1100)),
                                kind: EnumValue::from(placed::contact::Kind::RAIL),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    ],
                    frames: vec![
                        placed::Frame {
                            name: "core".into(),
                            rows: vec!["core_row".into()],
                            offset: 0,
                            envelope: MessageField::some(core_env.clone()),
                            extent: MessageField::some(core_env),
                            shapes: rows_shapes[..core_count].to_vec(),
                            ..Default::default()
                        },
                        placed::Frame {
                            name: "logic".into(),
                            rows: vec!["tie_row".into(), "logic_bot".into()],
                            offset: 3400,
                            envelope: MessageField::some(proto_rect(3400, -1800, 5000, 900)),
                            extent: MessageField::some(proto_rect(3400, -1800, 5000, 900)),
                            shapes: vec![tie_rail.clone(), logic_bot_rail.clone()],
                            ..Default::default()
                        },
                    ],
                    pins: vec![placed::Pin {
                        name: "tie_row.rail".into(),
                        shape: MessageField::some(tie_rail.clone()),
                        ..Default::default()
                    }],
                    anchors: vec![placed::Anchor {
                        name: "tie_row.rail".into(),
                        row: "tie_row".into(),
                        ..Default::default()
                    }],
                    owners,
                    shapes: rows_shapes.clone(),
                    least: vec![1100],
                    stated: vec![proto_gap(1100, true)],
                    frame_gaps: vec![proto_gap(800, true)],
                    align: MessageField::some(placed::Align {
                        align: Some(ProtoAlign::Links(Box::new(placed::align::Links {
                            links: vec![placed::align::Link {
                                frame: 1,
                                reference: 0,
                                row: "logic_bot".into(),
                                ref_row: "core_row".into(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let p = parent.placed.get_or_insert_default();
                p.native_rows = MessageField::some(rows);
                p.shapes = rows_shapes;
                p.extent = MessageField::some(proto_rect(
                    core.bbox.x0.min(3400),
                    core.bbox.y0.min(-1800),
                    core.bbox.x1.max(5000),
                    core.bbox.y1.max(900),
                ));

                // Re-exported parent output wire on m2 coming from `tie_row.rail`.
                add_pin_with_source(
                    &mut parent,
                    "p_tie",
                    "tie_row.rail",
                    "tie",
                    "m1",
                    (3400, 200, 5000, 800),
                );
                add_via(&mut parent, "v_tie", "m1", "m2", Some("p_tie"), None);
                add_boundary(&mut parent, "b_sig", BoundarySide::RIGHT, "m2");
                add_segment(
                    &mut parent,
                    "sig_out",
                    "m2",
                    "v_tie",
                    "b_sig",
                    Direction::RIGHT,
                    0,
                );

                // Bind core landmark, logic `tie` rail, and re-exported `sig_out` to `expected_core_mid_nm`.
                parent.placed.get_or_insert_default().bound_lines = vec![
                    bound_single(
                        "core_signal",
                        LineAxis::Y,
                        expected_core_mid_nm,
                        term_placed(
                            &core_sig_placed.row,
                            &core_sig_placed.frame,
                            core_sig_placed.local_quarter_nm,
                        ),
                    ),
                    bound_single(
                        "logic_tie",
                        LineAxis::Y,
                        expected_core_mid_nm,
                        term_rail("tie_row"),
                    ),
                    bound_single(
                        "reexported_signal",
                        LineAxis::Y,
                        expected_core_mid_nm,
                        term_segment("sig_out"),
                    ),
                ];

                let res = lower_and_verify(&parent).unwrap_or_else(|e| {
                    panic!("{pdk} matched={matched} early={early_y}: parent preamp failed: {e:?}")
                });
                assert_eq!(
                    res.verified[0].measured_quarter_nm,
                    i128::from(expected_core_mid_nm) * 4
                );
                assert_eq!(
                    res.verified[1].measured_quarter_nm,
                    i128::from(expected_core_mid_nm) * 4
                );
                assert_eq!(
                    res.verified[2].measured_quarter_nm,
                    i128::from(expected_core_mid_nm) * 4
                );

                // Confirm child core shapes were NEVER modified (child solve never reopened!).
                let final_rows = res.final_rows.as_ref().expect("final rows");
                let core_frame = final_rows
                    .frames
                    .iter()
                    .find(|f| f.name == "core")
                    .expect("core frame");
                let parent_core_shapes: Vec<(String, Rect, String)> = core_frame
                    .shapes
                    .iter()
                    .map(|s| (s.layer.clone(), s.rect, s.net.clone()))
                    .collect();
                assert_eq!(
                    parent_core_shapes, frozen_core_fingerprint,
                    "{pdk} matched={matched} early={early_y}: child core must stay rigidly frozen"
                );
                // Re-export parent's `sig_out` coordinate and confirm invariance across `early_y`!
                let reexported = measure_term(
                    LineAxis::Y,
                    &LineTerm::Segment("sig_out".into()),
                    parent.graph.as_option().expect("graph"),
                    &res.drawn,
                    Some(final_rows),
                )
                .expect("re-exported signal");
                reexported_signals.push(reexported);
            }
            assert!(
                reexported_signals.windows(2).all(|w| w[0] == w[1]),
                "{pdk} matched={matched}: varying `early` must not shift re-exported `signal`: {reexported_signals:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Four-Stage Comparator Analogue (Switch XS, Preamp XA, Latch XL, Pump XC)
// ---------------------------------------------------------------------------

/// Build a simple frozen child stage (solved ONCE, never reopened!) with a
/// known horizontal `signal` line at `signal_y_nm`.
fn solve_simple_stage(pdk: &str, stage_name: &str, signal_y_nm: i64) -> SolvedChild {
    let mut m = empty_request(pdk);
    let net_name = format!("{stage_name}_sig");
    add_pin(
        &mut m,
        "in_p",
        &net_name,
        "m2",
        (0, signal_y_nm - 400, 800, signal_y_nm + 400),
    );
    add_boundary(&mut m, "out_b", BoundarySide::RIGHT, "m2");
    add_segment(&mut m, "sig", "m2", "in_p", "out_b", Direction::RIGHT, 0);
    m.placed.get_or_insert_default().bound_lines = vec![bound_single(
        "stage_sig",
        LineAxis::Y,
        signal_y_nm,
        term_segment("sig"),
    )];
    let res = lower_and_verify(&m).expect("child stage solves cleanly");
    let sig_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("sig".into()),
        m.graph.as_option().expect("graph"),
        &res.drawn,
        None,
    )
    .expect("stage signal measured");
    let shapes: Vec<Shape> = res.drawn.shapes.iter().map(|(_, s)| s.clone()).collect();
    let bbox = Rect::bounding(shapes.iter().map(|s| s.rect)).expect("stage bbox");
    SolvedChild {
        shapes,
        bbox,
        signal_quarter_nm: sig_q,
    }
}

#[test]
fn four_stage_comparator_analogue_switch_preamp_latch_pump_both_pdks() {
    for pdk in PDKS {
        // Solve all 4 child stages ONCE (each child is frozen; parent NEVER reopens any child!):
        //   XS (switch): signal at child y = 400 nm
        //   XA (preamp): mismatched core signal at child y = 900 nm
        //   XL (latch):  signal at child y = 500 nm
        //   XC (pump):   signal at child y = 300 nm (plus an upper row `pump_top` above it!)
        let xs = solve_simple_stage(pdk, "xs", 400);
        let xa = solve_preamp_core(pdk, false, 100); // mismatched core: signal = 900 nm
        let xl = solve_simple_stage(pdk, "xl", 500);
        let xc = solve_simple_stage(pdk, "xc", 300);

        // Place all 4 stages so their `signal` landmarks are collinear at y_comp = 1200 nm:
        //   XS placed at y_off = 800  (800 + 400 = 1200) in frame `xs` (frame 0, fixed!)
        //   XA placed at y_off = 300  (300 + 900 = 1200) in frame `xa` (frame 1, linked to XS)
        //   XL placed at y_off = 700  (700 + 500 = 1200) in frame `xl` (frame 2, linked to XA)
        //   XC placed at y_off = 900  (900 + 300 = 1200) in frame `xc` (frame 3, linked to XL)
        let y_comp = 1200_i64;
        let build_comparator =
            |signal_target: i64, upper_target: Option<i64>| -> lowering::Request {
                let mut m = empty_request(pdk);
                add_net(&mut m, "pump_hi");
                add_net(&mut m, "comp_bus");

                let stage_specs: [(&str, &str, &SolvedChild, i64, i64); 4] = [
                    ("xs", "xs_row", &xs, 0, 800),
                    ("xa", "xa_row", &xa, 3400, 300),
                    ("xl", "xl_row", &xl, 6800, 700),
                    ("xc", "xc_row", &xc, 10200, 900),
                ];

                let mut all_shapes: Vec<ShapeMessage> = Vec::new();
                let mut owners: Vec<placed::Owner> = Vec::new();
                let mut rows_vec: Vec<placed::Row> = Vec::new();
                let mut frames_vec: Vec<placed::Frame> = Vec::new();
                let mut placed_signals: Vec<(&str, request::PlacedLine)> = Vec::new();

                for (frame_name, row_name, child, fx, ry) in &stage_specs {
                    let mut frame_shapes = Vec::new();
                    for s in &child.shapes {
                        add_net(&mut m, &s.net);
                        let shifted = shift_shape(s, *fx, *ry);
                        let msg = proto_shape(
                            &shifted.layer,
                            &shifted.net,
                            (
                                shifted.rect.x0,
                                shifted.rect.y0,
                                shifted.rect.x1,
                                shifted.rect.y1,
                            ),
                        );
                        owners.push(placed::Owner {
                            shape: i32::try_from(all_shapes.len()).expect("idx"),
                            row: (*row_name).into(),
                            ..Default::default()
                        });
                        all_shapes.push(msg.clone());
                        frame_shapes.push(msg);
                    }
                    let env = shift_rect(child.bbox, *fx, *ry);
                    let env_msg = proto_rect(env.x0, env.y0, env.x1, env.y1);
                    let (_, sig_pl) = placed_line_from_child(
                        &Transform {
                            x: *fx,
                            y: *ry,
                            rotation: 0,
                            mirror: false,
                        },
                        LineAxis::Y,
                        child.signal_quarter_nm,
                        row_name,
                        *ry,
                        frame_name,
                        *fx,
                    )
                    .expect("stage landmark");
                    placed_signals.push((frame_name, sig_pl));

                    if *frame_name == "xc" {
                        // Upper row `pump_top` sits above `xc_row` in frame `xc` (top-to-bottom order).
                        let top_y0 = env.y1 + 600;
                        let top_rail = proto_shape(
                            "m1",
                            "pump_hi",
                            (*fx, top_y0 + 100, *fx + 1200, top_y0 + 300),
                        );
                        owners.push(placed::Owner {
                            shape: i32::try_from(all_shapes.len()).expect("idx"),
                            row: "pump_top".into(),
                            ..Default::default()
                        });
                        all_shapes.push(top_rail.clone());
                        frame_shapes.push(top_rail.clone());
                        rows_vec.push(placed::Row {
                            name: "pump_top".into(),
                            frame: "xc".into(),
                            offset: top_y0,
                            envelope: MessageField::some(proto_rect(
                                *fx,
                                top_y0,
                                *fx + 1200,
                                top_y0 + 400,
                            )),
                            rail: MessageField::some(placed::Contact {
                                name: "pump_top.rail".into(),
                                shape: MessageField::some(top_rail),
                                region: MessageField::some(proto_rect(
                                    *fx,
                                    top_y0 + 100,
                                    *fx + 1200,
                                    top_y0 + 300,
                                )),
                                kind: EnumValue::from(placed::contact::Kind::RAIL),
                                ..Default::default()
                            }),
                            ..Default::default()
                        });
                        rows_vec.push(placed::Row {
                            name: (*row_name).into(),
                            frame: (*frame_name).into(),
                            offset: *ry,
                            envelope: MessageField::some(env_msg),
                            ..Default::default()
                        });
                        let frame_env = proto_rect(
                            env.x0.min(*fx),
                            env.y0,
                            env.x1.max(*fx + 1200),
                            top_y0 + 400,
                        );
                        frames_vec.push(placed::Frame {
                            name: "xc".into(),
                            rows: vec!["pump_top".into(), "xc_row".into()],
                            offset: *fx,
                            envelope: MessageField::some(frame_env.clone()),
                            extent: MessageField::some(frame_env),
                            shapes: frame_shapes,
                            ..Default::default()
                        });
                    } else {
                        rows_vec.push(placed::Row {
                            name: (*row_name).into(),
                            frame: (*frame_name).into(),
                            offset: *ry,
                            envelope: MessageField::some(env_msg.clone()),
                            ..Default::default()
                        });
                        frames_vec.push(placed::Frame {
                            name: (*frame_name).into(),
                            rows: vec![(*row_name).into()],
                            offset: *fx,
                            envelope: MessageField::some(env_msg.clone()),
                            extent: MessageField::some(env_msg),
                            shapes: frame_shapes,
                            ..Default::default()
                        });
                    }
                }

                let rows = placed::Rows {
                    rows: rows_vec,
                    frames: frames_vec,
                    owners,
                    shapes: all_shapes.clone(),
                    least: vec![600],
                    stated: vec![proto_gap(600, true)],
                    frame_gaps: vec![proto_gap(400, true); 3],
                    align: MessageField::some(placed::Align {
                        align: Some(ProtoAlign::Links(Box::new(placed::align::Links {
                            links: vec![
                                placed::align::Link {
                                    frame: 1,
                                    reference: 0,
                                    row: "xa_row".into(),
                                    ref_row: "xs_row".into(),
                                    ..Default::default()
                                },
                                placed::align::Link {
                                    frame: 2,
                                    reference: 1,
                                    row: "xl_row".into(),
                                    ref_row: "xa_row".into(),
                                    ..Default::default()
                                },
                                placed::align::Link {
                                    frame: 3,
                                    reference: 2,
                                    row: "xc_row".into(),
                                    ref_row: "xl_row".into(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let ext = Rect::bounding(all_shapes.iter().map(|s| {
                    let r = s.rect.as_option().expect("rect");
                    Rect::new(r.x0, r.y0, r.x1, r.y1)
                }))
                .expect("comparator extent");
                let p = m.placed.get_or_insert_default();
                p.native_rows = MessageField::some(rows);
                p.shapes = all_shapes;
                p.extent = MessageField::some(proto_rect(ext.x0, ext.y0, ext.x1, ext.y1));

                // Top-level bus wire running right from a pin at x = 12400 to the right edge.
                add_pin(
                    &mut m,
                    "bus_in",
                    "comp_bus",
                    "m2",
                    (12400, 600, 13200, 1800),
                );
                add_boundary(&mut m, "bus_out", BoundarySide::RIGHT, "m2");
                add_segment(
                    &mut m,
                    "comp_sig",
                    "m2",
                    "bus_in",
                    "bus_out",
                    Direction::RIGHT,
                    0,
                );

                // Bind all 4 stages' signal landmarks + top-level `comp_sig` to `signal_target`.
                let mut bound = Vec::new();
                for (stage, pl) in placed_signals {
                    bound.push(bound_single(
                        &format!("{stage}_signal"),
                        LineAxis::Y,
                        signal_target,
                        term_placed(&pl.row, &pl.frame, pl.local_quarter_nm),
                    ));
                }
                bound.push(bound_single(
                    "comparator_signal",
                    LineAxis::Y,
                    signal_target,
                    term_segment("comp_sig"),
                ));
                if let Some(up_y) = upper_target {
                    bound.push(bound_single(
                        "pump_top_rail",
                        LineAxis::Y,
                        up_y,
                        term_rail("pump_top"),
                    ));
                }
                m.placed.get_or_insert_default().bound_lines = bound;
                m
            };

        // Initial `pump_top` rail centre = `xc.bbox.y1 + 900 + 600 + 200`.
        let initial_pump_top_centre = xc.bbox.y1 + 900 + 600 + 200;

        // Case 1: Fixed comparator height (`y_comp = 1000`) ACCEPTED!
        {
            let req = build_comparator(y_comp, None);
            let res = lower_and_verify(&req)
                .unwrap_or_else(|e| panic!("{pdk} comparator fixed height accepted: {e:?}"));
            assert_eq!(res.verified.len(), 5);
            for v in &res.verified {
                assert_eq!(v.measured_quarter_nm, i128::from(y_comp) * 4);
            }
        }

        // Case 2: Conflicting comparator height (`y_comp + 200 = 1200`) REJECTED with clear conflict!
        {
            let req = build_comparator(y_comp + 200, None);
            let (stopped, room) = room_for_failed(&req);
            let Failure::Constraint(cf) = failure_of(&stopped) else {
                panic!(
                    "{pdk}: conflicting comparator height must fail with certified conflict, got {:?}",
                    failure_of(&stopped)
                );
            };
            let conflict = cf.conflict.as_ref().expect("certified conflict");
            assert!(
                conflict
                    .rows
                    .iter()
                    .any(|r| r.reason.contains("xs_signal") || r.reason.contains("signal")),
                "{pdk}: conflict must name the fixed comparator signal line: {:?}",
                conflict.rows
            );
            assert!(
                room.is_none_or(|r| r.gaps.is_none()),
                "{pdk}: no gap can move fixed frame 0 comparator height"
            );
        }

        // Case 3: Feasible upper-row request (`pump_top` raised by +500 nm) ACCEPTED without
        // reopening any child solve!
        {
            let target_upper = initial_pump_top_centre + 500;
            let req = build_comparator(y_comp, Some(target_upper));
            let res = lower_and_verify(&req)
                .unwrap_or_else(|e| panic!("{pdk} comparator feasible upper row: {e:?}"));
            let dec = res
                .decision
                .as_ref()
                .expect("raising pump_top widens XC's upper gap");
            assert_eq!(dec.gaps, vec![1100], "{pdk}: XC upper gap 600 -> 1100");
            assert_eq!(res.verified.len(), 6);
            assert_eq!(
                res.verified[5].measured_quarter_nm,
                i128::from(target_upper) * 4
            );
            // Verify XC's child shapes were strictly rigid-translated by `(xc_frame.offset, xc_row.offset)`
            // (parent only translates child frame/row; child solve is NEVER reopened!).
            let final_rows = res.final_rows.as_ref().expect("final rows");
            let xc_row = final_rows
                .rows
                .iter()
                .find(|r| r.name == "xc_row")
                .expect("xc_row");
            let xc_frame = final_rows
                .frames
                .iter()
                .find(|f| f.name == "xc")
                .expect("xc frame");
            assert_eq!(
                xc_row.offset, 900,
                "{pdk}: xc_row stayed at signal alignment"
            );
            let expected_xc_shapes: Vec<Shape> = xc
                .shapes
                .iter()
                .map(|s| shift_shape(s, xc_frame.offset, xc_row.offset))
                .collect();
            let actual_xc_shapes: Vec<Shape> = final_rows
                .owners
                .iter()
                .filter(|(_, owner)| owner.as_str() == "xc_row")
                .map(|(s, _)| s.clone())
                .collect();
            assert_eq!(
                actual_xc_shapes, expected_xc_shapes,
                "{pdk}: XC child shapes must remain untouched (child solve never reopened)"
            );
        }

        // Case 4: Infeasible upper-row request (`pump_top` pushed 300 nm BELOW its minimum gap floor)
        // REJECTED with clear conflict and no feasible room!
        {
            let impossible_upper = initial_pump_top_centre - 300;
            let req = build_comparator(y_comp, Some(impossible_upper));
            let (stopped, room) = room_for_failed(&req);
            let Failure::Constraint(cf) = failure_of(&stopped) else {
                panic!(
                    "{pdk}: infeasible upper-row request must yield certified conflict, got {:?}",
                    failure_of(&stopped)
                );
            };
            let conflict = cf.conflict.as_ref().expect("certified conflict");
            assert!(
                conflict
                    .rows
                    .iter()
                    .any(|r| r.reason.contains("pump_top_rail")),
                "{pdk}: conflict names pump_top_rail: {:?}",
                conflict.rows
            );
            assert!(
                room.is_none_or(|r| r.gaps.is_none()),
                "{pdk}: infeasible upper-row below floor has no room"
            );
        }
    }
}
