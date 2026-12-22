// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Requests for the tests of the passes, the reading and its checks: the
//! hand-written drawing request's first request (testdata/drawing.txtpb),
//! its rules a PDK's descriptor, which each test edits as a message and
//! converts as the program does (`messages::request_of_message`), and the
//! hand-written native rows (testdata/rows.txtpb) and rows of cells
//! (testdata/cells.txtpb, mim_cells.txtpb), each read from its
//! binary by its place in the runfiles. Each case's answers are recorded
//! values.

#![allow(
    dead_code,
    reason = "each crate's tests use the helpers that they need"
)]

use buffa::Message;
use lowering_rust_proto::ledare::lowering;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows as placed;

fn bytes(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// The PDK's descriptor of `pdk`, "sky130A" or "gf180mcuD".
pub fn descriptor(pdk: &str) -> Pdk {
    Pdk::decode_from_slice(&bytes(&pdk.to_uppercase())).expect("a descriptor")
}

/// The hand-written drawing request.
pub fn drawing() -> lowering::Drawing {
    lowering::Drawing::decode_from_slice(&bytes("DRAWING")).expect("the drawing")
}

/// The hand-written drawing request's first request, its rules `pdk`'s.
pub fn first(pdk: &str) -> lowering::Request {
    let drawing = drawing();
    let mut first = drawing.first.as_option().expect("a first request").clone();
    first.rules = buffa::MessageField::some(descriptor(pdk));
    first
}

/// The hand-written native rows.
pub fn rows() -> placed::Rows {
    placed::Rows::decode_from_slice(&bytes("ROWS")).expect("the rows")
}

/// The hand-written row of cells (testdata/cells.txtpb): X1 as drawn, its
/// vss rail pin `cells.X1.vss` along its bottom, and X2 turned a quarter,
/// its rail pin `cells.X2.vss` upright along its right edge.
pub fn cells() -> placed::Rows {
    placed::Rows::decode_from_slice(&bytes("CELLS")).expect("the row of cells")
}

/// `m` with the row of cells ([`cells`]) as its native rows, their pins
/// among its pins and their objects among its objects, as the lowering's
/// caller gives them (lowered.py's `objects_of`).
pub fn with_cells(m: &mut lowering::Request) {
    let cells = cells();
    m.pins.extend(cells.pins.iter().cloned());
    m.objects
        .get_or_insert_default()
        .objects
        .extend(cells.objects.iter().cloned());
    m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(cells);
}

/// The hand-written row of cells on gf180mcuD (testdata/mim_cells.txtpb):
/// X1, a MIM capacitor, its pin `caps.X1.b` on its bottom plate's m4,
/// which refuses via3 (MIMTM.10), and `caps.X1.t` on the m5 over its top
/// plate, which refuses via4.
pub fn mim_cells() -> placed::Rows {
    placed::Rows::decode_from_slice(&bytes("MIM_CELLS")).expect("the row of cells")
}

/// `m` with the row of MIM cells ([`mim_cells`]) as its native rows, their
/// pins among its pins and their objects among its objects, its rules
/// gf180mcuD's.
pub fn with_mim_cells(m: &mut lowering::Request) {
    let cells = mim_cells();
    m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
    m.pins.extend(cells.pins.iter().cloned());
    m.objects
        .get_or_insert_default()
        .objects
        .extend(cells.objects.iter().cloned());
    m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(cells);
}

/// `message` as the program converts it, which these cases' edits keep
/// well formed.
pub fn request(message: &lowering::Request) -> request::Request {
    messages::request_of_message(message).expect("a request that converts")
}

pub use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;

fn node(kind: Kind) -> graph::Node {
    graph::Node {
        kind: Some(kind),
        ..Default::default()
    }
}

/// A pin of graph.proto, its native area off unless `area` says.
pub fn pin(name: &str, source: &str, area: graph::pin::NativeArea) -> graph::Node {
    node(Kind::Pin(Box::new(graph::Pin {
        name: name.into(),
        source: source.into(),
        native_area: buffa::EnumValue::from(area),
        ..Default::default()
    })))
}

pub fn junction(name: &str, layer: &str, reaching: bool) -> graph::Node {
    node(Kind::Junction(Box::new(graph::Junction {
        name: name.into(),
        layer: layer.into(),
        reaching,
        ..Default::default()
    })))
}

pub fn via(
    name: &str,
    bottom: &str,
    top: &str,
    at: Option<&str>,
    on: Option<(&str, &str)>,
) -> graph::Node {
    node(Kind::Via(Box::new(graph::Via {
        name: name.into(),
        bottom: bottom.into(),
        top: top.into(),
        at: at.map(String::from),
        on: match on {
            Some((first, second)) => buffa::MessageField::some(graph::Landing {
                first: first.into(),
                second: second.into(),
                ..Default::default()
            }),
            None => buffa::MessageField::none(),
        },
        ..Default::default()
    })))
}

pub fn boundary(name: &str, layer: &str, side: graph::boundary::Side) -> graph::Node {
    node(Kind::Boundary(Box::new(graph::Boundary {
        name: name.into(),
        layer: layer.into(),
        side: buffa::EnumValue::from(side),
        ..Default::default()
    })))
}

/// A segment of graph.proto: of its layer's least width where `width` is
/// 0, and continuing a rail where `continues`.
pub fn segment(
    name: &str,
    layer: &str,
    start: &str,
    end: &str,
    direction: graph::segment::Direction,
    width: i64,
    continues: bool,
) -> graph::Segment {
    graph::Segment {
        name: name.into(),
        layer: layer.into(),
        start: start.into(),
        end: end.into(),
        direction: buffa::EnumValue::from(direction),
        width,
        continues,
        ..Default::default()
    }
}

use cell_rust_proto::ledare::{Rect, Shape};

pub fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

pub fn shape(layer: &str, net: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: buffa::MessageField::some(at),
        ..Default::default()
    }
}

