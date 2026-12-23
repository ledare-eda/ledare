// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Dual-PDK (`gf180mcuD` and `sky130A`) bound-line positioning solver
//! verification tests.
//!
//! Covers:
//! - Coordinate frame consistency between `least_gaps` and `row_places` across
//!   `single_cut`, `decide`, `drawing`, `room_of`, `needed_room`,
//!   `site_room_of`, and `Top`/`Bottom`/`Named`/`Links`.
//! - `Constraints::summed` / `freed` replay when terms are temporarily pinned
//!   (pinned upper row in a sum, all-pinned sum, later frame moving in x, order
//!   discovery, access bounds, single-cut trial).
//! - All bound-line source forms (single conductor, unequal-width bisector,
//!   free/fixed rail, placed child line, mixed bisectors, all mirror axis
//!   sources matching `strips.rs`, multi-source agreement/disagreement, and
//!   missing/unavailable source diagnostics).
//! - Brute-force grid enumeration feasibility comparison on small grids.
//! - Negative shifts, all 8 orthogonal orientations, off-grid & quarter-nm
//!   residue conflicts, incompatible fixed lines, and disconnected frame groups.
//! - Matched and mismatched ADC preamp analogues with independent `early` wire.
//! - A subcell's own axis stood on the grid by a gap that the solve chooses.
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
    MeasuredLine, format_quarter_nm, measure_midpoint_quarter_nm, measure_term,
    placed_line_from_child, verify,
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
    let p = m.placed.get_or_insert_default();
    p.native_rows = MessageField::none();
    p.shapes.clear();
    p.extent = MessageField::none();
    p.abutting.clear();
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
/// base shapes, and pins (the positioning-test equivalent of `place_again`),
/// without reopening any child solve.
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

/// Materialize `req.graph` with `site_choices` (if `req.graph` carries
/// construction sites) so independent post-draw verification checks against the
/// materialized graph matching production `drew_checked`.
fn materialized_graph_for_verify(req: &Request, site_choices: &[(String, String)]) -> graph::Graph {
    if req.graph.sites.is_empty() {
        return req.graph.clone();
    }
    let checked = sites::checked(&req.graph).expect("valid sites");
    let tech = Tech::new(req.rules.clone()).expect("tech");
    let release = passes::release_context(&tech, &req.pins);
    sites::materialized(&checked, &req.stated, site_choices, true, Some(&release))
        .expect("materialized graph")
        .0
}

/// Run the full `first -> (place_again + drawing) -> independent post-draw verify`
/// pipeline on `proto_req`.
fn lower_and_verify(proto_req: &lowering::Request) -> Result<FullResult, Stopped> {
    let req = messages::request_of_message(proto_req).expect("valid lowering request");
    match first(&req, Limits::DEFAULT, &mut Untraced)? {
        Lowered::Drawn(drawn) => {
            let drawn = *drawn;
            let verify_graph = materialized_graph_for_verify(&req, &drawn.choices.sites);
            let verified = verify(
                &req.placed.bound_lines,
                &verify_graph,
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
            let (moved_rows, moved_shapes, moved_extent, expected_pins) =
                apply_decision(&req, &decision);
            // Preserve the original unmoved `Drawing.first` so production
            // `passes::drawing` -> `moved_again` moves pins exactly once!
            let draw_req = Drawing {
                first: req.clone(),
                decision: decision.clone(),
                native_rows: moved_rows.clone(),
                shapes: moved_shapes,
                extent: moved_extent,
            };
            let drawn = match drawing(&draw_req, Limits::DEFAULT, &mut Untraced)? {
                Lowered::Drawn(d) => *d,
                other => panic!("drawing did not draw: {other:?}"),
            };
            let site_choices: Vec<(String, String)> = decision
                .site_choices
                .iter()
                .map(|(s, a)| (s.clone(), a.clone()))
                .collect();
            let verify_graph = materialized_graph_for_verify(&req, &site_choices);
            let verified = verify(
                &req.placed.bound_lines,
                &verify_graph,
                &drawn,
                Some(&moved_rows),
                &expected_pins,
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
// 1. Coordinate frame consistency (`least_gaps` vs `row_places`)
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
// 2. Pinned sums, `freed` replay, frame x, orders, accesses,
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

            // HALF_TURN correspondence MUST be rejected as a mirror axis on BOTH X and Y!
            let mut ht_req = m.clone();
            ht_req
                .graph
                .get_or_insert_default()
                .correspondences
                .push(graph::Correspondence {
                    name: "ht_c".into(),
                    transform: EnumValue::from(CorrTransform::HALF_TURN),
                    about: MessageField::some(graph::Pair {
                        first: "pu".into(),
                        second: "pl".into(),
                        ..Default::default()
                    }),
                    pairs: vec![graph::Pair {
                        first: "vu".into(),
                        second: "vl".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            for (tag, axis) in [("half_turn_x", LineAxis::X), ("half_turn_y", LineAxis::Y)] {
                let mut req = ht_req.clone();
                req.placed.get_or_insert_default().bound_lines = vec![bound_mirror(
                    tag,
                    axis,
                    1500,
                    "ht",
                    vec![lowering::MirrorSource {
                        kind: Some(MirrorKind::Correspondence("ht_c".into())),
                        ..Default::default()
                    }],
                )];
                let err =
                    lower_and_verify(&req).expect_err(&format!("{pdk}/{tag} must be rejected"));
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

            // Fixed `about` MIRROR_Y correspondence whose ONLY pair is `across` on Y
            // (`TOP` / `BOTTOM` boundaries) MUST BE ACCEPTED (matching `strips.rs`), whereas a
            // free-centre MIRROR_Y correspondence with only `across` pairs MUST BE REJECTED!
            {
                let mut across_req = m.clone();
                add_net(&mut across_req, "edge_u");
                add_net(&mut across_req, "edge_l");
                add_pin(
                    &mut across_req,
                    "ep_u",
                    "edge_u",
                    "m2",
                    (1400, 2600, 1800, 2900),
                );
                add_pin(
                    &mut across_req,
                    "ep_l",
                    "edge_l",
                    "m2",
                    (1400, 100, 1800, 400),
                );
                add_boundary(&mut across_req, "b_top", BoundarySide::TOP, "m2");
                add_boundary(&mut across_req, "b_bot", BoundarySide::BOTTOM, "m2");
                add_segment(
                    &mut across_req,
                    "s_top",
                    "m2",
                    "ep_u",
                    "b_top",
                    Direction::UP,
                    0,
                );
                add_segment(
                    &mut across_req,
                    "s_bot",
                    "m2",
                    "ep_l",
                    "b_bot",
                    Direction::DOWN,
                    0,
                );
                let g = across_req.graph.get_or_insert_default();
                g.correspondences.push(graph::Correspondence {
                    name: "about_across".into(),
                    transform: EnumValue::from(CorrTransform::MIRROR_Y),
                    about: MessageField::some(graph::Pair {
                        first: "pu".into(),
                        second: "pl".into(),
                        ..Default::default()
                    }),
                    pairs: vec![graph::Pair {
                        first: "b_top".into(),
                        second: "b_bot".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                g.correspondences.push(graph::Correspondence {
                    name: "free_across".into(),
                    transform: EnumValue::from(CorrTransform::MIRROR_Y),
                    about: MessageField::some(graph::Pair {
                        first: "pu".into(),
                        second: "pl".into(),
                        ..Default::default()
                    }),
                    pairs: vec![graph::Pair {
                        first: "b_top".into(),
                        second: "b_bot".into(),
                        ..Default::default()
                    }],
                    free: vec![EnumValue::from(CorrAxis::Y)],
                    ..Default::default()
                });

                // Fixed `about` with only `across` pairs -> ACCEPTED and moves rows to y = 2000!
                let mut ok_req = across_req.clone();
                ok_req.placed.get_or_insert_default().bound_lines = vec![bound_mirror(
                    "about_across_ok",
                    LineAxis::Y,
                    2000,
                    "my_about_across",
                    vec![lowering::MirrorSource {
                        kind: Some(MirrorKind::Correspondence("about_across".into())),
                        ..Default::default()
                    }],
                )];
                let res = lower_and_verify(&ok_req)
                    .unwrap_or_else(|e| panic!("{pdk} fixed about across mirror: {e:?}"));
                assert_eq!(res.verified[0].measured_quarter_nm, 2000 * 4);

                // Free-centre correspondence with only `across` pairs -> REJECTED!
                let mut bad_free = across_req;
                bad_free.placed.get_or_insert_default().bound_lines = vec![bound_mirror(
                    "free_across_bad",
                    LineAxis::Y,
                    2000,
                    "my_free_across",
                    vec![lowering::MirrorSource {
                        kind: Some(MirrorKind::Correspondence("free_across".into())),
                        ..Default::default()
                    }],
                )];
                let err = lower_and_verify(&bad_free)
                    .expect_err("free-centre correspondence with only across pairs rejected");
                assert!(
                    matches!(
                        failure_of(&err),
                        Failure::Refused {
                            kind: RefusedKind::Request,
                            ..
                        }
                    ),
                    "{pdk}: expected Refused(Request) on free all-across correspondence, got {:?}",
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

        // Exhaustively enumerate all feasible (y1, y2) on the PDK grid whose
        // midpoint also lies on the manufacturing grid (`mid % grid == 0`).
        let mut feasible_targets: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
        let mut y1 = y1_min;
        while y1 <= y1_max {
            let mut y2 = y2_min;
            while y2 <= y2_max {
                if (y2 - y1).abs() >= c2c && (y1 + y2) % 2 == 0 {
                    let mid = (y1 + y2) / 2;
                    if mid % grid == 0 {
                        feasible_targets.entry(mid).or_insert((y1, y2));
                    }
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
            if target % grid != 0 {
                let err = actual.expect_err("off-grid target must fail");
                assert!(
                    matches!(
                        failure_of(&err),
                        Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                    ),
                    "{pdk}: off-grid target {target} nm must fail with Held::OffGrid, got {:?}",
                    failure_of(&err)
                );
            } else if let Ok(res) = actual {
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
                let decoded = messages::request_of_message(&m).expect("decoded rows");
                let rows_ref = decoded.placed.native_rows.as_ref();
                let (parent_axis, placed_line) = placed_line_from_child(
                    &transform,
                    LineAxis::Y,
                    500, // child y = 125 nm
                    "right_mid",
                    "right",
                    rows_ref,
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

            // Off-grid fixed placed target (103 nm == 412 quarter-nm) MUST STILL be rejected with
            // Held::OffGrid even though `rhs == 0`!
            let mut off_grid_fixed = m.clone();
            off_grid_fixed.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "off_grid_fixed_103",
                LineAxis::Y,
                103,
                term_placed("", "", 103 * 4),
            )];
            let err = lower_and_verify(&off_grid_fixed).expect_err("off-grid 103 nm rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid on fixed 103 nm target, got {:?}",
                failure_of(&err)
            );

            // Off-grid movable-row target (row at 1200 nm + 3 nm local offset = 1203 nm) MUST
            // STILL be rejected with Held::OffGrid even though `$row = 1200` is on-grid!
            let mut off_grid_row = build_two_frame_middle_rail(pdk, "named", true, false);
            off_grid_row.placed.get_or_insert_default().bound_lines = vec![bound_single(
                "off_grid_row_1203",
                LineAxis::Y,
                1203,
                term_placed("left_mid", "left", -400 * 4 + 3 * 4),
            )];
            let err = lower_and_verify(&off_grid_row).expect_err("off-grid 1203 nm rejected");
            assert!(
                matches!(
                    failure_of(&err),
                    Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
                ),
                "{pdk}: expected Held::OffGrid on 1203 nm target, got {:?}",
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

struct SolvedCore {
    shapes: Vec<Shape>,
    bbox: Rect,
    fp_quarter_nm: i128,
    fn_quarter_nm: i128,
    early_quarter_nm: i128,
    signal_quarter_nm: i128,
}

/// Exact whole-frame alignment shift `(a - b) / 4` nm aligning a second frame's
/// landmark `b` (in quarter nm) to a reference frame's landmark `a` (in quarter
/// nm), per `docs/proposals/done/physical_interface_checks.md`. Requires `(a - b)`
/// divisible by `4 * grid` without rounding.
fn exact_align_shift_nm(
    ref_name: &str,
    a_quarter_nm: i128,
    frame_name: &str,
    b_quarter_nm: i128,
    grid: i64,
) -> Result<i64, String> {
    let diff = a_quarter_nm
        .checked_sub(b_quarter_nm)
        .ok_or_else(|| "alignment difference overflows 128 bits".to_string())?;
    let step = 4 * i128::from(grid);
    if diff % step != 0 {
        return Err(format!(
            "cannot align {frame_name} ({}) to {ref_name} ({}) on {grid} nm grid",
            format_quarter_nm(b_quarter_nm),
            format_quarter_nm(a_quarter_nm),
        ));
    }
    i64::try_from(diff / 4).map_err(|_| "alignment shift overflows 64 bits".to_string())
}

/// Solve the private core of an ADC preamp ONCE (never reopened by the parent!),
/// producing `fp`, `fn`, and an independent `early` wire, and extracting exact
/// `midline(fp, fn)` in quarter nm from the finished core geometry.
fn solve_preamp_core(pdk: &str, matched: bool, early_y: i64) -> SolvedCore {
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
    let g = m.graph.as_option().expect("graph");
    let fp_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("fp".into()),
        g,
        &res.drawn,
        None,
    )
    .expect("fp measured");
    let fn_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("fn".into()),
        g,
        &res.drawn,
        None,
    )
    .expect("fn measured");
    let early_q = measure_term(
        LineAxis::Y,
        &LineTerm::Segment("early".into()),
        g,
        &res.drawn,
        None,
    )
    .expect("early measured");
    assert_eq!(early_q, i128::from(early_y) * 4);
    let signal_quarter_nm =
        measure_midpoint_quarter_nm(fp_q, fn_q).expect("exact quarter-nm midline(fp, fn)");
    let shapes: Vec<Shape> = res.drawn.shapes.iter().map(|(_, s)| s.clone()).collect();
    let bbox = Rect::bounding(shapes.iter().map(|s| s.rect)).expect("core bbox");
    SolvedCore {
        shapes,
        bbox,
        fp_quarter_nm: fp_q,
        fn_quarter_nm: fn_q,
        early_quarter_nm: early_q,
        signal_quarter_nm,
    }
}

struct SolvedPreamp {
    child: SolvedChild,
    fp_quarter_nm: i128,
    fn_quarter_nm: i128,
    early_quarter_nm: i128,
    tie_rail_quarter_nm: i128,
    logic_gap_nm: i64,
}

/// Solve the parent ADC preamp ONCE by placing the frozen private core in frame
/// `core`, computing the exact whole-frame vertical translation aligning the
/// `logic` frame's `tie` rail to the core's measured `midline(fp, fn)` (with a
/// fixed internal gap above `logic_bot`, never fudging gaps), lowering the
/// parent preamp without reopening the core, and re-exporting the actual
/// aligned landmark in the preamp's coordinates.
fn solve_preamp(pdk: &str, matched: bool, early_y: i64) -> SolvedPreamp {
    let tech = Tech::new(request_testing::descriptor(pdk)).expect("tech");
    let grid = tech.grid();
    let core = solve_preamp_core(pdk, matched, early_y);
    let frozen_core_fingerprint: Vec<(String, Rect, String)> = core
        .shapes
        .iter()
        .map(|s| (s.layer.clone(), s.rect, s.net.clone()))
        .collect();

    // Unshifted `logic` frame geometry (fixed internal gap of 1100 nm between
    // `logic_bot` at local y = 0..800 and `tie_row` at local y = 1900..2700;
    // `tie` rail sits at local y = 2000..2600 -> local centre 2300 nm).
    let fixed_logic_gap = 1100_i64;
    let tie_local_offset = 800 + fixed_logic_gap; // 1900
    let tie_local_centre_q = i128::from(tie_local_offset + 400) * 4; // 2300 * 4
    let logic_shift_nm = exact_align_shift_nm(
        "core.signal",
        core.signal_quarter_nm,
        "logic.tie",
        tie_local_centre_q,
        grid,
    )
    .expect("exact whole-frame alignment of logic frame to core.signal");

    let logic_x0 = core.bbox.x1 + 1400;
    let logic_x1 = logic_x0 + 1600;
    let bot_y0 = logic_shift_nm;
    let bot_y1 = bot_y0 + 800;
    let tie_y0 = logic_shift_nm + tie_local_offset;
    let tie_y1 = tie_y0 + 800;

    let mut parent = empty_request(pdk);
    add_net(&mut parent, "vss");
    add_net(&mut parent, "tie");

    let tie_rail = proto_shape(
        "m1",
        "tie",
        (logic_x0, tie_y0 + 100, logic_x1, tie_y1 - 100),
    );
    let logic_bot_rail = proto_shape(
        "m1",
        "vss",
        (logic_x0, bot_y0 + 100, logic_x1, bot_y1 - 100),
    );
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
    let logic_env = proto_rect(logic_x0, bot_y0, logic_x1, tie_y1);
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
                offset: tie_y0,
                envelope: MessageField::some(proto_rect(logic_x0, tie_y0, logic_x1, tie_y1)),
                rail: MessageField::some(placed::Contact {
                    name: "tie_row.rail".into(),
                    shape: MessageField::some(tie_rail.clone()),
                    region: MessageField::some(proto_rect(
                        logic_x0,
                        tie_y0 + 100,
                        logic_x1,
                        tie_y1 - 100,
                    )),
                    kind: EnumValue::from(placed::contact::Kind::RAIL),
                    ..Default::default()
                }),
                ..Default::default()
            },
            placed::Row {
                name: "logic_bot".into(),
                frame: "logic".into(),
                offset: bot_y0,
                envelope: MessageField::some(proto_rect(logic_x0, bot_y0, logic_x1, bot_y1)),
                rail: MessageField::some(placed::Contact {
                    name: "logic_bot.rail".into(),
                    shape: MessageField::some(logic_bot_rail.clone()),
                    region: MessageField::some(proto_rect(
                        logic_x0,
                        bot_y0 + 100,
                        logic_x1,
                        bot_y1 - 100,
                    )),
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
                offset: logic_x0,
                envelope: MessageField::some(logic_env.clone()),
                extent: MessageField::some(logic_env),
                shapes: vec![tie_rail.clone(), logic_bot_rail.clone()],
                ..Default::default()
            },
        ],
        pins: vec![placed::Pin {
            name: "tie_row.rail".into(),
            shape: MessageField::some(tie_rail),
            ..Default::default()
        }],
        anchors: vec![placed::Anchor {
            name: "tie_row.rail".into(),
            row: "tie_row".into(),
            ..Default::default()
        }],
        owners,
        shapes: rows_shapes.clone(),
        // Fixed (pinned) internal logic gap: whole-frame alignment must NOT fudge this gap!
        least: vec![fixed_logic_gap],
        stated: vec![proto_gap(fixed_logic_gap, false)],
        frame_gaps: vec![proto_gap(logic_x0 - core.bbox.x1, true)],
        // Align `logic`'s `tie_row` directly to `core`'s `core_row` at the exact
        // whole-frame translation computed from `core.signal` and `logic.tie`!
        align: MessageField::some(placed::Align {
            align: Some(ProtoAlign::Links(Box::new(placed::align::Links {
                links: vec![placed::align::Link {
                    frame: 1,
                    reference: 0,
                    row: "tie_row".into(),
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
        core.bbox.x0.min(logic_x0),
        core.bbox.y0.min(bot_y0),
        core.bbox.x1.max(logic_x1),
        core.bbox.y1.max(tie_y1),
    ));

    // Parent routing on `tie` (unconstrained by `bound_lines` — never used as a stand-in
    // for the re-exported core landmark!).
    add_pin_with_source(
        &mut parent,
        "p_tie",
        "tie_row.rail",
        "tie",
        "m1",
        (logic_x0, tie_y0 + 100, logic_x1, tie_y1 - 100),
    );
    add_via(&mut parent, "v_tie", "m1", "m2", Some("p_tie"), None);
    add_boundary(&mut parent, "b_tie", BoundarySide::RIGHT, "m2");
    add_segment(
        &mut parent,
        "tie_out",
        "m2",
        "v_tie",
        "b_tie",
        Direction::RIGHT,
        0,
    );

    // Derive the placed child landmark via `placed_line_from_child` against the decoded rows.
    let decoded_parent = messages::request_of_message(&parent).expect("decoded parent");
    let (sig_axis, core_sig_placed) = placed_line_from_child(
        &Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
        LineAxis::Y,
        core.signal_quarter_nm,
        "core_row",
        "core",
        decoded_parent.placed.native_rows.as_ref(),
    )
    .expect("core signal landmark");
    assert_eq!(sig_axis, LineAxis::Y);

    let res = lower_and_verify(&parent).unwrap_or_else(|e| {
        panic!("{pdk} matched={matched} early={early_y}: parent preamp failed: {e:?}")
    });
    assert!(
        res.decision.is_none(),
        "{pdk} matched={matched} early={early_y}: whole-frame alignment needs no gap widening"
    );
    let final_rows = res.final_rows.as_ref().expect("final rows");

    // Verify `logic`'s fixed internal gap above `logic_bot` stayed strictly intact!
    let final_tie = final_rows
        .rows
        .iter()
        .find(|r| r.name == "tie_row")
        .expect("tie_row");
    let final_bot = final_rows
        .rows
        .iter()
        .find(|r| r.name == "logic_bot")
        .expect("logic_bot");
    let actual_logic_gap = final_tie.envelope.y0 - final_bot.envelope.y1;
    assert_eq!(
        actual_logic_gap, fixed_logic_gap,
        "{pdk} matched={matched} early={early_y}: logic internal gap must not be fudged"
    );

    // Confirm child core shapes were NEVER modified (child solve never reopened!).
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

    // Measure BOTH the placed child landmark and the aligned logic `tie` rail directly from
    // the finished parent preamp geometry, and re-export the actual aligned landmark!
    let g = parent.graph.as_option().expect("graph");
    let reexported_q = measure_term(
        LineAxis::Y,
        &LineTerm::Placed(core_sig_placed),
        g,
        &res.drawn,
        Some(final_rows),
    )
    .expect("measured placed core signal in preamp");
    let tie_rail_q = measure_term(
        LineAxis::Y,
        &LineTerm::RailRow("tie_row".into()),
        g,
        &res.drawn,
        Some(final_rows),
    )
    .expect("measured tie rail in preamp");
    assert_eq!(
        reexported_q, tie_rail_q,
        "{pdk} matched={matched} early={early_y}: logic tie rail must align exactly to core.signal"
    );
    assert_eq!(reexported_q, core.signal_quarter_nm);

    // Collect finished preamp shapes (placed rows' shapes + routed parent shapes) as frozen child.
    let mut shapes = final_rows.shapes.clone();
    shapes.extend(res.drawn.shapes.iter().map(|(_, s)| s.clone()));
    let bbox = Rect::bounding(shapes.iter().map(|s| s.rect)).expect("preamp bbox");

    SolvedPreamp {
        child: SolvedChild {
            shapes,
            bbox,
            signal_quarter_nm: reexported_q,
        },
        fp_quarter_nm: core.fp_quarter_nm,
        fn_quarter_nm: core.fn_quarter_nm,
        early_quarter_nm: core.early_quarter_nm,
        tie_rail_quarter_nm: tie_rail_q,
        logic_gap_nm: actual_logic_gap,
    }
}

#[test]
fn adc_preamp_matched_and_mismatched_analogues_with_independent_early_both_pdks() {
    for pdk in PDKS {
        for matched in [true, false] {
            let expected_mid_q: i128 = if matched { 800 * 4 } else { 900 * 4 };
            let mut solved_variants = Vec::new();
            // Vary `early` widely across runs (even extending the core's bbox far below/above!)
            // and verify `early` moves independently while `fp`, `fn`, `midline(fp, fn)`, the
            // whole-frame alignment to `logic.tie`, and the re-exported landmark stay intact!
            for early_y in [-800_i64, 800, 2600] {
                let preamp = solve_preamp(pdk, matched, early_y);
                assert_eq!(preamp.early_quarter_nm, i128::from(early_y) * 4);
                assert_eq!(preamp.child.signal_quarter_nm, expected_mid_q);
                assert_eq!(preamp.tie_rail_quarter_nm, expected_mid_q);
                assert_eq!(preamp.logic_gap_nm, 1100);
                solved_variants.push(preamp);
            }
            // Confirm `early` actually varied while `fp`, `fn`, and re-exported `signal` stayed constant.
            assert_ne!(
                solved_variants[0].early_quarter_nm,
                solved_variants[1].early_quarter_nm
            );
            assert_ne!(
                solved_variants[1].early_quarter_nm,
                solved_variants[2].early_quarter_nm
            );
            for w in solved_variants.windows(2) {
                assert_eq!(w[0].fp_quarter_nm, w[1].fp_quarter_nm);
                assert_eq!(w[0].fn_quarter_nm, w[1].fn_quarter_nm);
                assert_eq!(w[0].child.signal_quarter_nm, w[1].child.signal_quarter_nm);
                assert_eq!(w[0].tie_rail_quarter_nm, w[1].tie_rail_quarter_nm);
            }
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
        let tech = Tech::new(request_testing::descriptor(pdk)).expect("tech");
        let grid = tech.grid();

        // First exercise exact `(a - b) / 4` fractional alignment on the PDK grid:
        //   - Compatible fractional landmarks (410 quarter-nm = 102.5 nm vs
        //     390 quarter-nm = 97.5 nm on a 5 nm grid) align with a legal 5 nm shift!
        //   - Incompatible fractional landmarks (410 vs 400 on a 5 nm grid) are refused
        //     without rounding, naming both occurrences, values, and grid!
        {
            let shift = exact_align_shift_nm("XS.signal", 410, "XA.signal", 390, grid)
                .expect("410 vs 390 aligns with 5 nm shift on 5 nm grid");
            assert_eq!(shift, 5, "{pdk}: (410 - 390) / 4 == 5 nm");

            // End-to-end check on row-anchored fractional landmarks across
            // two linked frames: translate frame `right` vertically by
            // `shift = +5 nm` so `right_mid` (offset 1605, local 390 quarter-nm)
            // aligns with `left_mid` (offset 1600, local 410 quarter-nm) at
            // `1600*4 + 410 = 1605*4 + 390 = 6810` quarter-nm (1702.5 nm).
            // Binding `midpoint(Placed(right_mid, 390), Placed(left_bot, 390))`
            // to `1100 nm` widens the free gap below `left_mid` by +400 nm,
            // moving BOTH linked rows together through redraw while keeping
            // their fractional landmarks aligned at `8410` quarter-nm (2102.5 nm).
            let mut frac_req = build_two_frame_middle_rail(pdk, "links", true, false);
            let shift_y_rect = |r: &mut RectMessage| {
                r.y0 += shift;
                r.y1 += shift;
            };
            let shift_y_shape = |s: &mut ShapeMessage| {
                if let Some(r) = s.rect.as_option_mut() {
                    shift_y_rect(r);
                }
            };
            {
                let p = frac_req.placed.as_option_mut().expect("placed");
                let nr = p.native_rows.as_option_mut().expect("native_rows");
                for r in &mut nr.rows {
                    if r.frame == "right" {
                        r.offset += shift;
                        if let Some(env) = r.envelope.as_option_mut() {
                            shift_y_rect(env);
                        }
                        if let Some(rail) = r.rail.as_option_mut() {
                            if let Some(s) = rail.shape.as_option_mut() {
                                shift_y_shape(s);
                            }
                            if let Some(reg) = rail.region.as_option_mut() {
                                shift_y_rect(reg);
                            }
                        }
                    }
                }
                for f in &mut nr.frames {
                    if f.name == "right" {
                        if let Some(env) = f.envelope.as_option_mut() {
                            shift_y_rect(env);
                        }
                        if let Some(ext) = f.extent.as_option_mut() {
                            shift_y_rect(ext);
                        }
                        for s in &mut f.shapes {
                            shift_y_shape(s);
                        }
                    }
                }
                for (idx, s) in nr.shapes.iter_mut().enumerate() {
                    if nr.owners.iter().any(|o| {
                        o.shape == i32::try_from(idx).unwrap() && o.row.starts_with("right_")
                    }) {
                        shift_y_shape(s);
                    }
                }
                for s in &mut p.shapes {
                    if s.rect.as_option().is_some_and(|r| r.x0 >= 3400) {
                        shift_y_shape(s);
                    }
                }
                for pin in &mut nr.pins {
                    if pin.name.starts_with("right_")
                        && let Some(s) = pin.shape.as_option_mut()
                    {
                        shift_y_shape(s);
                    }
                }
                for pin in &mut frac_req.pins {
                    if pin.name.starts_with("right_")
                        && let Some(s) = pin.shape.as_option_mut()
                    {
                        shift_y_shape(s);
                    }
                }
                p.bound_lines = vec![bound_midpoint(
                    "fractional_aligned_mid",
                    LineAxis::Y,
                    1100,
                    term_placed("right_mid", "", 390),
                    term_placed("left_bot", "", 390),
                )];
            }
            let frac_res = lower_and_verify(&frac_req)
                .unwrap_or_else(|e| panic!("{pdk} compatible fractional alignment: {e:?}"));
            let frac_dec = frac_res
                .decision
                .as_ref()
                .expect("1100 nm target requires widening free lower gap");
            assert_eq!(
                frac_dec.gaps[1], 1200,
                "{pdk}: lower gap widens 800 -> 1200"
            );
            assert_eq!(frac_res.verified[0].measured_quarter_nm, 1100 * 4);
            let moved_rows = frac_res.final_rows.as_ref().expect("final_rows");
            let left_moved = measure_term(
                LineAxis::Y,
                &LineTerm::Placed(request::PlacedLine {
                    row: "left_mid".into(),
                    frame: String::new(),
                    local_quarter_nm: 410,
                    source_id: String::new(),
                }),
                frac_req.graph.as_option().expect("graph"),
                &frac_res.drawn,
                Some(moved_rows),
            )
            .expect("measure left_mid landmark after redraw");
            let right_moved = measure_term(
                LineAxis::Y,
                &LineTerm::Placed(request::PlacedLine {
                    row: "right_mid".into(),
                    frame: String::new(),
                    local_quarter_nm: 390,
                    source_id: String::new(),
                }),
                frac_req.graph.as_option().expect("graph"),
                &frac_res.drawn,
                Some(moved_rows),
            )
            .expect("measure right_mid landmark after redraw");
            assert_eq!(
                left_moved, 8410,
                "{pdk}: left_mid fractional landmark moves to 2102.5 nm"
            );
            assert_eq!(
                right_moved, left_moved,
                "{pdk}: linked right_mid fractional landmark stays aligned with left_mid after redraw"
            );

            let bad_err = exact_align_shift_nm("XS.signal", 410, "XA.signal", 400, grid)
                .expect_err("410 vs 400 cannot align on 5 nm grid");
            assert!(
                bad_err.contains("XS.signal")
                    && bad_err.contains("XA.signal")
                    && bad_err.contains("102.5 nm")
                    && bad_err.contains("100 nm")
                    && bad_err.contains(&format!("{grid} nm")),
                "{pdk}: incompatible alignment diagnostic must name occurrences, values, and grid: {bad_err}"
            );
        }

        // Solve all 4 child stages ONCE (each child is frozen; parent NEVER reopens any child!):
        //   XS (switch): signal at child y = 400 nm
        //   XA (actual parent preamp, mismatched variant!): re-exported aligned signal = 900 nm
        //   XL (latch):  signal at child y = 500 nm
        //   XC (pump):   signal at child y = 300 nm (plus an upper row `pump_top` above it!)
        let xs = solve_simple_stage(pdk, "xs", 400);
        let xa_preamp = solve_preamp(pdk, false, 100);
        let xa = &xa_preamp.child;
        let xl = solve_simple_stage(pdk, "xl", 500);
        let xc = solve_simple_stage(pdk, "xc", 300);

        // Compute every stage's aligned vertical frame offset via exact `(a - b) / 4` alignment!
        let xs_y = 800_i64;
        let y_comp_q = xs.signal_quarter_nm + 4 * i128::from(xs_y);
        assert_eq!(y_comp_q % 4, 0);
        let y_comp = i64::try_from(y_comp_q / 4).expect("y_comp");
        let xa_y = exact_align_shift_nm(
            "XS.signal",
            y_comp_q,
            "XA.signal",
            xa.signal_quarter_nm,
            grid,
        )
        .expect("align XA to XS");
        let xl_y = exact_align_shift_nm(
            "XA.signal",
            xa.signal_quarter_nm + 4 * i128::from(xa_y),
            "XL.signal",
            xl.signal_quarter_nm,
            grid,
        )
        .expect("align XL to XA");
        let xc_y = exact_align_shift_nm(
            "XL.signal",
            xl.signal_quarter_nm + 4 * i128::from(xl_y),
            "XC.signal",
            xc.signal_quarter_nm,
            grid,
        )
        .expect("align XC to XL");
        assert_eq!(y_comp, 1200);
        assert_eq!((xs_y, xa_y, xl_y, xc_y), (800, 300, 700, 900));

        // Lay out horizontal frame offsets non-overlappingly from each stage's actual bbox.
        let frame_gap = 1000_i64;
        let xs_x = 0_i64;
        let xa_x = xs_x + xs.bbox.x1 + frame_gap - xa.bbox.x0;
        let xl_x = xa_x + xa.bbox.x1 + frame_gap - xl.bbox.x0;
        let xc_x = xl_x + xl.bbox.x1 + frame_gap - xc.bbox.x0;

        let build_comparator = |xa_signal_target: i64,
                                upper_target: Option<i64>|
         -> (
            lowering::Request,
            Vec<(&'static str, request::PlacedLine)>,
        ) {
            let mut m = empty_request(pdk);
            add_net(&mut m, "pump_hi");
            add_net(&mut m, "comp_bus");

            let stage_specs: [(&'static str, &'static str, &SolvedChild, i64, i64); 4] = [
                ("xs", "xs_row", &xs, xs_x, xs_y),
                ("xa", "xa_row", xa, xa_x, xa_y),
                ("xl", "xl_row", &xl, xl_x, xl_y),
                ("xc", "xc_row", &xc, xc_x, xc_y),
            ];

            let mut all_shapes: Vec<ShapeMessage> = Vec::new();
            let mut owners: Vec<placed::Owner> = Vec::new();
            let mut rows_vec: Vec<placed::Row> = Vec::new();
            let mut frames_vec: Vec<placed::Frame> = Vec::new();
            let mut max_x1 = 0_i64;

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
                max_x1 = max_x1.max(env.x1);

                if *frame_name == "xc" {
                    let top_y0 = env.y1 + 600;
                    let top_x0 = env.x0;
                    let top_x1 = env.x1.max(env.x0 + 1200);
                    max_x1 = max_x1.max(top_x1);
                    let top_rail = proto_shape(
                        "m1",
                        "pump_hi",
                        (top_x0, top_y0 + 100, top_x1, top_y0 + 300),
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
                            top_x0,
                            top_y0,
                            top_x1,
                            top_y0 + 400,
                        )),
                        rail: MessageField::some(placed::Contact {
                            name: "pump_top.rail".into(),
                            shape: MessageField::some(top_rail),
                            region: MessageField::some(proto_rect(
                                top_x0,
                                top_y0 + 100,
                                top_x1,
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
                    let frame_env =
                        proto_rect(env.x0.min(top_x0), env.y0, env.x1.max(top_x1), top_y0 + 400);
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
                frame_gaps: vec![proto_gap(frame_gap, true); 3],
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

            // Top-level bus wire running right past XC to the right edge.
            let bus_x0 = max_x1 + 1000;
            add_pin(
                &mut m,
                "bus_in",
                "comp_bus",
                "m2",
                (bus_x0, y_comp - 600, bus_x0 + 800, y_comp + 600),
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

            // Derive each stage's `PlacedLine` from the decoded rows.
            let decoded_m = messages::request_of_message(&m).expect("decoded comparator");
            let rows_ref = decoded_m.placed.native_rows.as_ref();
            let mut placed_signals = Vec::new();
            for (frame_name, row_name, child, fx, ry) in &stage_specs {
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
                    frame_name,
                    rows_ref,
                )
                .expect("stage landmark");
                placed_signals.push((*frame_name, sig_pl));
            }

            // Constrain **XA ALONE** (NEVER XS!) so alignment propagation from XS -> XA is
            // genuinely tested by the solver!
            let xa_pl = &placed_signals
                .iter()
                .find(|(s, _)| *s == "xa")
                .expect("xa landmark")
                .1;
            let mut bound = vec![bound_single(
                "xa_signal",
                LineAxis::Y,
                xa_signal_target,
                term_placed(&xa_pl.row, &xa_pl.frame, xa_pl.local_quarter_nm),
            )];
            if let Some(up_y) = upper_target {
                bound.push(bound_single(
                    "pump_top_rail",
                    LineAxis::Y,
                    up_y,
                    term_rail("pump_top"),
                ));
            }
            m.placed.get_or_insert_default().bound_lines = bound;
            (m, placed_signals)
        };

        let initial_pump_top_centre = xc.bbox.y1 + xc_y + 600 + 200;

        // Case 1: Constrain XA alone to the fixed height anchored by XS (`y_comp = 1200`) ->
        // passes, verifies, and ALL 4 stages stay collinear at `y_comp`!
        {
            let (req, placed_signals) = build_comparator(y_comp, None);
            let res = lower_and_verify(&req)
                .unwrap_or_else(|e| panic!("{pdk} comparator XA at fixed XS height: {e:?}"));
            assert_eq!(res.verified.len(), 1);
            assert_eq!(res.verified[0].measured_quarter_nm, y_comp_q);
            let final_rows = res.final_rows.as_ref().expect("final rows");
            let g = req.graph.as_option().expect("graph");
            for (stage, pl) in &placed_signals {
                let measured = measure_term(
                    LineAxis::Y,
                    &LineTerm::Placed(pl.clone()),
                    g,
                    &res.drawn,
                    Some(final_rows),
                )
                .expect("measure stage signal");
                assert_eq!(
                    measured, y_comp_q,
                    "{pdk}: stage {stage} signal must remain aligned at {y_comp} nm"
                );
            }
        }

        // Case 2: Constrain XA ALONE to a conflicting height (`y_comp + 200`) with NO direct
        // constraint on XS -> fails with a certified conflict explicitly identifying BOTH
        // `xa_signal` AND the alignment linking XA to XS's fixed frame-0 anchor!
        {
            let (req, _) = build_comparator(y_comp + 200, None);
            let (stopped, room) = room_for_failed(&req);
            let Failure::Constraint(cf) = failure_of(&stopped) else {
                panic!(
                    "{pdk}: conflicting XA height must fail with certified conflict, got {:?}",
                    failure_of(&stopped)
                );
            };
            let conflict = cf.conflict.as_ref().expect("certified conflict");
            assert!(
                conflict.rows.iter().any(|r| r.reason.contains("xa_signal")),
                "{pdk}: conflict must name XA's bound line: {:?}",
                conflict.rows
            );
            assert!(
                conflict
                    .rows
                    .iter()
                    .any(|r| r.reason.contains("xs") && r.reason.contains("aligned")),
                "{pdk}: conflict must explicitly identify the XS anchor / alignment linking XA to XS: {:?}",
                conflict.rows
            );
            assert!(
                !conflict.rows.iter().any(|r| r.reason.contains("xs_signal")),
                "{pdk}: conflict must not rely on a direct constraint on XS: {:?}",
                conflict.rows
            );
            assert!(
                room.is_none_or(|r| r.gaps.is_none()),
                "{pdk}: no gap can move XA past its fixed XS alignment anchor"
            );
        }

        // Case 3: Feasible upper-row request (`pump_top` raised by +500 nm) alongside XA at
        // `y_comp` -> ACCEPTED without reopening any child solve!
        {
            let target_upper = initial_pump_top_centre + 500;
            let (req, _) = build_comparator(y_comp, Some(target_upper));
            let res = lower_and_verify(&req)
                .unwrap_or_else(|e| panic!("{pdk} comparator feasible upper row: {e:?}"));
            let dec = res
                .decision
                .as_ref()
                .expect("raising pump_top widens XC's upper gap");
            assert_eq!(dec.gaps, vec![1100], "{pdk}: XC upper gap 600 -> 1100");
            assert_eq!(res.verified.len(), 2);
            assert_eq!(
                res.verified[1].measured_quarter_nm,
                i128::from(target_upper) * 4
            );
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
                xc_row.offset, xc_y,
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
            let xa_row = final_rows
                .rows
                .iter()
                .find(|r| r.name == "xa_row")
                .expect("xa_row");
            let xa_frame = final_rows
                .frames
                .iter()
                .find(|f| f.name == "xa")
                .expect("xa frame");
            let expected_xa_shapes: Vec<Shape> = xa
                .shapes
                .iter()
                .map(|s| shift_shape(s, xa_frame.offset, xa_row.offset))
                .collect();
            let actual_xa_shapes: Vec<Shape> = final_rows
                .owners
                .iter()
                .filter(|(_, owner)| owner.as_str() == "xa_row")
                .map(|(s, _)| s.clone())
                .collect();
            assert_eq!(
                actual_xa_shapes, expected_xa_shapes,
                "{pdk}: XA parent preamp shapes must remain untouched (child solve never reopened)"
            );
        }

        // Case 4: Infeasible upper-row request (`pump_top` pushed 300 nm BELOW its minimum gap floor)
        // REJECTED with clear conflict and no feasible room!
        {
            let impossible_upper = initial_pump_top_centre - 300;
            let (req, _) = build_comparator(y_comp, Some(impossible_upper));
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

// ---------------------------------------------------------------------------
// 8. Row-only PlacedLine anchoring in a later frame (before & after X movement,
//    including 90°/270° quarter turns) on both PDKs
// ---------------------------------------------------------------------------

#[test]
fn row_only_placed_line_in_later_frame_with_quarter_turns_and_frame_shift_both_pdks() {
    for pdk in PDKS {
        for rotation in [0, 90, 180, 270] {
            for mirror in [false, true] {
                let base = build_two_frame_middle_rail(pdk, "named", true, false);
                let decoded = messages::request_of_message(&base).expect("decoded rows");
                let rows_ref = decoded.placed.native_rows.as_ref();
                // Place child on `right_mid` in later frame `right` (frame.offset = 3400,
                // row.offset = 1600) with a non-zero local shift inside that frame!
                let transform = Transform {
                    x: 3400 + 250,
                    y: 1600 + 100,
                    rotation,
                    mirror,
                };
                // Row-only reference (`frame = ""`) — MUST subtract `right.offset = 3400`
                // on X (90°/270° turns) so `placed_line_from_child`, `placed_line_expr`,
                // and `measure_placed_line` agree identically without double-counting!
                let (parent_axis, row_only) = placed_line_from_child(
                    &transform,
                    LineAxis::Y,
                    125 * 4,
                    "right_mid",
                    "",
                    rows_ref,
                )
                .expect("row-only placed line");
                assert!(row_only.frame.is_empty());

                let initial_nm = match parent_axis {
                    LineAxis::Y => (row_only.local_quarter_nm / 4) + 1600,
                    LineAxis::X => (row_only.local_quarter_nm / 4) + 3400,
                };

                // (a) Before frame/row movement: binding to exact `initial_nm` draws without
                //     moving frame `right` or double-counting its 3400 nm offset!
                let mut at_initial = base.clone();
                at_initial.placed.get_or_insert_default().bound_lines = vec![bound_single(
                    "row_only_initial",
                    parent_axis,
                    initial_nm,
                    term_placed(&row_only.row, &row_only.frame, row_only.local_quarter_nm),
                )];
                let res0 = lower_and_verify(&at_initial).unwrap_or_else(|e| {
                    panic!("{pdk} rot={rotation} mirror={mirror} initial={initial_nm}: {e:?}")
                });
                assert!(
                    res0.decision.is_none(),
                    "{pdk} rot={rotation} mirror={mirror}: initial row-only line needs no movement"
                );
                assert_eq!(
                    res0.verified[0].measured_quarter_nm,
                    i128::from(initial_nm) * 4
                );

                // (b) After movement (+400 nm): on 90°/270° turns (`LineAxis::X`), frame `right`
                //     moves horizontally from 3400 to 3800 nm; on 0°/180° (`LineAxis::Y`),
                //     `right_mid` moves vertically from 1600 to 2000 nm!
                let moved_nm = initial_nm + 400;
                let mut shifted = base;
                shifted.placed.get_or_insert_default().bound_lines = vec![bound_single(
                    "row_only_shifted",
                    parent_axis,
                    moved_nm,
                    term_placed(&row_only.row, &row_only.frame, row_only.local_quarter_nm),
                )];
                let res1 = lower_and_verify(&shifted).unwrap_or_else(|e| {
                    panic!("{pdk} rot={rotation} mirror={mirror} shifted={moved_nm}: {e:?}")
                });
                let dec = res1
                    .decision
                    .as_ref()
                    .expect("shifted row-only placed line moves frame/row");
                match parent_axis {
                    LineAxis::X => {
                        assert_eq!(
                            dec.frame_offsets.get("right").copied(),
                            Some(3800),
                            "{pdk} rot={rotation} mirror={mirror}: later frame right shifts 3400 -> 3800"
                        );
                    }
                    LineAxis::Y => {
                        assert_eq!(
                            dec.row_offsets.get("right_mid").copied(),
                            Some(2000),
                            "{pdk} rot={rotation} mirror={mirror}: right_mid shifts 1600 -> 2000"
                        );
                    }
                }
                assert_eq!(
                    res1.verified[0].measured_quarter_nm,
                    i128::from(moved_nm) * 4
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 9. Construction-site-only mirror correspondences (site-supplied `about` pairs
//    and site-supplied free centres across `sites_first`, `drawing`,
//    `site_room_of`, and `needed_room`) on both PDKs
// ---------------------------------------------------------------------------

fn build_site_only_mirror_request(
    pdk: &str,
    free_gap: bool,
    free_centre: bool,
    cross_orbit: bool,
    transform: CorrTransform,
) -> lowering::Request {
    let mut m = empty_request(pdk);
    add_net(&mut m, "su");
    add_net(&mut m, "sl");

    // Two-row stack: `row_l` fixed at offset 0 (pins `pl`/`ql` y = 200..600, centre 400),
    // `row_u` at offset 1600 (gap = 800, pins `pu`/`qu` y = 1800..2200, centre 2000).
    let pu_shape = proto_shape("m1", "su", (200, 1800, 700, 2200));
    let qu_shape = proto_shape("m2", "su", (1800, 1800, 2300, 2200));
    let pl_shape = proto_shape("m1", "sl", (200, 200, 700, 600));
    let ql_shape = proto_shape("m2", "sl", (1800, 200, 2300, 600));
    let row_shapes = vec![
        pu_shape.clone(),
        qu_shape.clone(),
        pl_shape.clone(),
        ql_shape.clone(),
    ];
    let rows = placed::Rows {
        rows: vec![
            placed::Row {
                name: "row_u".into(),
                offset: 1600,
                envelope: MessageField::some(proto_rect(0, 1600, 2500, 2400)),
                ..Default::default()
            },
            placed::Row {
                name: "row_l".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(0, 0, 2500, 800)),
                ..Default::default()
            },
        ],
        pins: vec![
            placed::Pin {
                name: "pu".into(),
                shape: MessageField::some(pu_shape),
                ..Default::default()
            },
            placed::Pin {
                name: "qu".into(),
                shape: MessageField::some(qu_shape),
                ..Default::default()
            },
            placed::Pin {
                name: "pl".into(),
                shape: MessageField::some(pl_shape),
                ..Default::default()
            },
            placed::Pin {
                name: "ql".into(),
                shape: MessageField::some(ql_shape),
                ..Default::default()
            },
        ],
        anchors: vec![
            placed::Anchor {
                name: "pu".into(),
                row: "row_u".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "qu".into(),
                row: "row_u".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "pl".into(),
                row: "row_l".into(),
                ..Default::default()
            },
            placed::Anchor {
                name: "ql".into(),
                row: "row_l".into(),
                ..Default::default()
            },
        ],
        owners: vec![
            placed::Owner {
                shape: 0,
                row: "row_u".into(),
                ..Default::default()
            },
            placed::Owner {
                shape: 1,
                row: "row_u".into(),
                ..Default::default()
            },
            placed::Owner {
                shape: 2,
                row: "row_l".into(),
                ..Default::default()
            },
            placed::Owner {
                shape: 3,
                row: "row_l".into(),
                ..Default::default()
            },
        ],
        shapes: row_shapes.clone(),
        least: vec![800],
        stated: vec![proto_gap(800, free_gap)],
        ..Default::default()
    };
    let p = m.placed.get_or_insert_default();
    p.native_rows = MessageField::some(rows);
    p.shapes = row_shapes;
    p.extent = MessageField::some(proto_rect(0, 0, 2500, 2400));

    add_pin_with_source(&mut m, "pu", "pu", "su", "m1", (200, 1800, 700, 2200));
    add_pin_with_source(&mut m, "qu", "qu", "su", "m2", (1800, 1800, 2300, 2200));
    add_pin_with_source(&mut m, "pl", "pl", "sl", "m1", (200, 200, 700, 600));
    add_pin_with_source(&mut m, "ql", "ql", "sl", "m2", (1800, 200, 2300, 600));
    for net in ["su", "sl"] {
        m.stated.push(statements_rust_proto::ledare::Statement {
            kind: Some(
                statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(
                    Box::new(parameters_rust_proto::ledare::SingleCuts {
                        nets: vec![net.into()],
                        why: Some("hold site vias at one cut for room parity".into()),
                        ..Default::default()
                    }),
                ),
            ),
            ..Default::default()
        });
    }

    let make_site = |site_name: &str, pin: &str, dst_pin: &str, slot: Option<&str>| {
        let v1 = format!("{site_name}.direct.v");
        let w1 = format!("{site_name}.direct.w");
        let v2 = format!("{site_name}.staged.v");
        let j2 = format!("{site_name}.staged.j");
        let w2a = format!("{site_name}.staged.wa");
        let w2b = format!("{site_name}.staged.wb");
        let mk_bindings = |v: &str| {
            slot.map(|s| {
                vec![graph::SlotBinding {
                    slot: s.into(),
                    node: v.into(),
                    ..Default::default()
                }]
            })
            .unwrap_or_default()
        };
        graph::Site {
            name: site_name.into(),
            slots: slot.into_iter().map(String::from).collect(),
            alternatives: vec![
                graph::Alternative {
                    name: "direct".into(),
                    nodes: vec![request_testing::via(&v1, "m1", "m2", Some(pin), None)],
                    segments: vec![graph::Segment {
                        name: w1,
                        layer: "m2".into(),
                        start: v1.clone(),
                        end: dst_pin.into(),
                        direction: EnumValue::from(Direction::RIGHT),
                        width: 0,
                        ..Default::default()
                    }],
                    bindings: mk_bindings(&v1),
                    preference_tier: 0,
                    ..Default::default()
                },
                graph::Alternative {
                    name: "staged".into(),
                    nodes: vec![
                        request_testing::via(&v2, "m1", "m2", Some(pin), None),
                        request_testing::junction(&j2, "m2", false),
                    ],
                    segments: vec![
                        graph::Segment {
                            name: w2a,
                            layer: "m2".into(),
                            start: v2.clone(),
                            end: j2.clone(),
                            direction: EnumValue::from(Direction::RIGHT),
                            width: 0,
                            ..Default::default()
                        },
                        graph::Segment {
                            name: w2b,
                            layer: "m2".into(),
                            start: j2,
                            end: dst_pin.into(),
                            direction: EnumValue::from(Direction::RIGHT),
                            width: 0,
                            ..Default::default()
                        },
                    ],
                    bindings: mk_bindings(&v2),
                    preference_tier: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    };

    let mut site_u = make_site("site_u", "pu", "qu", cross_orbit.then_some("slot_u"));
    let mut site_l = make_site("site_l", "pl", "ql", cross_orbit.then_some("slot_l"));

    let mut pairs = Vec::new();
    if cross_orbit {
        // Cross-orbit slot pair: `site_u` and `site_l` are in distinct orbits, and `site_sym`
        // has ZERO base pairs!
        pairs.push(graph::Pair {
            first: "slot_u".into(),
            second: "slot_l".into(),
            ..Default::default()
        });
    } else {
        // Intra-orbit `site.images` pairs: `site_sym.pairs` is completely EMPTY in base!
        let make_image = |from: &str, onto: &str| graph::SiteImage {
            correspondence: "site_sym".into(),
            site: onto.into(),
            alternatives: vec![
                graph::AlternativeImage {
                    alternative: "direct".into(),
                    image: "direct".into(),
                    nodes: vec![graph::Pair {
                        first: format!("{from}.direct.v"),
                        second: format!("{onto}.direct.v"),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                graph::AlternativeImage {
                    alternative: "staged".into(),
                    image: "staged".into(),
                    nodes: vec![
                        graph::Pair {
                            first: format!("{from}.staged.v"),
                            second: format!("{onto}.staged.v"),
                            ..Default::default()
                        },
                        graph::Pair {
                            first: format!("{from}.staged.j"),
                            second: format!("{onto}.staged.j"),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        site_u.images.push(make_image("site_u", "site_l"));
        site_l.images.push(make_image("site_l", "site_u"));
    }

    let g = m.graph.get_or_insert_default();
    g.sites.push(site_u);
    g.sites.push(site_l);
    g.correspondences.push(graph::Correspondence {
        name: "site_sym".into(),
        transform: EnumValue::from(transform),
        about: MessageField::some(graph::Pair {
            first: "pu".into(),
            second: "pl".into(),
            ..Default::default()
        }),
        pairs,
        free: if free_centre {
            vec![EnumValue::from(CorrAxis::Y)]
        } else {
            Vec::new()
        },
        ..Default::default()
    });
    m
}

#[test]
fn site_only_mirror_correspondences_pairs_and_free_centres_both_pdks() {
    for pdk in PDKS {
        let site_mirror = |at_nm: i64| {
            bound_mirror(
                "site_mirror_y",
                LineAxis::Y,
                at_nm,
                "site_my",
                vec![lowering::MirrorSource {
                    kind: Some(MirrorKind::Correspondence("site_sym".into())),
                    ..Default::default()
                }],
            )
        };

        // Exercise all four (centre kind, orbit layout) combinations:
        //   (a) intra-orbit fixed `about`,
        //   (b) intra-orbit free centre,
        //   (c) cross-orbit fixed `about`,
        //   (d) cross-orbit free centre.
        for (tag, free_centre, cross_orbit) in [
            ("intra_about", false, false),
            ("intra_free", true, false),
            ("cross_orbit_about", false, true),
            ("cross_orbit_free", true, true),
        ] {
            // 1. Direct draw via `sites_first` (no row movement needed at y = 1200 nm).
            let mut direct = build_site_only_mirror_request(
                pdk,
                true,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            direct.placed.get_or_insert_default().bound_lines = vec![site_mirror(1200)];
            let res0 = lower_and_verify(&direct)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} direct draw: {e:?}"));
            assert!(
                res0.decision.is_none(),
                "{pdk}/{tag}: y = 1200 draws directly via sites_first"
            );
            assert_eq!(res0.verified[0].measured_quarter_nm, 1200 * 4);

            // 2. Row-moving draw (`sites_first` -> `Decision` -> `drawing`) at y = 1600 nm!
            //    For `about`, pu centre moves 2000 -> 2800 (+800 nm -> gap 800 -> 1600).
            //    For `free`, v_u.y + v_l.y = 3200 exceeds initial pin top sum 2200 + 600 = 2800,
            //    so `row_u` MUST widen above 800!
            let mut moving = build_site_only_mirror_request(
                pdk,
                true,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            moving.placed.get_or_insert_default().bound_lines = vec![site_mirror(1600)];
            let res1 = lower_and_verify(&moving)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} moving draw: {e:?}"));
            let dec = res1
                .decision
                .as_ref()
                .expect("y = 1600 requires widening row_u gap");
            assert_eq!(res1.verified[0].measured_quarter_nm, 1600 * 4);
            assert!(
                dec.gaps[0] > 800,
                "{pdk}/{tag}: gap must widen past 800, got {:?}",
                dec.gaps
            );
            if !free_centre {
                assert_eq!(dec.gaps, vec![1600], "{pdk}/{tag}: exact about gap 1600");
            }

            // 3. `needed_room` on the free-gap request agrees with `sites_first` decision!
            let needed = needed_room_for(&moving)
                .unwrap_or_else(|| panic!("{pdk}/{tag}: needed_room returned None"));
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed_room gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                needed_gaps, dec.gaps,
                "{pdk}/{tag}: needed_room must match sites_first decision gaps"
            );

            // 4. Pinned-gap conflict -> `site_room_of` recommends the exact same gap widening!
            let mut pinned = build_site_only_mirror_request(
                pdk,
                false,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            pinned.placed.get_or_insert_default().bound_lines = vec![site_mirror(1600)];
            let (_stopped, site_room) = room_for_failed(&pinned);
            let site_room =
                site_room.unwrap_or_else(|| panic!("{pdk}/{tag}: site_room_of returned None"));
            let site_gaps: Vec<i64> = site_room
                .gaps
                .as_ref()
                .expect("site_room_of gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                site_gaps, dec.gaps,
                "{pdk}/{tag}: site_room_of must match sites_first decision gaps"
            );
        }

        // (d) Negative checks on site-only correspondences:
        //     - HALF_TURN site-only correspondence -> Refused(Request)
        let mut ht_site =
            build_site_only_mirror_request(pdk, true, false, false, CorrTransform::HALF_TURN);
        ht_site.placed.get_or_insert_default().bound_lines = vec![site_mirror(1200)];
        let err = lower_and_verify(&ht_site).expect_err("site-only HALF_TURN rejected");
        assert!(
            matches!(
                failure_of(&err),
                Failure::Refused {
                    kind: RefusedKind::Request,
                    ..
                }
            ),
            "{pdk}: expected Refused(Request) for site-only HALF_TURN, got {:?}",
            failure_of(&err)
        );

        //     - Off-grid target on site-only correspondence -> Held::OffGrid
        let mut off_site =
            build_site_only_mirror_request(pdk, true, true, false, CorrTransform::MIRROR_Y);
        off_site.placed.get_or_insert_default().bound_lines = vec![site_mirror(1203)];
        let err = lower_and_verify(&off_site).expect_err("site-only off-grid target rejected");
        assert!(
            matches!(
                failure_of(&err),
                Failure::Constraint(cf) if cf.held == Some(Held::OffGrid)
            ),
            "{pdk}: expected Held::OffGrid for site-only 1203 nm, got {:?}",
            failure_of(&err)
        );
    }
}

/// Materialize `proto_req`'s `site_u` and `site_l` directly to their `"direct"`
/// alternatives so site-based solves can be compared directly against plain
/// materialized lowering at large bound-line displacements.
fn materialize_direct_site_mirror_request(proto_req: &lowering::Request) -> lowering::Request {
    let req = messages::request_of_message(proto_req).expect("valid site request");
    let plain_graph = materialized_graph_for_verify(
        &req,
        &[
            ("site_u".into(), "direct".into()),
            ("site_l".into(), "direct".into()),
        ],
    );
    let mut out = proto_req.clone();
    out.graph = MessageField::some(plain_graph);
    out
}

#[test]
fn site_only_mirror_large_target_matches_materialized_and_enforced_zero_fallback_both_pdks() {
    for pdk in PDKS {
        let site_mirror = |at_nm: i64| {
            bound_mirror(
                "site_mirror_y",
                LineAxis::Y,
                at_nm,
                "site_my",
                vec![lowering::MirrorSource {
                    kind: Some(MirrorKind::Correspondence("site_sym".into())),
                    ..Default::default()
                }],
            )
        };
        let target_nm = 60_000_i64;

        // 1. Conservative finite `reach_of` handles large bound-line displacements
        //    (y = 60,000 nm -> ~118,400 nm gap) identically to materialized solves
        //    across all four (centre kind, orbit layout) variants on both PDKs.
        for (tag, free_centre, cross_orbit) in [
            ("intra_about", false, false),
            ("intra_free", true, false),
            ("cross_orbit_about", false, true),
            ("cross_orbit_free", true, true),
        ] {
            let mut site_req = build_site_only_mirror_request(
                pdk,
                true,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            site_req.placed.get_or_insert_default().bound_lines = vec![site_mirror(target_nm)];
            let mat_req = materialize_direct_site_mirror_request(&site_req);

            let mat_res = lower_and_verify(&mat_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} materialized 60000 nm: {e:?}"));
            let mat_dec = mat_res
                .decision
                .as_ref()
                .expect("materialized 60000 nm widens gap");
            assert_eq!(
                mat_res.verified[0].measured_quarter_nm,
                i128::from(target_nm) * 4
            );

            let site_res = lower_and_verify(&site_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} site 60000 nm: {e:?}"));
            let site_dec = site_res
                .decision
                .as_ref()
                .expect("site 60000 nm widens gap");
            assert_eq!(
                site_res.verified[0].measured_quarter_nm,
                i128::from(target_nm) * 4
            );
            assert_eq!(
                site_dec.gaps, mat_dec.gaps,
                "{pdk}/{tag}: site decision gap must match materialized gap at 60000 nm"
            );
            if !free_centre {
                assert_eq!(site_dec.gaps, vec![118_400], "{pdk}/{tag}: exact about gap");
            }

            let needed = needed_room_for(&site_req)
                .unwrap_or_else(|| panic!("{pdk}/{tag}: needed_room returned None at 60000 nm"));
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed_room gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                needed_gaps, mat_dec.gaps,
                "{pdk}/{tag}: needed_room must match materialized gap at 60000 nm"
            );

            // Pinned gap -> `site_room_of` recommends the exact same widening.
            let mut pinned = build_site_only_mirror_request(
                pdk,
                false,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            pinned.placed.get_or_insert_default().bound_lines = vec![site_mirror(target_nm)];
            let (_stopped, site_room) = room_for_failed(&pinned);
            let site_room = site_room
                .unwrap_or_else(|| panic!("{pdk}/{tag}: site_room_of returned None at 60000 nm"));
            let site_gaps: Vec<i64> = site_room
                .gaps
                .as_ref()
                .expect("site_room_of gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                site_gaps, mat_dec.gaps,
                "{pdk}/{tag}: site_room_of must match materialized gap at 60000 nm"
            );
        }

        // 2. Enforced-zero fallback when `reach_of` cannot establish a bound within
        //    `MAX_SAFE_REACH` (15 distinct fixed midpoint lines push `3^17` past
        //    `2^30` grid steps, returning `None` from `reach_of`): site lowering,
        //    `needed_room`, and `site_room_of` still find the exact feasible solution.
        for (tag, free_centre, cross_orbit) in [
            ("fallback_intra_about", false, false),
            ("fallback_cross_free", true, true),
        ] {
            let mut bound_lines = vec![site_mirror(target_nm)];
            for k in 1_i64..=15 {
                bound_lines.push(bound_midpoint(
                    &format!("fixed_mid_{k}"),
                    LineAxis::Y,
                    100,
                    term_placed("", "", 400 + 20 * k),
                    term_placed("", "", 400 - 20 * k),
                ));
            }
            let mut fallback_req = build_site_only_mirror_request(
                pdk,
                true,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            fallback_req.placed.get_or_insert_default().bound_lines = bound_lines.clone();
            let mat_req = materialize_direct_site_mirror_request(&fallback_req);
            let mat_dec = lower_and_verify(&mat_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} materialized fallback: {e:?}"))
                .decision
                .expect("materialized fallback widens gap");

            let site_res = lower_and_verify(&fallback_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} site fallback: {e:?}"));
            let site_dec = site_res
                .decision
                .as_ref()
                .expect("site fallback widens gap");
            assert_eq!(
                site_res.verified[0].measured_quarter_nm,
                i128::from(target_nm) * 4
            );
            assert_eq!(
                site_dec.gaps, mat_dec.gaps,
                "{pdk}/{tag}: enforced-zero fallback gap must match materialized"
            );

            let needed = needed_room_for(&fallback_req)
                .unwrap_or_else(|| panic!("{pdk}/{tag}: needed_room None on fallback"));
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed_room gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                needed_gaps, mat_dec.gaps,
                "{pdk}/{tag}: needed_room must match materialized on fallback"
            );

            let mut pinned = build_site_only_mirror_request(
                pdk,
                false,
                free_centre,
                cross_orbit,
                CorrTransform::MIRROR_Y,
            );
            pinned.placed.get_or_insert_default().bound_lines = bound_lines;
            let (_stopped, site_room) = room_for_failed(&pinned);
            let site_gaps: Vec<i64> = site_room
                .unwrap_or_else(|| panic!("{pdk}/{tag}: site_room_of None on fallback"))
                .gaps
                .as_ref()
                .expect("site_room_of gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                site_gaps, mat_dec.gaps,
                "{pdk}/{tag}: site_room_of must match materialized on fallback"
            );
        }
    }
}

#[test]
fn unframed_stack_with_common_row_frame_label_resolves_row_only_x_as_fixed_both_pdks() {
    for pdk in PDKS {
        // Per `placed.proto:194`, an unframed stack (`Rows.frames` empty) may carry
        // a common nonempty `row.frame` label such as `"implicit-frame"`.
        let mut m = empty_request(pdk);
        add_net(&mut m, "sig");
        let pin_u = proto_shape("m1", "sig", (400, 1800, 1000, 2200));
        let pin_l = proto_shape("m1", "sig", (400, 200, 1000, 600));
        let row_shapes = vec![pin_u.clone(), pin_l.clone()];
        let rows = placed::Rows {
            rows: vec![
                placed::Row {
                    name: "row_u".into(),
                    frame: "implicit-frame".into(),
                    offset: 1600,
                    envelope: MessageField::some(proto_rect(0, 1600, 1400, 2400)),
                    ..Default::default()
                },
                placed::Row {
                    name: "row_l".into(),
                    frame: "implicit-frame".into(),
                    offset: 0,
                    envelope: MessageField::some(proto_rect(0, 0, 1400, 800)),
                    ..Default::default()
                },
            ],
            // Deliberately empty: unframed stack with common row.frame label.
            frames: Vec::new(),
            pins: vec![
                placed::Pin {
                    name: "pu".into(),
                    shape: MessageField::some(pin_u.clone()),
                    ..Default::default()
                },
                placed::Pin {
                    name: "pl".into(),
                    shape: MessageField::some(pin_l.clone()),
                    ..Default::default()
                },
            ],
            anchors: vec![
                placed::Anchor {
                    name: "pu".into(),
                    row: "row_u".into(),
                    ..Default::default()
                },
                placed::Anchor {
                    name: "pl".into(),
                    row: "row_l".into(),
                    ..Default::default()
                },
            ],
            owners: vec![
                placed::Owner {
                    shape: 0,
                    row: "row_u".into(),
                    ..Default::default()
                },
                placed::Owner {
                    shape: 1,
                    row: "row_l".into(),
                    ..Default::default()
                },
            ],
            shapes: row_shapes.clone(),
            least: vec![800],
            stated: vec![proto_gap(800, true)],
            ..Default::default()
        };
        let p = m.placed.get_or_insert_default();
        p.native_rows = MessageField::some(rows);
        p.shapes = row_shapes;
        p.extent = MessageField::some(proto_rect(0, 0, 1400, 2400));
        add_pin_with_source(&mut m, "pu", "pu", "sig", "m1", (400, 1800, 1000, 2200));
        add_pin_with_source(&mut m, "pl", "pl", "sig", "m1", (400, 200, 1000, 600));
        add_segment(&mut m, "trunk", "m1", "pl", "pu", Direction::UP, 0);

        // Bind a row-only X `PlacedLine` (must resolve as fixed, NOT lookup frame
        // `"implicit-frame"`) together with a row-moving Y `PlacedLine` so redraw runs.
        m.placed.get_or_insert_default().bound_lines = vec![
            bound_single(
                "unframed_row_only_x",
                LineAxis::X,
                1000,
                term_placed("row_u", "", 1000 * 4),
            ),
            bound_single(
                "unframed_row_y_move",
                LineAxis::Y,
                2500,
                term_placed("row_u", "", 400 * 4),
            ),
        ];

        let res = lower_and_verify(&m)
            .unwrap_or_else(|e| panic!("{pdk}: unframed stack row-only X failed: {e:?}"));
        let dec = res
            .decision
            .as_ref()
            .expect("Y bound line widens gap on unframed stack");
        assert_eq!(dec.gaps, vec![1300], "{pdk}: row_u shifts 1600 -> 2100");
        assert_eq!(res.verified[0].measured_quarter_nm, 1000 * 4);
        assert_eq!(res.verified[1].measured_quarter_nm, 2500 * 4);

        // Distinct coincident row-anchored vertical landmarks on two different
        // rows (`row_u` and `row_l`) at x = 1000 nm MUST both be accepted and
        // lower cleanly on an unframed stack (and likewise with distinct
        // `source_id` on the same row), while repeating the same row-anchored
        // line twice (or repeating the same `source_id`) MUST be rejected!
        let mut two_rows_x = m.clone();
        two_rows_x.placed.get_or_insert_default().bound_lines = vec![
            bound_single(
                "row_u_x",
                LineAxis::X,
                1000,
                term_placed("row_u", "", 1000 * 4),
            ),
            bound_single(
                "row_l_x",
                LineAxis::X,
                1000,
                term_placed("row_l", "", 1000 * 4),
            ),
            bound_single(
                "same_row_child_a",
                LineAxis::X,
                1000,
                lowering::LineTerm {
                    kind: Some(TermKind::Placed(Box::new(lowering::PlacedLine {
                        row: "row_u".into(),
                        frame: String::new(),
                        local_quarter_nm: 1000 * 4,
                        source_id: "X1.clk".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ),
            bound_single(
                "same_row_child_b",
                LineAxis::X,
                1000,
                lowering::LineTerm {
                    kind: Some(TermKind::Placed(Box::new(lowering::PlacedLine {
                        row: "row_u".into(),
                        frame: String::new(),
                        local_quarter_nm: 1000 * 4,
                        source_id: "X2.clk".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ),
        ];
        let two_res = lower_and_verify(&two_rows_x).unwrap_or_else(|e| {
            panic!("{pdk}: distinct coincident row-anchored X landmarks failed: {e:?}")
        });
        assert_eq!(two_res.verified.len(), 4);
        for v in &two_res.verified {
            assert_eq!(v.measured_quarter_nm, 1000 * 4);
        }

        // Repeating the same anonymous row-anchored X line is rejected.
        let mut dup_x = m.clone();
        dup_x.placed.get_or_insert_default().bound_lines = vec![
            bound_single("x1", LineAxis::X, 1000, term_placed("row_u", "", 4000)),
            bound_single("x2", LineAxis::X, 1000, term_placed("row_u", "", 4000)),
        ];
        let dup_err = messages::request_of_message(&dup_x)
            .expect_err("identical row-only X lines on unframed stack are duplicates");
        assert!(
            dup_err.contains("duplicate"),
            "{pdk}: unexpected duplicate diagnostic: {dup_err}"
        );

        // On a framed stack, two different rows in the SAME frame carrying
        // separate vertical landmarks at x = 1000 nm also lower cleanly, while
        // repeating the same row with and without its explicit frame is rejected.
        let mut framed_distinct = build_two_frame_middle_rail(pdk, "links", true, false);
        framed_distinct.placed.get_or_insert_default().bound_lines = vec![
            bound_single(
                "left_mid_x",
                LineAxis::X,
                1000,
                term_placed("left_mid", "", 1000 * 4),
            ),
            bound_single(
                "left_bot_x",
                LineAxis::X,
                1000,
                term_placed("left_bot", "", 1000 * 4),
            ),
        ];
        let framed_res = lower_and_verify(&framed_distinct).unwrap_or_else(|e| {
            panic!("{pdk}: distinct rows in same frame at same X failed: {e:?}")
        });
        assert_eq!(framed_res.verified[0].measured_quarter_nm, 1000 * 4);
        assert_eq!(framed_res.verified[1].measured_quarter_nm, 1000 * 4);

        let mut framed_dup = build_two_frame_middle_rail(pdk, "links", true, false);
        framed_dup.placed.get_or_insert_default().bound_lines = vec![
            bound_single(
                "left_mid_implicit",
                LineAxis::X,
                1000,
                term_placed("left_mid", "", 1000 * 4),
            ),
            bound_single(
                "left_mid_explicit",
                LineAxis::X,
                1000,
                term_placed("left_mid", "left", 1000 * 4),
            ),
        ];
        let framed_dup_err = messages::request_of_message(&framed_dup)
            .expect_err("same row with implicit vs explicit frame must be rejected as duplicate");
        assert!(
            framed_dup_err.contains("duplicate"),
            "{pdk}: unexpected framed duplicate diagnostic: {framed_dup_err}"
        );
    }
}

#[test]
fn large_midpoint_target_order_discovery_both_pdks() {
    // Regression: two horizontal M2 tracks ending at the right boundary where
    // `wa` rises freely from a lower pin through a vertical trunk while `wb`
    // starts at a pin spanning y = 1500..2300 nm. Binding `midpoint(wa, wb)`
    // alone to 60,000 nm places `wa` near 118,000 nm (distance > geometry-only
    // `placing::big`); order discovery's inactive `wa below wb` row must NOT
    // artificially clip `wa - wb` and cause false infeasibility.
    for pdk in PDKS {
        let build_case = |extra_fixed_midpoints: usize| -> lowering::Request {
            let mut m = empty_request(pdk);
            add_net(&mut m, "net_a");
            add_net(&mut m, "net_b");
            add_pin(&mut m, "pa", "net_a", "m2", (200, 200, 700, 600));
            add_pin(&mut m, "pb", "net_b", "m2", (1200, 1500, 1700, 2300));
            m.placed.get_or_insert_default().extent =
                MessageField::some(proto_rect(0, 0, 3000, 2600));
            add_junction(&mut m, "ja", "m2");
            add_boundary(&mut m, "ba", BoundarySide::RIGHT, "m2");
            add_boundary(&mut m, "bb", BoundarySide::RIGHT, "m2");
            add_segment(&mut m, "trunk_a", "m2", "pa", "ja", Direction::UP, 0);
            add_segment(&mut m, "wa", "m2", "ja", "ba", Direction::RIGHT, 0);
            add_segment(&mut m, "wb", "m2", "pb", "bb", Direction::RIGHT, 0);

            let mut bound_lines = vec![bound_midpoint(
                "tracks_mid_60um",
                LineAxis::Y,
                60_000,
                term_segment("wa"),
                term_segment("wb"),
            )];
            for k in 1..=extra_fixed_midpoints {
                let k = i64::try_from(k).expect("k");
                bound_lines.push(bound_midpoint(
                    &format!("fixed_mid_{k}"),
                    LineAxis::Y,
                    100,
                    term_placed("", "", 400 + 20 * k),
                    term_placed("", "", 400 - 20 * k),
                ));
            }
            m.placed.get_or_insert_default().bound_lines = bound_lines;
            m
        };

        // 1. Plain finite `bound_lines_big_nm` (no extra reflection chain).
        let req = build_case(0);
        let res = lower_and_verify(&req)
            .unwrap_or_else(|e| panic!("{pdk}: 60,000 nm midpoint with open orders failed: {e:?}"));
        assert_eq!(res.verified[0].measured_quarter_nm, 60_000 * 4);
        let wa_q = measure_term(
            LineAxis::Y,
            &LineTerm::Segment("wa".into()),
            req.graph.as_option().expect("graph"),
            &res.drawn,
            None,
        )
        .expect("measure wa");
        let wb_q = measure_term(
            LineAxis::Y,
            &LineTerm::Segment("wb".into()),
            req.graph.as_option().expect("graph"),
            &res.drawn,
            None,
        )
        .expect("measure wb");
        assert_eq!(wa_q + wb_q, 2 * 60_000 * 4, "{pdk}: exact midpoint");
        assert!(
            (1500 * 4..=2300 * 4).contains(&wb_q),
            "{pdk}: wb={wb_q} within pin y=[1500, 2300]"
        );
        assert!(
            wa_q >= 117_000 * 4,
            "{pdk}: wa={wa_q} reaches ~118,000 nm past geometry-only big-M"
        );

        // 2. Deep reflection chain hitting the `3 * kBox` big-M cap still
        //    lowers and verifies identically without CP-SAT activity overflow.
        let capped_req = build_case(15);
        let capped_res = lower_and_verify(&capped_req)
            .unwrap_or_else(|e| panic!("{pdk}: 60,000 nm midpoint at big-M cap failed: {e:?}"));
        assert_eq!(capped_res.verified[0].measured_quarter_nm, 60_000 * 4);
    }
}

#[test]
fn deferred_site_mirror_large_target_with_open_orders_both_pdks() {
    // Regression: when a deferred site-only mirror is the SOLE entry in
    // `Placed.bound_lines`, `site_base` filters it out of `base.placed.bound_lines`
    // while `site_decide` emits it later. Big-M for `open_orders`, `keep_off`,
    // `via_rows`, and `row_places` MUST read the original unfiltered
    // `given.request.placed.bound_lines` so two horizontal M1 tracks (`wa` on
    // movable `pu` vs `wb` on fixed `pb`) at a 60,000 nm mirror target do not
    // trigger false infeasibility on the inactive `wa below wb` conditional order.
    for pdk in PDKS {
        let target_nm = 60_000_i64;
        let site_mirror = bound_mirror(
            "site_mirror_y",
            LineAxis::Y,
            target_nm,
            "site_my",
            vec![lowering::MirrorSource {
                kind: Some(MirrorKind::Correspondence("site_sym".into())),
                ..Default::default()
            }],
        );
        for (tag, free_centre, cross_orbit) in [
            ("intra_about", false, false),
            ("intra_free", true, false),
            ("cross_orbit_about", false, true),
            ("cross_orbit_free", true, true),
        ] {
            let build_req = |free_gap: bool| -> lowering::Request {
                let mut m = build_site_only_mirror_request(
                    pdk,
                    free_gap,
                    free_centre,
                    cross_orbit,
                    CorrTransform::MIRROR_Y,
                );
                add_net(&mut m, "sb");
                // Add an independent unanchored M1 pin `pb` spanning y = 3000..3800
                // and two horizontal M1 tracks ending at right boundaries (`wa` from
                // movable `pu`, `wb` from fixed `pb`) creating an open Y order pair.
                add_pin(&mut m, "pb", "sb", "m1", (1200, 3000, 1700, 3800));
                add_boundary(&mut m, "ba", BoundarySide::RIGHT, "m1");
                add_boundary(&mut m, "bb", BoundarySide::RIGHT, "m1");
                add_segment(&mut m, "wa", "m1", "pu", "ba", Direction::RIGHT, 0);
                add_segment(&mut m, "wb", "m1", "pb", "bb", Direction::RIGHT, 0);
                let p = m.placed.get_or_insert_default();
                p.extent = MessageField::some(proto_rect(0, 0, 2500, 4000));
                // Deferred site-only mirror is the SOLE bound line.
                p.bound_lines = vec![site_mirror.clone()];
                m
            };

            let site_req = build_req(true);
            let mat_req = materialize_direct_site_mirror_request(&site_req);
            let mat_res = lower_and_verify(&mat_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} materialized open-order 60um: {e:?}"));
            let mat_dec = mat_res
                .decision
                .as_ref()
                .expect("materialized open-order 60um widens gap");

            let site_res = lower_and_verify(&site_req)
                .unwrap_or_else(|e| panic!("{pdk}/{tag} site open-order 60um: {e:?}"));
            let site_dec = site_res
                .decision
                .as_ref()
                .expect("site open-order 60um widens gap");
            assert_eq!(
                site_res.verified[0].measured_quarter_nm,
                i128::from(target_nm) * 4
            );
            assert_eq!(
                site_dec.gaps, mat_dec.gaps,
                "{pdk}/{tag}: site decision gap must match materialized gap"
            );
            if !free_centre {
                assert_eq!(site_dec.gaps, vec![118_400], "{pdk}/{tag}: exact about gap");
            }

            let needed = needed_room_for(&site_req).unwrap_or_else(|| {
                panic!("{pdk}/{tag}: needed_room returned None on deferred site mirror")
            });
            let needed_gaps: Vec<i64> = needed
                .gaps
                .as_ref()
                .expect("needed_room gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                needed_gaps, mat_dec.gaps,
                "{pdk}/{tag}: needed_room must match materialized gap"
            );

            let pinned = build_req(false);
            let (_stopped, site_room) = room_for_failed(&pinned);
            let site_gaps: Vec<i64> = site_room
                .unwrap_or_else(|| {
                    panic!("{pdk}/{tag}: site_room_of returned None on deferred site mirror")
                })
                .gaps
                .as_ref()
                .expect("site_room_of gaps")
                .iter()
                .map(|g| g.least)
                .collect();
            assert_eq!(
                site_gaps, mat_dec.gaps,
                "{pdk}/{tag}: site_room_of must match materialized gap"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 10. A subcell's own axis on the grid (`Placed.grid_axis`), of a graph with
//     and without construction sites, on both PDKs
// ---------------------------------------------------------------------------

/// The axis midway between the two rows, once for each of `twice_nm`.
fn grid_axis(twice_nm: &[i64]) -> lowering::GridAxis {
    lowering::GridAxis {
        name: "site_sym".into(),
        midway: (twice_nm.iter())
            .map(|&twice_nm| lowering::RowsMidway {
                upper: "row_u".into(),
                lower: "row_l".into(),
                twice_nm,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The gap between the two rows of `m` once lowered, with what stands their
/// axis on the grid, `twice_nm` of `GridAxis`, or with nothing.
fn gap_with_grid_axis(m: &lowering::Request, twice_nm: Option<i64>) -> i64 {
    let mut m = m.clone();
    m.placed.get_or_insert_default().grid_axis = twice_nm
        .map_or_else(MessageField::none, |twice_nm| {
            MessageField::some(grid_axis(&[twice_nm]))
        });
    let rows = lower_and_verify(&m)
        .unwrap_or_else(|e| panic!("{twice_nm:?}: {e:?}"))
        .final_rows
        .expect("rows");
    let [upper, lower] = &rows.rows[..] else {
        panic!("two rows, not {}", rows.rows.len());
    };
    upper.envelope.y0 - lower.envelope.y1
}

/// The rows stand as near as they would without it where that puts the axis on
/// the grid, and a grid step farther apart where it doesn't, the graph's own
/// correspondence held in both; and where the layout pins the gap, the conflict
/// names the axis, and its room is the gap a step wider.
#[test]
fn a_grid_axis_takes_one_more_step_only_where_it_needs_one_both_pdks() {
    for pdk in PDKS {
        for (sites, cross_orbit) in [(true, false), (true, true), (false, false)] {
            let case = format!("{pdk}, sites={sites}, cross_orbit={cross_orbit}");
            let build = |free_gap: bool| {
                let m = build_site_only_mirror_request(
                    pdk,
                    free_gap,
                    false,
                    cross_orbit,
                    CorrTransform::MIRROR_Y,
                );
                if sites {
                    m
                } else {
                    materialize_direct_site_mirror_request(&m)
                }
            };
            let free = build(true);
            let nearest = gap_with_grid_axis(&free, None);
            // The upper row's offset is the gap and the lower row's height.
            let offset = nearest + 800;
            let on = -offset;
            let off = 5 - offset;
            assert_eq!(gap_with_grid_axis(&free, Some(on)), nearest, "{case}");
            assert_eq!(gap_with_grid_axis(&free, Some(off)), nearest + 5, "{case}");
            assert_eq!(gap_with_grid_axis(&free, Some(on - 10)), nearest, "{case}");

            let mut pinned = build(false);
            let rows = &mut pinned.placed.get_or_insert_default().native_rows;
            rows.get_or_insert_default().stated = vec![proto_gap(800, false)];
            pinned.placed.get_or_insert_default().grid_axis =
                MessageField::some(grid_axis(&[5 - 1600]));
            let (stopped, room) = room_for_failed(&pinned);
            let Failure::Constraint(failure) = failure_of(&stopped) else {
                panic!("{case}: {stopped:?}");
            };
            let conflict = failure.conflict.as_ref().expect("a conflict");
            let axis = "site_sym: its axis stands on the 5 nm grid, so that another frame can \
                        stand level with it, unless `exact_gap` pins the gaps between its rows";
            assert!(
                conflict.rows.iter().any(|row| row.reason == axis),
                "{case}: {:?}",
                conflict.rows
            );
            let room = room.expect("a room").gaps.expect("gaps");
            assert_eq!(room[0].least, 805, "{case}");
        }
    }
}