/// The request's pin `name` at `shape`.
pub fn request_pin(name: &str, shape: Shape) -> placed::Pin {
    placed::Pin {
        name: name.into(),
        shape: buffa::MessageField::some(shape),
        ..Default::default()
    }
}

/// An object of the request's own, of no row, standing for every layer.
pub fn object(name: &str, at: Rect) -> placed::Object {
    placed::Object {
        name: name.into(),
        rect: buffa::MessageField::some(at),
        ..Default::default()
    }
}

/// The request's native rows: one tap row whose rail, `tap.rail`, of vss
/// on m1, stands from `y0` to `y1`, a pin of the request too.
pub fn rail_rows(m: &mut lowering::Request, y0: i64, y1: i64) {
    let rail = shape("m1", "vss", rect(-1000, y0, 1000, y1));
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    *rows = placed::Rows {
        rows: vec![placed::Row {
            name: "tap".into(),
            envelope: buffa::MessageField::some(rect(-1000, y0.min(-200), 1000, y1.max(200))),
            rail: buffa::MessageField::some(placed::Contact {
                name: "tap.rail".into(),
                shape: buffa::MessageField::some(rail.clone()),
                region: buffa::MessageField::some(rect(-1000, y0, 1000, y1)),
                kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    m.pins.push(request_pin("tap.rail", rail));
}

/// The hand-written rows in one frame, their frames left out, with their
/// one gap's least and stated.
pub fn one_frame() -> placed::Rows {
    let mut rows = rows();
    rows.frames.clear();
    rows.frame_gaps.clear();
    rows.align = buffa::MessageField::none();
    for r in &mut rows.rows {
        r.frame.clear();
    }
    rows.least.truncate(1);
    rows.stated.truncate(1);
    rows
}

/// Two frames side by side, left and right, each of one row of its name,
/// 100 nm square, and an m1 shape that the row owns, aligned at their tops,
/// their gap free: what the requests of frames past 64 bits start from.
pub fn frames_rows() -> placed::Rows {
    use placed::__buffa::oneof::align::Align;
    use placed::__buffa::oneof::gap::Gap;
    let mut rows = placed::Rows::default();
    for (name, x) in [("left", 0), ("right", 1000)] {
        let envelope = rect(x, 0, x + 100, 100);
        let s = shape("m1", name, envelope.clone());
        rows.rows.push(placed::Row {
            name: name.into(),
            frame: name.into(),
            envelope: buffa::MessageField::some(envelope.clone()),
            ..Default::default()
        });
        rows.frames.push(placed::Frame {
            name: name.into(),
            rows: vec![name.into()],
            offset: x,
            envelope: buffa::MessageField::some(envelope.clone()),
            extent: buffa::MessageField::some(envelope),
            shapes: vec![s.clone()],
            ..Default::default()
        });
        rows.owners.push(placed::Owner {
            shape: i32::try_from(rows.shapes.len()).expect("a few shapes"),
            row: name.into(),
            ..Default::default()
        });
        rows.shapes.push(s);
    }
    rows.frame_gaps.push(placed::Gap {
        gap: Some(Gap::AtLeast(0)),
        ..Default::default()
    });
    rows.align = buffa::MessageField::some(placed::Align {
        align: Some(Align::Side(buffa::EnumValue::from(
            placed::align::Side::TOP,
        ))),
        ..Default::default()
    });
    rows
}

/// A first request of `rows` alone, on sky130A.
pub fn frames_request(rows: placed::Rows) -> lowering::Request {
    let mut m = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(descriptor("sky130A")),
        ..Default::default()
    };
    let circuit = m.circuit.get_or_insert_default();
    circuit.name = "probe".into();
    circuit.module.get_or_insert_default().name = "probe".into();
    m.graph.get_or_insert_default();
    m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(rows);
    m
}

/// The request that the reading's tests read, of `pdk`: two rows, a tap
/// row's rail continued to the cell's edge, a landing on a track, a width,
/// a spacing and its least spaces, a relaxation of another kind, and
/// native area asked of two pins.
pub fn rich(pdk: &str) -> lowering::Request {
    use graph::boundary::Side;
    use graph::pin::NativeArea;
    use graph::segment::Direction::{RIGHT, UP};
    let mut m = first(pdk);
    let placed = m.placed.get_or_insert_default();
    placed.frozen = false;
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    module.body = Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            nets: vec!["x".into(), "vss".into(), "a".into()],
            ..Default::default()
        },
    )));
    let rail = shape("m1", "vss", rect(-1000, -570, 1000, -230));
    let placed = m.placed.get_or_insert_default();
    let rows = placed.native_rows.get_or_insert_default();
    rows.rows.push(placed::Row {
        name: "tap".into(),
        offset: -400,
        envelope: buffa::MessageField::some(rect(-1000, -600, 1000, -200)),
        rail: buffa::MessageField::some(placed::Contact {
            name: "tap.rail".into(),
            shape: buffa::MessageField::some(rail.clone()),
            region: buffa::MessageField::some(rect(-1000, -570, 1000, -230)),
            kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
            ..Default::default()
        }),
        ..Default::default()
    });
    rows.least.push(0);
    placed
        .shapes
        .push(shape("m1", "x", rect(-1300, -900, -700, 1300)));
    placed
        .shapes
        .push(shape("m2", "vss", rect(2000, -600, 2400, -200)));
    m.pins.push(request_pin("tap.rail", rail));
    let g = m.graph.get_or_insert_default();
    g.nodes.extend([
        pin("r", "tap.rail", NativeArea::OFF),
        boundary("e", "m1", Side::RIGHT),
        via("L", "m2", "m3", None, Some(("u", "v"))),
        junction("j", "m3", false),
        junction("k", "m2", false),
    ]);
    if let Some(Kind::Pin(pa)) = &mut g.nodes[0].kind {
        pa.native_area = buffa::EnumValue::from(NativeArea::REQUIRED);
    }
    g.segments.extend([
        segment("c", "m1", "r", "e", RIGHT, 0, true),
        segment("t", "m3", "L", "j", UP, 0, false),
        segment("z", "m2", "u", "k", RIGHT, 0, false),
    ]);
    g.widths.push(graph::Width {
        name: "wide".into(),
        nets: vec!["x".into()],
        nm: 400,
        ..Default::default()
    });
    g.spacings.push(graph::Spacing {
        name: "apart".into(),
        a: vec!["x".into()],
        b: vec!["vss".into()],
        times: 2,
        ..Default::default()
    });
    m.stated.push(statements_rust_proto::ledare::Statement {
        kind: Some(
            statements_rust_proto::ledare::statement::Kind::AllowMinSpace(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    nets: vec!["x".into(), "vss".into()],
                    layers: vec!["m3".into()],
                    why: "the least".into(),
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    });
    m.stated.push(statements_rust_proto::ledare::Statement {
        kind: Some(statements_rust_proto::ledare::statement::Kind::NoWidening(
            Box::new(cell_rust_proto::ledare::RelaxationStatement {
                nets: vec!["x".into()],
                why: "another relaxation".into(),
                ..Default::default()
            }),
        )),
        ..Default::default()
    });
    m
}

/// The hand-written room's request (testdata/room_request.txtpb), its
/// failed request `request`.
pub fn room(request: &lowering::Request) -> lowering::RoomRequest {
    let mut room =
        lowering::RoomRequest::decode_from_slice(&bytes("ROOM_REQUEST")).expect("the room");
    room.request = buffa::MessageField::some(request.clone());
    room
}
