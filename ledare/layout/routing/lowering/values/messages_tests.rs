// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The decoders' own cases, each refusal's words derived from the field's
//! decoding rule: of testdata/drawing.txtpb's drawing request, its first
//! request and its decision, and of testdata/rows.txtpb's rows, edited into
//! each kind of refusal (a message unset, an enum UNSPECIFIED or unknown, a
//! key or a member twice, a rectangle unset or empty, a source unknown,
//! what the statements', the graph's and the rows' own conversions refuse,
//! and what the lowering would misread), the first of two that the decoding
//! meets, and the edits that it takes; and the values that the written
//! messages give. Of testdata/room_request.txtpb's room's request and its
//! conflict, room.txtpb's room, drawn.txtpb's drawing's result and
//! failure.txtpb's failure alike, a conflict whose text can't be written
//! among the refusals.

use buffa::{EnumValue, Message, MessageField};
use graph_rust_proto::ledare::routing::{Correspondence, Pair, Width};
use lowered_rows::{Edges, Kind, Role};
use lowering::cut_choice::Way as W;
use placed::{Apart, Gap, Reach};
use results::{
    AccessBound, BoundSide, Choices, DecidedBounds, DecidedLevels, FrameGapTaken, GapTaken,
    LandingBound, OrderTaken, RoomMode, RoomTaken, RoomVia, SideTaken,
};

use super::*;

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// testdata/drawing.txtpb, which the build writes as its binary.
fn written() -> lowering::Drawing {
    lowering::Drawing::decode_from_slice(&runfile("DRAWING")).expect("the drawing decodes")
}

/// testdata/rows.txtpb, which the build writes as its binary.
fn written_rows() -> view::Rows {
    view::Rows::decode_from_slice(&runfile("ROWS")).expect("the rows decode")
}

/// testdata/room_request.txtpb, room.txtpb and drawn.txtpb, which the build
/// writes as their binaries.
fn written_room_request() -> lowering::RoomRequest {
    lowering::RoomRequest::decode_from_slice(&runfile("ROOM_REQUEST")).expect("it decodes")
}

fn written_room() -> lowering::Room {
    lowering::Room::decode_from_slice(&runfile("ROOM")).expect("the room decodes")
}

fn written_drawn() -> lowering::Drawn {
    lowering::Drawn::decode_from_slice(&runfile("DRAWN")).expect("the result decodes")
}

/// testdata/failure.txtpb, which the build writes as its binary.
fn written_failure() -> lowering::Failure {
    lowering::Failure::decode_from_slice(&runfile("FAILURE")).expect("the failure decodes")
}

type Edit<M> = Box<dyn Fn(&mut M)>;

/// Each edit's refusal, of the message that `decode` reads of the written
/// `message` so edited, against its words.
fn assert_refused<M: Clone, T>(
    message: &M,
    decode: impl Fn(&M) -> Result<T, String>,
    cases: Vec<(Edit<M>, &str)>,
) {
    for (i, (edit, words)) in cases.into_iter().enumerate() {
        let mut edited = message.clone();
        edit(&mut edited);
        match decode(&edited) {
            Ok(_) => panic!("case {i} accepted despite its refusal rule: {words}"),
            Err(refused) => assert_eq!(refused, words, "case {i}"),
        }
    }
}

/// Each mutation names the rule that determines its literal refusal.
fn assert_format_refusals<M: Clone, T>(
    message: &M,
    decode: impl Fn(&M) -> Result<T, String>,
    cases: Vec<(&str, Edit<M>, &str)>,
) {
    for (cause, edit, words) in cases {
        let mut edited = message.clone();
        edit(&mut edited);
        assert_eq!(decode(&edited).err().as_deref(), Some(words), "{cause}");
    }
}

fn first(m: &mut lowering::Drawing) -> &mut lowering::Request {
    m.first.get_or_insert_default()
}

fn request() -> lowering::Request {
    written()
        .first
        .as_option()
        .expect("a first request")
        .clone()
}

fn placed(m: &mut lowering::Request) -> &mut lowering::Placed {
    m.placed.get_or_insert_default()
}

fn rows(m: &mut lowering::Request) -> &mut view::Rows {
    placed(m).native_rows.get_or_insert_default()
}

fn graph(m: &mut lowering::Request) -> &mut graph_rust_proto::ledare::routing::Graph {
    m.graph.get_or_insert_default()
}

/// A drawing request's two rows messages, its first request's and its own,
/// which an edit that both decodings take changes alike.
fn both_rows(m: &mut lowering::Drawing) -> [&mut view::Rows; 2] {
    let lowering::Drawing {
        first, native_rows, ..
    } = m;
    [
        rows(first.get_or_insert_default()),
        native_rows.get_or_insert_default(),
    ]
}

fn decision(m: &mut lowering::Drawing) -> &mut lowering::Decision {
    m.decision.get_or_insert_default()
}

/// The written decision's bounds that its decide pass read.
fn bounds(m: &mut lowering::Drawing) -> &mut lowering::DecidedBounds {
    decision(m).bounds.get_or_insert_default()
}

/// The written decision's first pass's relation ruled out.
fn ruled(m: &mut lowering::Drawing) -> &mut SpatialOrder {
    let found = &mut decision(m).discovery.get_or_insert_default().passes[0];
    &mut found.candidates.get_or_insert_default().ruled_out[0].relations[0]
}

fn clusters(m: &mut lowering::Drawing) -> &mut lowering::Clusters {
    decision(m).clusters.get_or_insert_default()
}

fn rect(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> MessageField<RectMessage, buffa::Inline<RectMessage>> {
    MessageField::some(RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

/// A frame of the one row "upper", its envelope and extent 10 nm across.
fn frame(rows: &[&str]) -> view::Frame {
    view::Frame {
        name: "f".into(),
        rows: rows.iter().map(|r| r.to_string()).collect(),
        envelope: rect(0, 0, 10, 10),
        extent: rect(0, 0, 10, 10),
        ..Default::default()
    }
}

fn row(name: &str) -> view::Row {
    view::Row {
        name: name.into(),
        envelope: rect(0, 0, 10, 10),
        ..Default::default()
    }
}

fn gap(gap: view::gap::Gap) -> view::Gap {
    view::Gap {
        gap: Some(gap),
        ..Default::default()
    }
}

const SHAPE: &str = "Shape(layer='m1', rect=Rect(x0=-100, y0=300, x1=100, y1=600), net='a'";

#[test]
fn the_first_request_refuses_what_its_records_cant_hold() {
    let cases: Vec<(Edit<lowering::Request>, &str)> = vec![
        (Box::new(|m| drop(m.rules.take())), "request.rules: unset"),
        (
            Box::new(|m| drop(m.circuit.take())),
            "request.circuit: unset",
        ),
        (Box::new(|m| drop(m.placed.take())), "request.placed: unset"),
        (Box::new(|m| drop(m.graph.take())), "request.graph: unset"),
        (
            // The required fields in their order: the rules before the graph.
            Box::new(|m| drop((m.graph.take(), m.rules.take()))),
            "request.rules: unset",
        ),
        (
            Box::new(|m| drop(m.circuit.get_or_insert_default().module.take())),
            "request.circuit.module: unset",
        ),
        (
            Box::new(|m| m.completion = EnumValue::from(0)),
            "request.completion: unspecified",
        ),
        (
            Box::new(|m| m.completion = EnumValue::from(7)),
            "request.completion: unknown value 7",
        ),
        (
            Box::new(|m| placed(m).abutting[0] = EnumValue::from(0)),
            "request.placed.abutting[0]: unspecified",
        ),
        (
            Box::new(|m| {
                let pin = m.pins[0].clone();
                m.pins.push(pin);
            }),
            "request.pins: 'pa' comes twice",
        ),
        (
            Box::new(|m| placed(m).abutting.push(EnumValue::from(1))),
            "request.placed.abutting: 'top' comes twice",
        ),
        (
            // Equal but for its source: the member that comes twice is the
            // second, with its own.
            Box::new(|m| {
                let mut terminal = m.placed.matched_terminals[0].clone();
                terminal.source = EnumValue::from(2);
                placed(m).matched_terminals.push(terminal);
            }),
            "request.placed.matched_terminals: Shape(layer='m1', rect=Rect(x0=-100, y0=300, \
             x1=100, y1=600), net='a', source=2, relaxed_strip=False) comes twice",
        ),
        (
            Box::new(|m| drop(placed(m).shapes[0].rect.take())),
            "request.placed.shapes[0].rect: unset",
        ),
        (
            Box::new(|m| placed(m).shapes[2].rect.get_or_insert_default().y1 = 50),
            "request.placed.shapes[2].rect: empty rectangle (-0.7, 0.05)-(0.7, 0.05) um",
        ),
        (
            Box::new(|m| placed(m).extent.get_or_insert_default().x1 = -700),
            "request.placed.extent: empty rectangle (-0.7, 0.05)-(-0.7, 0.95) um",
        ),
        (
            Box::new(|m| placed(m).shapes[0].source = EnumValue::from(9)),
            "request.placed.shapes[0].source: unknown value 9",
        ),
        (
            Box::new(|m| drop(m.pins[0].shape.take())),
            "request.pins[0].shape: unset",
        ),
        (
            Box::new(|m| drop(m.pins[1].shape.get_or_insert_default().rect.take())),
            "request.pins[1].shape.rect: unset",
        ),
        (
            Box::new(|m| m.pins[1].shape.get_or_insert_default().source = EnumValue::from(9)),
            "request.pins[1].shape.source: unknown value 9",
        ),
        (
            Box::new(|m| drop(m.objects.get_or_insert_default().objects[0].rect.take())),
            "request.objects.objects[0].rect: unset",
        ),
        (
            Box::new(|m| m.objects.get_or_insert_default().objects[0].role = EnumValue::from(9)),
            "request.objects.objects[0]: object 'row.upper': role 9 is none of an object's",
        ),
        (
            Box::new(|m| {
                let objects = &mut m.objects.get_or_insert_default().objects;
                let space = objects[1].spaces[0].clone();
                objects[1].spaces.push(space);
            }),
            "request.objects.objects[1]: object 'R1.a''s spaces: 'm1' comes twice",
        ),
        (
            Box::new(|m| m.objects.get_or_insert_default().objects[1].no_layers = true),
            "request.objects.objects[1]: object 'R1.a': it stands for no layer, so it lists no \
             layers and no spaces of its own",
        ),
        (
            Box::new(|m| m.stated[0] = Default::default()),
            "request.stated[0]: statement: its kind is unset",
        ),
    ];
    assert_refused(&request(), request_of_message, cases);
}

#[test]
fn the_first_request_refuses_after_its_graph_and_its_rows_what_they_refuse() {
    use graph_rust_proto::ledare::routing::{Distance, SameMetal, Spacing, Within};
    let within = |end: i32| Within {
        name: "c".into(),
        end: EnumValue::from(end),
        ..Default::default()
    };
    let cases: Vec<(Edit<lowering::Request>, &str)> = vec![
        (
            Box::new(|m| graph(m).nodes.push(Default::default())),
            "request.graph: graph.nodes[4]: its kind (pin, junction, via or boundary) is unset",
        ),
        (
            Box::new(|m| graph(m).segments[0].name = "v".into()),
            "request.graph: graph.nodes and segments: the name 'v' repeats, where the lowering \
             asks for unique names",
        ),
        (
            // A node given twice.
            Box::new(|m| {
                let g = graph(m);
                let node = g.nodes[0].clone();
                g.nodes.push(node);
            }),
            "request.graph: graph.nodes and segments: the name 'pa' repeats, where the lowering \
             asks for unique names",
        ),
        (
            // A segment given twice.
            Box::new(|m| {
                let g = graph(m);
                let segment = g.segments[0].clone();
                g.segments.push(segment);
            }),
            "request.graph: graph.nodes and segments: the name 'w' repeats, where the lowering \
             asks for unique names",
        ),
        (
            // Two correspondences of one name, each of them whole.
            Box::new(|m| {
                let pair = Correspondence {
                    name: "c".into(),
                    about: MessageField::some(Pair {
                        first: "pa".into(),
                        second: "pb".into(),
                        ..Default::default()
                    }),
                    transform: EnumValue::from(1),
                    free: vec![EnumValue::from(1)],
                    ..Default::default()
                };
                graph(m).correspondences.extend([pair.clone(), pair]);
            }),
            "request.graph: graph.correspondences: the name 'c' repeats, where the lowering asks \
             for unique names",
        ),
        (
            Box::new(|m| {
                graph(m).correspondences.push(Correspondence {
                    name: "c".into(),
                    about: MessageField::some(Pair {
                        first: "pa".into(),
                        second: "pb".into(),
                        ..Default::default()
                    }),
                    transform: EnumValue::from(1),
                    free: vec![EnumValue::from(1), EnumValue::from(5)],
                    ..Default::default()
                })
            }),
            "request.graph: graph.correspondences[0].free[1]: unknown value 5",
        ),
        (
            // The orders come last.
            Box::new(|m| {
                let g = graph(m);
                g.orders[0].direction = EnumValue::from(0);
                for _ in 0..2 {
                    g.widths.push(Width {
                        name: "w".into(),
                        ..Default::default()
                    });
                }
            }),
            "request.graph: graph.widths: the name 'w' repeats, where the lowering asks for \
             unique names",
        ),
        (
            Box::new(|m| graph(m).orders[0].direction = EnumValue::from(0)),
            "request.graph: graph.orders[0].direction: unspecified",
        ),
        (
            Box::new(move |m| graph(m).withins.push(within(7))),
            "request.graph: graph.withins[0].end: unknown value 7",
        ),
        (
            // A within's end comes with the records, before the names.
            Box::new(move |m| {
                let g = graph(m);
                for _ in 0..2 {
                    g.spacings.push(Spacing {
                        name: "s".into(),
                        ..Default::default()
                    });
                }
                g.withins.push(within(0));
            }),
            "request.graph: graph.withins[0].end: unspecified",
        ),
        (
            // The withins' names after the same metals', before the orders.
            Box::new(move |m| {
                let g = graph(m);
                g.orders[0].direction = EnumValue::from(0);
                g.withins.extend([within(2), within(1)]);
            }),
            "request.graph: graph.withins: the name 'c' repeats, where the lowering asks for \
             unique names",
        ),
        (
            Box::new(move |m| {
                let g = graph(m);
                g.withins.extend([within(2), within(1)]);
                for _ in 0..2 {
                    g.same_metals.push(SameMetal {
                        name: "s".into(),
                        coverage: EnumValue::from(1),
                        ..Default::default()
                    });
                }
            }),
            "request.graph: graph.same_metals: the name 's' repeats, where the lowering asks for \
             unique names",
        ),
        (
            // The distances' names after the withins', before the orders.
            Box::new(move |m| {
                let g = graph(m);
                g.orders[0].direction = EnumValue::from(0);
                for _ in 0..2 {
                    g.distances.push(Distance {
                        name: "d".into(),
                        ..Default::default()
                    });
                }
            }),
            "request.graph: graph.distances: the name 'd' repeats, where the lowering asks for \
             unique names",
        ),
        (
            Box::new(move |m| {
                let g = graph(m);
                for _ in 0..2 {
                    g.distances.push(Distance {
                        name: "d".into(),
                        ..Default::default()
                    });
                }
                g.withins.extend([within(2), within(1)]);
            }),
            "request.graph: graph.withins: the name 'c' repeats, where the lowering asks for \
             unique names",
        ),
        (
            Box::new(|m| drop(rows(m).rows[0].envelope.take())),
            "request.placed.native_rows: rows[0].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            Box::new(|m| {
                let _ = rows(m).align.get_or_insert_default();
            }),
            "request.placed.native_rows: align is set, but is neither a side nor rows",
        ),
        (
            Box::new(|m| {
                let r = rows(m);
                r.rows.push(row("lower"));
                r.least.push(0);
                r.stated.push(gap(view::gap::Gap::AtLeast(-5)));
            }),
            "request.placed.native_rows: at_least(-5): a gap is nonnegative integer nanometres",
        ),
    ];
    assert_refused(&request(), request_of_message, cases);
}

#[test]
fn the_first_request_refuses_rows_that_the_lowering_would_misread() {
    let cases: Vec<(Edit<lowering::Request>, &str)> = vec![
        (
            Box::new(|m| rows(m).frames.push(frame(&["upper"]))),
            "request.placed.native_rows.rows[0].frame: '' names no frame",
        ),
        (
            Box::new(|m| {
                rows(m).frames.push(frame(&["upper", "gone"]));
                rows(m).rows[0].frame = "f".into();
            }),
            "request.placed.native_rows.frames[0].rows: 'gone' names no row",
        ),
        (
            Box::new(|m| {
                rows(m).frames.push(frame(&["upper"]));
                rows(m).rows[0].frame = "f".into();
                let align = rows(m).align.get_or_insert_default();
                align.align = Some(view::align::Align::Rows(Box::new(view::align::Named {
                    rows: vec!["gone".into()],
                    ..Default::default()
                })));
            }),
            "request.placed.native_rows.align.rows[0]: 'gone' names no row",
        ),
        (
            // The anchors come before the reaches.
            Box::new(|m| {
                rows(m).reaches.push(view::Reach {
                    lower: "gone".into(),
                    upper: "upper".into(),
                    ..Default::default()
                });
                rows(m).anchors.push(view::Anchor {
                    name: "pa".into(),
                    row: "no".into(),
                    ..Default::default()
                });
            }),
            "request.placed.native_rows.anchors[0].row: 'no' names no row",
        ),
        (
            Box::new(|m| {
                rows(m).stepped.push(view::Stepped {
                    row: "upper".into(),
                    steps: vec![view::StepReach {
                        reach: MessageField::some(view::Reach {
                            lower: "upper".into(),
                            upper: "upper".into(),
                            ..Default::default()
                        }),
                        apart: vec![view::Apart {
                            lower: "upper".into(),
                            upper: "no".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            }),
            "request.placed.native_rows.stepped[0].steps[0]: 'no' names no row",
        ),
        (
            Box::new(|m| {
                rows(m).beyond.push(view::Apart {
                    lower: "no".into(),
                    upper: "upper".into(),
                    ..Default::default()
                })
            }),
            "request.placed.native_rows.beyond[0]: 'no' names no row",
        ),
        (
            Box::new(|m| rows(m).least.push(100)),
            "request.placed.native_rows.least: holds 1, where the rows have 0 gaps",
        ),
        (
            Box::new(|m| rows(m).rows.push(row("lower"))),
            "request.placed.native_rows.least: holds 0, where the rows have 1 gaps",
        ),
        (
            Box::new(|m| rows(m).stated.push(gap(view::gap::Gap::Nm(0)))),
            "request.placed.native_rows.stated: holds 1, where the rows have 0 gaps",
        ),
        (
            Box::new(|m| {
                rows(m).frames.push(frame(&["upper"]));
                rows(m).rows[0].frame = "f".into();
                rows(m).frame_gaps.push(gap(view::gap::Gap::Nm(0)));
            }),
            "request.placed.native_rows.frame_gaps: holds 1, where the rows have 0 gaps",
        ),
    ];
    assert_refused(&request(), request_of_message, cases);
}

#[test]
fn first_request_conversion_refuses_fields_in_reading_order() {
    let cases: Vec<(Edit<lowering::Request>, &str)> = vec![
        (
            // The objects come before the circuit.
            Box::new(|m| {
                drop(m.circuit.get_or_insert_default().module.take());
                let objects = &mut m.objects.get_or_insert_default().objects;
                objects.push(objects[0].clone());
            }),
            "request.objects: 'row.upper' comes twice",
        ),
        (
            // An item, read before its key: its refusal first.
            Box::new(|m| {
                let objects = &mut m.objects.get_or_insert_default().objects;
                objects.push(objects[0].clone());
                drop(objects[2].rect.take());
            }),
            "request.objects.objects[2].rect: unset",
        ),
        (
            // Every matched terminal read, before a member that comes twice.
            Box::new(|m| {
                let terminals = &mut placed(m).matched_terminals;
                terminals.push(terminals[0].clone());
                terminals.push(ShapeMessage {
                    layer: "m1".into(),
                    ..Default::default()
                });
            }),
            "request.placed.matched_terminals[3].rect: unset",
        ),
        (
            // The rows come before the shapes.
            Box::new(|m| {
                drop(placed(m).shapes[0].rect.take());
                drop(rows(m).rows[0].envelope.take());
            }),
            "request.placed.native_rows: rows[0].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            // The pins come before the completion.
            Box::new(|m| {
                m.completion = EnumValue::from(0);
                let pin = m.pins[0].clone();
                m.pins.push(pin);
            }),
            "request.pins: 'pa' comes twice",
        ),
    ];
    assert_refused(&request(), request_of_message, cases);
}

#[test]
fn the_rows_refuse_what_no_rows_give() {
    let cases: Vec<(Edit<view::Rows>, &str)> = vec![
        (
            Box::new(|m| m.stated[0] = Default::default()),
            "a gap is neither nm nor at_least",
        ),
        (
            Box::new(|m| m.stated[2] = gap(view::gap::Gap::AtLeast(-1))),
            "at_least(-1): a gap is nonnegative integer nanometres",
        ),
        (
            Box::new(|m| m.align = MessageField::some(Default::default())),
            "align is set, but is neither a side nor rows",
        ),
        (
            Box::new(|m| {
                m.align.get_or_insert_default().align =
                    Some(view::align::Align::Side(EnumValue::from(4)))
            }),
            "align: side 4 is neither top nor bottom",
        ),
        (
            Box::new(|m| m.rows[0].contacts[0].kind = EnumValue::from(0)),
            "contact 'upper.a.sd.0': kind 0 is none of a contact's",
        ),
        (
            Box::new(|m| m.objects[0].role = EnumValue::from(9)),
            "object 'row.upper': role 9 is none of an object's",
        ),
        (
            Box::new(|m| m.owners[0].shape = 3),
            "owners: shape 3 of 3 shapes is none of them",
        ),
        (
            Box::new(|m| m.owners[0].shape = -1),
            "owners: shape -1 of 3 shapes is none of them",
        ),
        (
            Box::new(|m| m.edges[0].shape = 7),
            "edges: shape 7 of 3 shapes is none of them",
        ),
        (
            Box::new(|m| {
                let pin = m.pins[0].clone();
                m.pins.push(pin);
            }),
            "pins: 'upper.a.sd.0' comes twice",
        ),
        (
            Box::new(|m| {
                let edges = m.edges[0].clone();
                m.edges.push(edges);
            }),
            "edges: Shape(layer='nwell', rect=Rect(x0=-700, y0=50, x1=700, y1=950), net='', \
             source=0, relaxed_strip=False) comes twice",
        ),
        (
            // The owners' two shapes equal but for their sources: the key
            // that comes twice is the second's, with its own.
            Box::new(|m| {
                m.shapes[0] = m.shapes[2].clone();
                m.shapes[0].source = EnumValue::from(1);
            }),
            "owners: Shape(layer='m1', rect=Rect(x0=-100, y0=300, x1=100, y1=600), net='a', \
             source=1, relaxed_strip=True) comes twice",
        ),
        (
            Box::new(|m| {
                let space = m.objects[0].spaces[0].clone();
                m.objects[0].spaces.push(space);
            }),
            "object 'row.upper''s spaces: 'm4' comes twice",
        ),
        (
            Box::new(|m| m.pins[0].shape.get_or_insert_default().source = EnumValue::from(-1)),
            "pins[0].shape.source: unknown value -1",
        ),
        (
            Box::new(|m| drop(m.rows[1].envelope.take())),
            "rows[1].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            // The shapes come first, and the rows before the frames.
            Box::new(|m| {
                drop(m.rows[1].envelope.take());
                m.shapes[2].rect.get_or_insert_default().x1 = -100;
            }),
            "shapes[2].rect: empty rectangle (-0.1, 0.3)-(-0.1, 0.6) um",
        ),
        (
            Box::new(|m| {
                m.frames[0].extent.get_or_insert_default().x0 = 700;
                drop(m.rows[1].envelope.take());
            }),
            "rows[1].envelope: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            Box::new(|m| m.matched_groups[0].held[1].channels[0] = Default::default()),
            "matched_groups[0].held[1].channels[0]: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            Box::new(|m| m.placed_channels[0].channels[2] = Default::default()),
            "placed_channels[0].channels[2]: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            Box::new(|m| m.fingers = vec![Default::default()]),
            "fingers[0]: empty rectangle (0, 0)-(0, 0) um",
        ),
    ];
    assert_refused(&written_rows(), rows_messages::rows_of_message, cases);
}

#[test]
fn the_drawing_request_refuses_what_its_decision_cant_hold() {
    let cases: Vec<(Edit<lowering::Drawing>, &str)> = vec![
        (Box::new(|m| drop(m.first.take())), "drawing.first: unset"),
        (
            Box::new(|m| drop(m.decision.take())),
            "drawing.decision: unset",
        ),
        (
            Box::new(|m| drop(m.native_rows.take())),
            "drawing.native_rows: unset",
        ),
        (
            Box::new(|m| drop(decision(m).clusters.take())),
            "drawing.decision.clusters: unset",
        ),
        (
            Box::new(|m| drop(decision(m).discovery.take())),
            "drawing.decision.discovery: unset",
        ),
        (
            Box::new(|m| drop(decision(m).crossings[0].band.take())),
            "drawing.decision.crossings[0].band: unset",
        ),
        (
            Box::new(|m| decision(m).choices[0].options[0].ways[0].way = EnumValue::from(0)),
            "drawing.decision.choices[0].options[0].ways[0].way: unspecified",
        ),
        (
            Box::new(|m| decision(m).choices[1].left_out.push(EnumValue::from(5))),
            "drawing.decision.choices[1].left_out[2]: unknown value 5",
        ),
        (
            Box::new(|m| {
                decision(m).choices[1]
                    .left_out
                    .push(EnumValue::from(W::ONE_CUT))
            }),
            "drawing.decision.choices[1].left_out: None comes twice",
        ),
        (
            Box::new(|m| decision(m).choices[1].members[0].cuts.push("via1".into())),
            "drawing.decision.choices[1].members[0].cuts: 'via1' comes twice",
        ),
        (
            Box::new(|m| decision(m).orders[0].direction = EnumValue::from(0)),
            "drawing.decision.orders[0].direction: unspecified",
        ),
        (
            Box::new(|m| {
                let offset = decision(m).row_offsets[0].clone();
                decision(m).row_offsets.push(offset);
            }),
            "drawing.decision.row_offsets: 'upper' comes twice",
        ),
        (
            // Twice, of no frame: the decision comes to the first.
            Box::new(|m| {
                for _ in 0..2 {
                    decision(m).frame_offsets.push(lowering::FrameOffset {
                        frame: "left".into(),
                        ..Default::default()
                    });
                }
            }),
            "drawing.decision.frame_offsets: 'left' comes twice",
        ),
        (
            // Its vias sorted, so that the words don't follow a hash's
            // order.
            Box::new(|m| {
                let pair = clusters(m).pairs[0].clone();
                clusters(m).pairs.push(pair);
            }),
            "drawing.decision.clusters.pairs: ('via1', ['u', 'v']) comes twice",
        ),
        (
            Box::new(|m| clusters(m).pairs[0].vias.push("u".into())),
            "drawing.decision.clusters.pairs[0].vias: 'u' comes twice",
        ),
        (
            Box::new(|m| {
                let gap = clusters(m).gaps[0].clone();
                clusters(m).gaps.push(gap);
            }),
            "drawing.decision.clusters.gaps: 'via1' comes twice",
        ),
        (
            Box::new(|m| {
                let tight = clusters(m).tight[0].clone();
                clusters(m).tight.push(tight);
            }),
            "drawing.decision.clusters.tight: ('u', 'via1') comes twice",
        ),
        (
            Box::new(|m| {
                let before = clusters(m).before[0].clone();
                clusters(m).before.push(before);
            }),
            "drawing.decision.clusters.before: ('v', 'via1') comes twice",
        ),
        (
            Box::new(|m| clusters(m).before[0].holders.push("row.upper".into())),
            "drawing.decision.clusters.before[0].holders: 'row.upper' comes twice",
        ),
        (
            Box::new(|m| {
                let crossing = decision(m).crossings[0].clone();
                decision(m).crossings.push(crossing);
            }),
            "drawing.decision.crossings: Crossing(owner='a', layer='m3', band=Band(statement=\
             'matched M1 M2', row='$row.upper', y0=0, y1=280, frame='$zero')) comes twice",
        ),
        (
            Box::new(|m| {
                let target = decision(m).targets[0].clone();
                decision(m).targets.push(target);
            }),
            "drawing.decision.targets: 'v' comes twice",
        ),
        (
            Box::new(|m| decision(m).targets[0].cuts.push("via1".into())),
            "drawing.decision.targets[0].cuts: 'via1' comes twice",
        ),
        (
            Box::new(|m| decision(m).stated.push("v".into())),
            "drawing.decision.stated: 'v' comes twice",
        ),
        (
            Box::new(|m| {
                let found = &mut decision(m).discovery.get_or_insert_default().passes[0];
                found.candidates.get_or_insert_default().forced[0].direction = EnumValue::from(0);
            }),
            "drawing.decision.discovery.passes[0].candidates.forced[0].direction: unspecified",
        ),
        (
            Box::new(|m| {
                let found = &mut decision(m).discovery.get_or_insert_default().passes[0];
                let pair = &mut found.candidates.get_or_insert_default().pairs[0];
                pair.relations[1].direction = EnumValue::from(9);
            }),
            "drawing.decision.discovery.passes[0].candidates.pairs[0].relations[1].direction: \
             unknown value 9",
        ),
        (
            Box::new(|m| ruled(m).direction = EnumValue::from(0)),
            "drawing.decision.discovery.passes[0].candidates.ruled_out[0].relations[0].\
             direction: unspecified",
        ),
        (
            Box::new(|m| {
                decision(m).discovery.get_or_insert_default().passes[1].r#pass = EnumValue::from(0)
            }),
            "drawing.decision.discovery.passes[1].pass: unspecified",
        ),
        (
            Box::new(|m| drop(decision(m).work.take())),
            "drawing.decision.work: unset",
        ),
        (
            Box::new(|m| {
                decision(m).work.get_or_insert_default().passes[1].r#pass = EnumValue::from(0)
            }),
            "drawing.decision.work.passes[1].pass: unspecified",
        ),
        (
            Box::new(|m| {
                decision(m).work.get_or_insert_default().passes[0].spent[1].call =
                    EnumValue::from(7)
            }),
            "drawing.decision.work.passes[0].spent[1].call: unknown value 7",
        ),
        (
            Box::new(|m| {
                let work = decision(m).work.get_or_insert_default();
                let solve = work.passes[0].spent[0].clone();
                work.passes[0].spent.push(solve);
            }),
            "drawing.decision.work.passes[0].spent: 'solve' comes twice",
        ),
        (
            // Every message that the decision requires before what any
            // holds: its work's presence before its discovery's passes.
            Box::new(|m| {
                decision(m).discovery.get_or_insert_default().passes[0].r#pass = EnumValue::from(0);
                drop(decision(m).work.take());
            }),
            "drawing.decision.work: unset",
        ),
        (
            // Its discovery before its work.
            Box::new(|m| {
                decision(m).discovery.get_or_insert_default().passes[0].r#pass = EnumValue::from(9);
                decision(m).work.get_or_insert_default().passes[0].r#pass = EnumValue::from(0);
            }),
            "drawing.decision.discovery.passes[0].pass: unknown value 9",
        ),
        (
            Box::new(|m| drop(decision(m).levels.take())),
            "drawing.decision.levels: unset",
        ),
        (
            // Its work's presence before its levels'.
            Box::new(|m| {
                drop(decision(m).levels.take());
                drop(decision(m).work.take());
            }),
            "drawing.decision.work: unset",
        ),
        (
            Box::new(|m| drop(decision(m).bounds.take())),
            "drawing.decision.bounds: unset",
        ),
        (
            // Its levels' presence before its bounds'.
            Box::new(|m| {
                drop(decision(m).bounds.take());
                drop(decision(m).levels.take());
            }),
            "drawing.decision.levels: unset",
        ),
        (
            Box::new(|m| drop(bounds(m).landings[0].bound.take())),
            "drawing.decision.bounds.landings[0].bound: unset",
        ),
        (
            Box::new(|m| {
                bounds(m).landings[0].bound.get_or_insert_default().side = EnumValue::from(0)
            }),
            "drawing.decision.bounds.landings[0].bound: access bound side: unspecified",
        ),
        (
            Box::new(|m| drop(bounds(m).rooms[0].shape.take())),
            "drawing.decision.bounds.rooms[0].shape: unset",
        ),
        (
            Box::new(|m| drop(decision(m).sides[0].side.take())),
            "drawing.decision.sides[0].side: unset",
        ),
        (
            Box::new(|m| {
                decision(m).sides[1].side.get_or_insert_default().relation = EnumValue::from(0)
            }),
            "drawing.decision.sides[1].side.relation: unspecified",
        ),
        (
            Box::new(|m| {
                decision(m).sides[0].side.get_or_insert_default().relation = EnumValue::from(9)
            }),
            "drawing.decision.sides[0].side.relation: unknown value 9",
        ),
        (
            // Its key twice, whatever its relation and whether it is open.
            Box::new(|m| {
                let mut again = decision(m).sides[0].clone();
                again.side.get_or_insert_default().relation = EnumValue::from(1);
                again.open = false;
                decision(m).sides[1] = again;
            }),
            "drawing.decision.sides: ('u', 'm2', 'row.upper', 0) comes twice",
        ),
        (
            // Its bounds before its sides.
            Box::new(|m| {
                drop(decision(m).sides[0].side.take());
                drop(bounds(m).rooms[0].shape.take());
            }),
            "drawing.decision.bounds.rooms[0].shape: unset",
        ),
        (
            // A coordinate of its point twice, whatever its value.
            Box::new(|m| {
                let mut again = decision(m).point[1].clone();
                again.value = 0;
                decision(m).point.push(again);
            }),
            "drawing.decision.point: 'u.x' comes twice",
        ),
    ];
    assert_refused(&written(), drawing_of_message, cases);
}

#[test]
fn the_drawing_request_refuses_a_decision_that_the_lowering_would_misread() {
    let cases: Vec<(Edit<lowering::Drawing>, &str)> = vec![
        (
            Box::new(|m| decision(m).chosen[0].option = -1),
            "drawing.decision.chosen: 'v''s option -1, where its every way has 3",
        ),
        (
            Box::new(|m| decision(m).chosen[0].option = 3),
            "drawing.decision.chosen: 'v''s option 3, where its every way has 3",
        ),
        (
            Box::new(|m| decision(m).chosen[0].option = 1),
            "drawing.decision.chosen: 'v''s option 1, y, a way that its options leave out",
        ),
        (
            Box::new(|m| decision(m).chosen[1].option = 2),
            "drawing.decision.chosen: 'u''s option 2, one cut, a way that its options leave out",
        ),
        (
            Box::new(|m| drop(decision(m).chosen.remove(1))),
            "drawing.decision.chosen: none for choice 'u'",
        ),
        (
            Box::new(|m| {
                let chosen = decision(m).chosen[0].clone();
                decision(m).chosen.push(chosen);
            }),
            "drawing.decision.chosen: 'v' comes twice",
        ),
        (
            Box::new(|m| {
                let choice = decision(m).choices[0].clone();
                decision(m).choices.push(choice);
            }),
            "drawing.decision.choices[2].name: 'v' comes twice",
        ),
        (
            Box::new(|m| decision(m).choices[0].options.clear()),
            "drawing.decision.choices[0].options: none, where a choice has one or more",
        ),
        (
            Box::new(|m| decision(m).choices[0].options[0].ways.clear()),
            "drawing.decision.choices[0].options[0].ways: none, where an option has one",
        ),
        (
            Box::new(|m| decision(m).choices[0].options[1].ways[0].cut = "v2".into()),
            "drawing.decision.choices[0].options[1]: its cuts ['v2'], where the first option's \
             are ['via1']",
        ),
        (
            Box::new(|m| clusters(m).pairs[0].layer = "via3".into()),
            "drawing.decision.clusters.pairs[0].layer: 'via3', of which gaps holds none",
        ),
        (
            Box::new(|m| clusters(m).before[0].layer = "via2".into()),
            "drawing.decision.clusters.before[0].layer: 'via2', of which gaps holds none",
        ),
        (
            Box::new(|m| {
                let found = &mut decision(m).discovery.get_or_insert_default().passes[1];
                found
                    .clusters
                    .get_or_insert_default()
                    .pairs
                    .push(lowering::ClusterPair {
                        layer: "via1".into(),
                        vias: vec!["u".into(), "v".into()],
                        ..Default::default()
                    });
            }),
            "drawing.decision.discovery.passes[1].clusters.pairs[0].layer: 'via1', of which gaps \
             holds none",
        ),
        (
            Box::new(|m| drop(first(m).placed.get_or_insert_default().native_rows.take())),
            "drawing.first.placed.native_rows: unset, where a drawing request's first request \
             places native rows",
        ),
        (
            Box::new(|m| m.native_rows.get_or_insert_default().rows[0].name = "lower".into()),
            "drawing.native_rows.rows: ['lower'], where the first request's are ['upper'], in \
             their order",
        ),
        (
            Box::new(|m| {
                let r = rows(first(m));
                r.frames.push(frame(&["upper"]));
                r.rows[0].frame = "f".into();
            }),
            "drawing.native_rows.frames: [], where the first request's are ['f'], in their order",
        ),
        (
            Box::new(|m| {
                m.native_rows
                    .get_or_insert_default()
                    .owners
                    .push(view::Owner {
                        shape: 3,
                        row: "upper".into(),
                        ..Default::default()
                    })
            }),
            "drawing.native_rows: owners: shape 3 of 0 shapes is none of them",
        ),
        (
            // The decision's offsets name the first request's rows and
            // frames: a row that it doesn't place, and a frame, of none
            // where its rows stand in none, though a row is so named.
            Box::new(|m| {
                decision(m).row_offsets.push(lowering::RowOffset {
                    row: "lower".into(),
                    ..Default::default()
                })
            }),
            "drawing.decision.row_offsets[1].row: 'lower' names no row",
        ),
        (
            Box::new(|m| {
                decision(m).frame_offsets.push(lowering::FrameOffset {
                    frame: "upper".into(),
                    offset: -4000,
                    ..Default::default()
                })
            }),
            "drawing.decision.frame_offsets[0].frame: 'upper' names no frame",
        ),
        (
            Box::new(|m| m.extent.get_or_insert_default().y1 = 1450),
            "drawing.extent: empty rectangle (-0.7, 1.45)-(0.7, 1.45) um",
        ),
    ];
    assert_refused(&written(), drawing_of_message, cases);
}

#[test]
fn drawing_request_conversion_refuses_fields_in_reading_order() {
    let cases: Vec<(Edit<lowering::Drawing>, &str)> = vec![
        (
            // The first request comes first, and the rows before the
            // decision.
            Box::new(|m| drop((decision(m).clusters.take(), first(m).rules.take()))),
            "drawing.first.rules: unset",
        ),
        (
            Box::new(|m| {
                drop(decision(m).clusters.take());
                m.native_rows.get_or_insert_default().rows[0].name = "lower".into();
            }),
            "drawing.native_rows.rows: ['lower'], where the first request's are ['upper'], in \
             their order",
        ),
        (
            // The choices are read before what is chosen of them.
            Box::new(|m| {
                decision(m).chosen.push(lowering::Chosen {
                    choice: "v".into(),
                    ..Default::default()
                });
                decision(m).choices[0].options.clear();
            }),
            "drawing.decision.choices[0].options: none, where a choice has one or more",
        ),
        (
            // The shapes before the extent.
            Box::new(|m| {
                m.extent.get_or_insert_default().y1 = 1450;
                drop(m.shapes[0].rect.take());
            }),
            "drawing.shapes[0].rect: unset",
        ),
        (
            // The decision whole before the names of its offsets, and they
            // before the shapes.
            Box::new(|m| {
                decision(m).row_offsets[0].row = "lower".into();
                decision(m).stated.push("v".into());
            }),
            "drawing.decision.stated: 'v' comes twice",
        ),
        (
            Box::new(|m| {
                decision(m).row_offsets[0].row = "lower".into();
                drop(m.shapes[0].rect.take());
            }),
            "drawing.decision.row_offsets[0].row: 'lower' names no row",
        ),
    ];
    assert_refused(&written(), drawing_of_message, cases);
}

#[test]
fn a_decision_alone_names_its_fields_after_decision() {
    let mut message = written().decision.as_option().expect("a decision").clone();
    drop(message.clusters.take());
    assert_eq!(
        decision_of_message(&message).expect_err("refused"),
        "decision.clusters: unset"
    );
}

#[test]
fn accepted_drawing_edits_preserve_the_fields_their_rules_allow() {
    let cases: Vec<(&str, Edit<lowering::Drawing>)> = vec![
        (
            "stated vias are a set",
            Box::new(|m| decision(m).stated.push("a".into())),
        ),
        ("no statements", Box::new(|m| first(m).stated.clear())),
        (
            "cleared rows",
            Box::new(|m| {
                first(m)
                    .stated
                    .push(statements_rust_proto::ledare::Statement {
                        kind: Some(statements_rust_proto::ledare::statement::Kind::Cleared(
                            Box::new(statements_rust_proto::ledare::Cleared {
                                rows: vec!["upper".into()],
                                ..Default::default()
                            }),
                        )),
                        ..Default::default()
                    })
            }),
        ),
        (
            "discovery without passes",
            Box::new(|m| decision(m).discovery.get_or_insert_default().passes.clear()),
        ),
        (
            "a pair ruled out of no relation",
            Box::new(|m| {
                let found = &mut decision(m).discovery.get_or_insert_default().passes[0];
                found.candidates.get_or_insert_default().ruled_out[0]
                    .relations
                    .clear();
            }),
        ),
        ("no objects", Box::new(|m| drop(first(m).objects.take()))),
        (
            "no extent",
            Box::new(|m| drop(first(m).placed.get_or_insert_default().extent.take())),
        ),
        (
            "an alignment past the frames' rows",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.frames.push(frame(&["upper"]));
                    r.rows[0].frame = "f".into();
                    r.align.get_or_insert_default().align =
                        Some(view::align::Align::Rows(Box::new(view::align::Named {
                            rows: vec!["upper".into(), "gone".into()],
                            ..Default::default()
                        })));
                }
            }),
        ),
        (
            "an alignment and frame gaps with no frames",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.align.get_or_insert_default().align =
                        Some(view::align::Align::Rows(Box::new(view::align::Named {
                            rows: vec!["gone".into()],
                            ..Default::default()
                        })));
                    r.frame_gaps.push(gap(view::gap::Gap::Nm(5)));
                }
            }),
        ),
        (
            "a frame's middle row that names none",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.frames.push(frame(&["upper", "gone", "upper"]));
                    r.rows[0].frame = "f".into();
                }
            }),
        ),
        (
            "a second row, its gap pinned",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.rows.push(row("lower"));
                    r.least.push(0);
                    r.stated.push(gap(view::gap::Gap::Nm(0)));
                }
            }),
        ),
        (
            "two rows of one frame's name with no frames",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.rows[0].frame = "f".into();
                    r.rows.push(view::Row {
                        frame: "f".into(),
                        ..row("lower")
                    });
                    r.least.push(0);
                }
            }),
        ),
        (
            "two rows of two frames' names with no frames",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.rows.push(view::Row {
                        frame: "f".into(),
                        ..row("lower")
                    });
                }
            }),
        ),
        (
            "a chosen option of no choice",
            Box::new(|m| {
                decision(m).chosen.push(lowering::Chosen {
                    choice: "w".into(),
                    option: 9,
                    ..Default::default()
                })
            }),
        ),
        (
            "an option's cuts in another order",
            Box::new(|m| {
                let ways = ["via2", "via1"].map(|cut| lowering::CutWay {
                    cut: cut.into(),
                    way: EnumValue::from(W::X),
                    ..Default::default()
                });
                decision(m).choices[1].options.push(lowering::CutOption {
                    ways: ways.to_vec(),
                    ..Default::default()
                });
            }),
        ),
        (
            "ways that differ at an option's cuts",
            Box::new(|m| decision(m).choices[1].options[0].ways[1].way = EnumValue::from(W::X)),
        ),
        (
            "a pair of one via, of a layer of no gaps",
            Box::new(|m| {
                clusters(m).pairs.push(lowering::ClusterPair {
                    layer: "via9".into(),
                    vias: vec!["u".into()],
                    ..Default::default()
                })
            }),
        ),
        (
            "a via held apart from no holders' cuts, of a layer of no gaps",
            Box::new(|m| {
                clusters(m).before.push(lowering::HeldBefore {
                    via: "u".into(),
                    layer: "via9".into(),
                    ..Default::default()
                })
            }),
        ),
        (
            "a frame's offset, the rows standing in it",
            Box::new(|m| {
                for r in both_rows(m) {
                    r.frames.push(frame(&["upper"]));
                    r.rows[0].frame = "f".into();
                }
                decision(m).frame_offsets.push(lowering::FrameOffset {
                    frame: "f".into(),
                    offset: -4000,
                    ..Default::default()
                });
            }),
        ),
    ];
    for (name, edit) in cases {
        let mut edited = written();
        edit(&mut edited);
        let taken = drawing_of_message(&edited).unwrap_or_else(|why| panic!("{name}: {why}"));
        // Each edit has a field-copy/default rule, rather than a description
        // of the entire drawing. References ignored by a rule still survive.
        match name {
            "stated vias are a set" => assert_eq!(
                taken.decision.stated,
                BTreeSet::from(["a".into(), "v".into()])
            ),
            "no statements" => assert!(taken.first.stated.is_empty()),
            "cleared rows" => {
                assert_eq!(taken.first.stated.len(), 3);
                assert_eq!(
                    taken.first.stated[2],
                    Stated::Cleared(statements::Cleared {
                        rows: vec!["upper".into()]
                    })
                );
            }
            "a pair ruled out of no relation" => {
                let ruled = &taken.decision.discovery.passes[0]
                    .candidates
                    .as_ref()
                    .expect("candidates")
                    .ruled_out[0];
                assert_eq!(ruled.items, ["pa", "pc"]);
                assert!(ruled.relations.is_empty());
            }
            "discovery without passes" => {
                assert!(taken.decision.discovery.passes.is_empty());
                assert_eq!(
                    taken.decision.discovery.groups,
                    [vec!["u".to_string(), "v".to_string()]]
                );
            }
            "a frame's offset, the rows standing in it" => {
                // Each by its own name: the frame's beside the row's.
                let named = |offsets: &Ordered<String, i64>| -> Vec<(String, i64)> {
                    offsets.iter().map(|(k, &v)| (k.clone(), v)).collect()
                };
                assert_eq!(
                    named(&taken.decision.frame_offsets),
                    [("f".to_string(), -4000)]
                );
                assert_eq!(
                    named(&taken.decision.row_offsets),
                    [("upper".to_string(), 1520)]
                );
                // And written back as they were, the frame's below 0.
                let given = edited.decision.as_option().expect("a decision");
                let back = decision_message(&taken.decision);
                assert_eq!(
                    (back.row_offsets, back.frame_offsets),
                    (given.row_offsets.clone(), given.frame_offsets.clone())
                );
            }
            "no objects" => assert!(taken.first.objects.is_none()),
            "no extent" => assert_eq!(taken.first.placed.extent, None),
            "an alignment past the frames' rows" => {
                // Only one aligned name is read for one frame; the tail is kept.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert_eq!(r.frames[0].rows, ["upper"]);
                    assert_eq!(
                        r.align,
                        Some(Align::Named(vec!["upper".into(), "gone".into()]))
                    );
                }
            }
            "an alignment and frame gaps with no frames" => {
                // No frame means neither alignment names nor frame gap count
                // are cross-checked; conversion copies both records.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert!(r.frames.is_empty());
                    assert_eq!(r.align, Some(Align::Named(vec!["gone".into()])));
                    assert_eq!(r.frame_gaps, [Gap::Pinned(5)]);
                }
            }
            "a frame's middle row that names none" => {
                // Frame bounds read first/last, and preserve the middle name.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert_eq!(r.frames[0].rows, ["upper", "gone", "upper"]);
                    assert_eq!(r.rows[0].frame, "f");
                }
            }
            "a second row, its gap pinned" => {
                // Two rows require one least/stated gap in each placement.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert_eq!(
                        r.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
                        ["upper", "lower"]
                    );
                    assert_eq!(r.least, [0]);
                    assert_eq!(r.stated, [Gap::Pinned(0)]);
                    assert_eq!(r.rows[1].envelope, Rect::new(0, 0, 10, 10));
                }
            }
            "two rows of one frame's name with no frames" => {
                // Rows of one frame, though it names none, read as one stack:
                // their one gap pairs them (`adjacent`), as it pairs rows of
                // none (''), so `least` holds it, and the name is kept. A
                // check that refused any frame but '' where none stand would
                // refuse what the lowering reads as it reads ''.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert!(r.frames.is_empty());
                    assert_eq!(
                        r.rows.iter().map(|r| r.frame.as_str()).collect::<Vec<_>>(),
                        ["f", "f"]
                    );
                    assert_eq!(r.adjacent(), [(0, 1)]);
                    assert_eq!(r.least, [0]);
                }
            }
            "two rows of two frames' names with no frames" => {
                // Rows of none ('') above f, though no frame stands: their
                // gaps pair neighbours of one frame, none, which `least`,
                // empty, lists. The decoding takes them, as a drawing that
                // moves no row draws them; where the solve moves them as one
                // stack, its span refuses them (row_places.rs's `span_held`).
                // A decoding that refused rows of two frames where none
                // stand would refuse them here.
                for r in [
                    taken.first.placed.native_rows.as_ref().expect("rows"),
                    &taken.native_rows,
                ] {
                    assert!(r.frames.is_empty());
                    assert_eq!(
                        r.rows.iter().map(|r| r.frame.as_str()).collect::<Vec<_>>(),
                        ["", "f"]
                    );
                    assert!(r.adjacent().is_empty());
                    assert!(r.least.is_empty());
                }
            }
            "a chosen option of no choice" => {
                // Only choices present in choices require a matching option.
                assert_eq!(
                    taken
                        .decision
                        .chosen
                        .iter()
                        .map(|(n, v)| (n.as_str(), *v))
                        .collect::<Vec<_>>(),
                    [("v", 2), ("u", 1), ("w", 9)]
                );
                assert_eq!(taken.decision.choices.len(), 2);
            }
            "an option's cuts in another order" => {
                // Cut membership is checked as a set; option order is copied.
                assert_eq!(
                    taken.decision.choices[1].options,
                    [
                        vec![("via1".into(), Way::Y), ("via2".into(), Way::Y)],
                        vec![("via2".into(), Way::X), ("via1".into(), Way::X)]
                    ]
                );
            }
            "ways that differ at an option's cuts" => {
                assert_eq!(
                    taken.decision.choices[1].options,
                    [vec![("via1".into(), Way::Y), ("via2".into(), Way::X)]]
                );
            }
            "a pair of one via, of a layer of no gaps" => {
                // A singleton pair requires no pairwise gap, but is retained.
                let pair = ("via9".into(), BTreeSet::from(["u".into()]));
                assert!(taken.decision.clusters.pairs.contains(&pair));
                assert_eq!(taken.decision.clusters.pairs.len(), 2);
                assert!(taken.decision.clusters.gaps.get("via9").is_none());
            }
            "a via held apart from no holders' cuts, of a layer of no gaps" => {
                // No holders means no required gap for this layer.
                let before = taken
                    .decision
                    .clusters
                    .before
                    .get(&("u".into(), "via9".into()))
                    .expect("copied");
                assert!(before.holders.is_empty());
                assert!(!before.crowded);
                assert_eq!(taken.decision.clusters.before.len(), 2);
                assert!(taken.decision.clusters.gaps.get("via9").is_none());
            }
            _ => panic!("every edit needs its field assertion: {name}"),
        }
        // All these edits leave the drawing geometry and both chosen options.
        assert_eq!(taken.shapes[0].rect, Rect::new(-100, 1700, 100, 2000));
        assert_eq!(taken.decision.chosen.get("v"), Some(&2));
        assert_eq!(taken.decision.chosen.get("u"), Some(&1));
    }
    // None and empty told apart.
    let mut empty = written();
    first(&mut empty)
        .objects
        .get_or_insert_default()
        .objects
        .clear();
    let taken = drawing_of_message(&empty).expect("empty objects");
    assert!(taken.first.objects.is_some_and(|o| o.is_empty()));
    let mut none = written();
    drop(first(&mut none).objects.take());
    assert!(
        drawing_of_message(&none)
            .expect("no objects")
            .first
            .objects
            .is_none()
    );
}

#[test]
fn the_written_first_request_gives_its_every_value() {
    let r = request_of_message(&request()).expect("the written request");
    assert_eq!(r.rules.name, "toy");
    assert_eq!(
        (r.circuit.name.as_str(), r.circuit.module.name.as_str()),
        ("pair", "pair")
    );
    let stated: Vec<String> = r.stated.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        stated,
        ["shield(\"a\", by=\"vss\")", "two_cuts(at=\"v\", along='x')"]
    );
    let p = &r.placed;
    let shapes: Vec<String> = p.shapes.iter().map(shape_repr).collect();
    assert_eq!(
        shapes,
        [
            format!("{SHAPE}, source=1, relaxed_strip=False)"),
            format!("{SHAPE}, source=2, relaxed_strip=True)"),
            "Shape(layer='nwell', rect=Rect(x0=-700, y0=50, x1=700, y1=950), net='', source=0, \
             relaxed_strip=False)"
                .to_string(),
        ]
    );
    assert_eq!(p.extent, Some(Rect::new(-700, 50, 700, 950)));
    assert_eq!(p.abutting, BTreeSet::from([Edge::Top, Edge::Left]));
    assert_eq!(p.matched_terminals.len(), 2);
    assert!(
        p.matched_terminals
            .contains(&Shape::new("m1", Rect::new(200, 300, 400, 600), "b"))
    );
    assert!(p.frozen);
    let rows = p.native_rows.as_ref().expect("native rows");
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(
        (rows.rows[0].name.as_str(), rows.rows[0].offset),
        ("upper", 120)
    );
    assert_eq!(rows.rows[0].envelope, Rect::new(-500, 100, 500, 900));
    assert_eq!(r.graph.nodes.len(), 4);
    let pins: Vec<(&str, Rect)> = r.pins.iter().map(|(n, s)| (n.as_str(), s.rect)).collect();
    assert_eq!(
        pins,
        [
            ("pa", Rect::new(-1200, -800, -800, 1200)),
            ("pb", Rect::new(800, -800, 1200, 1200))
        ]
    );
    let objects = r.objects.as_ref().expect("objects");
    let names: Vec<&str> = objects.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["row.upper", "R1.a"]);
    let bound = objects.get(&"row.upper".to_string()).expect("the bound");
    assert_eq!(
        (bound.row.as_str(), bound.role),
        ("upper", Some(Role::Bound))
    );
    let r1 = objects.get(&"R1.a".to_string()).expect("R1.a");
    assert_eq!(
        (r1.layers.clone(), r1.role, r1.net.as_str()),
        (vec!["m1".to_string()], None, "x")
    );
    assert_eq!(r1.spaces.get(&"m1".to_string()), Some(&230));
    assert!(r.widen);
    assert_eq!(r.completion, Rule::Reversed);
}

#[test]
fn the_written_drawing_request_gives_its_every_value() {
    let d = drawing_of_message(&written()).expect("the written drawing");
    let c = &d.decision;
    let chosen: Vec<(&str, i64)> = c.chosen.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(chosen, [("v", 2), ("u", 1)]);
    let rows: Vec<(&str, i64)> = c
        .row_offsets
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(rows, [("upper", 1520)]);
    assert!(c.frame_offsets.is_empty());
    assert_eq!(
        (c.gaps.clone(), c.apart.clone()),
        (vec![1400, 0], vec![800])
    );
    assert_eq!(c.orders.len(), 1);
    assert_eq!(c.orders[0].label, "order.w");
    let names =
        |items: &[&str]| -> BTreeSet<String> { items.iter().map(|s| s.to_string()).collect() };
    let pair = ("via1".to_string(), names(&["u", "v"]));
    assert_eq!(c.clusters.pairs, BTreeSet::from([pair]));
    assert_eq!(c.clusters.gaps.get(&"via1".to_string()), Some(&(360, 405)));
    assert_eq!(
        c.clusters.tight,
        BTreeSet::from([("u".to_string(), "via1".to_string())])
    );
    let before = c
        .clusters
        .before
        .get(&("v".to_string(), "via1".to_string()))
        .expect("held before");
    assert_eq!(before.holders, names(&["existing geometry", "row.upper"]));
    assert!(before.crowded);
    let owners: Vec<&str> = c.crossings.iter().map(|x| x.owner.as_str()).collect();
    assert_eq!(owners, ["a", "b"]);
    let band = &c.crossings.first().expect("a crossing").band;
    assert_eq!(
        (band.row.as_str(), band.y0, band.y1, band.frame.as_str()),
        ("$row.upper", 0, 280, "$zero")
    );
    let (v, u) = (&c.choices[0], &c.choices[1]);
    assert_eq!(
        v.options,
        [
            vec![("via1".to_string(), Way::X)],
            vec![("via1".to_string(), Way::One)]
        ]
    );
    assert_eq!(
        (v.axis.as_deref(), v.line.as_deref(), v.free.as_str()),
        (Some("x"), None, "v")
    );
    assert_eq!(v.left_out, BTreeSet::from([Way::Y]));
    assert_eq!(u.members, [("u".to_string(), names(&["via1", "via2"]))]);
    assert_eq!((u.axis.as_deref(), u.line.as_deref()), (None, Some("y")));
    assert_eq!(u.left_out, BTreeSet::from([Way::X, Way::One]));
    let targets: Vec<(&str, usize)> = c
        .targets
        .iter()
        .map(|(k, v)| (k.as_str(), v.len()))
        .collect();
    assert_eq!(targets, [("v", 1), ("u", 0)]);
    assert_eq!(c.stated, names(&["v"]));
    let discovery = &c.discovery;
    assert_eq!(discovery.groups, [vec!["u".to_string(), "v".to_string()]]);
    // Each pass's clusters, set or not, and how many orders its candidates
    // force and how many relations each of their pairs holds.
    type Counted = (bool, Option<(usize, Vec<usize>)>);
    let passes: Vec<Counted> = discovery
        .passes
        .iter()
        .map(|f| {
            let candidates = f
                .candidates
                .as_ref()
                .map(|c| (c.forced.len(), c.pairs.iter().map(Vec::len).collect()));
            (f.clusters.is_some(), candidates)
        })
        .collect();
    assert_eq!(
        passes,
        [
            (false, Some((1, vec![2]))),
            (true, Some((0, vec![]))),
            (false, None)
        ]
    );
    let found = discovery.passes[1].clusters.as_ref().expect("clusters");
    assert_eq!(found.gaps.get(&"via2".to_string()), Some(&(400, 450)));
    // The first pass's pair ruled out, pa left of pc, without the rows
    // that rule it out, which the proof finds of a pair that it lacks.
    let ruled = &discovery.passes[0]
        .candidates
        .as_ref()
        .expect("candidates")
        .ruled_out;
    let [ruled] = &ruled[..] else {
        panic!("one pair ruled out: {ruled:?}");
    };
    assert_eq!(ruled.items, ["pa", "pc"]);
    let [relation] = &ruled.relations[..] else {
        panic!("one relation: {:?}", ruled.relations);
    };
    assert_eq!(
        (relation.items.clone(), relation.own),
        (vec!["pa".to_string(), "pc".to_string()], true)
    );
    // Each pass by the pass that found it, as written.
    let passes: Vec<Pass> = discovery.passes.iter().map(|f| f.pass).collect();
    assert_eq!(passes, [Pass::SingleCut, Pass::Decide, Pass::Draw]);
    // The work as written, each value its own, so that two read in each
    // other's places show.
    let solve = |calls, units| Spent {
        call: Call::Solve,
        calls,
        units,
    };
    assert_eq!(
        c.work,
        Work {
            passes: vec![
                PassWork {
                    pass: Pass::SingleCut,
                    spent: vec![
                        solve(2, 0.5),
                        Spent {
                            call: Call::Minimum,
                            calls: 3,
                            units: 0.25,
                        },
                    ],
                    units: 0.75,
                },
                PassWork {
                    pass: Pass::Decide,
                    spent: vec![
                        Spent {
                            call: Call::Anchored,
                            calls: 1,
                            units: 0.125,
                        },
                        Spent {
                            call: Call::Narrow,
                            calls: 1,
                            units: 2.0,
                        },
                    ],
                    units: 2.125,
                },
            ],
            units: 2.875,
        }
    );
    // The decide pass's levels, each its own value.
    assert_eq!(
        c.levels,
        DecidedLevels {
            wire_length: 12345,
            bounded_edges: -678,
        }
    );
    // Its point, each coordinate by its variable's name, in its order.
    let point: Vec<(&str, i64)> = c.point.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    assert_eq!(point, [("$top", 2600), ("u.x", -150), ("u.y", 1800)]);
    // The bounds that it read, each its own value.
    let generated = |layer: &str, rect: Rect, net: &str| Shape {
        source: 1,
        ..Shape::new(layer, rect, net)
    };
    assert_eq!(
        c.bounds,
        DecidedBounds {
            landings: vec![LandingBound {
                bound: AccessBound {
                    access: "pa.access".into(),
                    obstacle: generated("m1", Rect::new(-100, 900, 100, 1000), "vss"),
                    side: BoundSide::Below,
                    limit: 640,
                },
                row: "$row.upper".into(),
                row_offset: 1500,
                frame: "$frame.left".into(),
                frame_offset: -250,
            }],
            rooms: vec![(
                "v".into(),
                generated("m2", Rect::new(-200, -150, 400, 150), "a")
            )],
        }
    );
    assert_eq!(d.native_rows.rows[0].offset, 1520);
    assert_eq!(d.shapes.len(), 1);
    assert_eq!(
        (d.shapes[0].rect, d.shapes[0].source),
        (Rect::new(-100, 1700, 100, 2000), 1)
    );
    assert_eq!(d.extent, Some(Rect::new(-700, 1450, 700, 2350)));
    assert_eq!(d.first.completion, Rule::Reversed);
}

#[test]
fn the_written_rows_give_their_every_value() {
    // With a passive row's bound beyond its neighbour, which the written
    // rows, read by the passes' tests that solve them, don't hold.
    let mut written = written_rows();
    written.beyond.push(view::Apart {
        lower: "cc".into(),
        upper: "upper".into(),
        least: 2000,
        reason: "the plates' space".into(),
        ..Default::default()
    });
    let r = rows_messages::rows_of_message(&written).expect("the written rows");
    let names: Vec<(&str, &str, i64)> = r
        .rows
        .iter()
        .map(|w| (w.name.as_str(), w.frame.as_str(), w.offset))
        .collect();
    assert_eq!(names, [("upper", "left", 120), ("cc", "right", -40)]);
    let upper = &r.rows[0];
    let rail = upper.rail.as_ref().expect("a rail");
    assert_eq!(
        (rail.name.as_str(), rail.kind, rail.up),
        ("upper.rail", Kind::Rail, None)
    );
    let contacts: Vec<(Kind, Option<bool>, bool)> = upper
        .contacts
        .iter()
        .map(|c| (c.kind, c.up, c.matched))
        .collect();
    assert_eq!(
        contacts,
        [
            (Kind::Sd, Some(true), true),
            (Kind::Gate, Some(false), false)
        ]
    );
    assert_eq!(
        (r.rows[1].contacts[0].kind, r.rows[1].clearance),
        (Kind::Terminal, 1200)
    );
    let frames: Vec<(&str, i64, usize)> = r
        .frames
        .iter()
        .map(|f| (f.name.as_str(), f.offset, f.shapes.len()))
        .collect();
    assert_eq!(frames, [("left", -4000, 1), ("right", 2500, 1)]);
    let pins: Vec<&str> = r.pins.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(pins, ["upper.a.sd.0", "upper.rail"]);
    let roles: Vec<Option<Role>> = r.objects.iter().map(|(_, o)| o.role).collect();
    assert_eq!(
        roles,
        [
            Some(Role::Bound),
            Some(Role::Rail),
            Some(Role::Metal),
            Some(Role::Support),
            None,
            Some(Role::Bound)
        ]
    );
    // Of no layer, only the bound that says so.
    let no_layers: Vec<&str> = r
        .objects
        .iter()
        .filter(|(_, o)| o.no_layers)
        .map(|(n, o)| {
            assert!(o.layers.is_empty() && o.spaces.is_empty());
            n.as_str()
        })
        .collect();
    assert_eq!(no_layers, ["row.open"]);
    let spaces: Vec<(&str, i64)> = r
        .objects
        .get(&"row.upper".to_string())
        .expect("the bound")
        .spaces
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(spaces, [("m4", 1200), ("m3", 0)]);
    assert_eq!(r.anchors.len(), 2);
    // The owners keyed by the rows' shapes, each with its source.
    let owners: Vec<(i32, &str)> = r
        .owners
        .iter()
        .map(|(s, row)| (s.source, row.as_str()))
        .collect();
    assert_eq!(owners, [(2, "upper"), (1, "cc")]);
    let edges: Vec<&Edges> = r.edges.iter().map(|(_, e)| e).collect();
    assert_eq!(
        edges,
        [&(("cc".to_string(), -60), ("upper".to_string(), 830))]
    );
    assert_eq!(
        r.reaches,
        [Reach {
            lower: "cc".into(),
            upper: "upper".into(),
            most: 15000,
            reason: "held".into()
        }]
    );
    let steps: Vec<(i64, usize)> = r.stepped[0]
        .steps
        .iter()
        .map(|s| (s.limit, s.apart.len()))
        .collect();
    assert_eq!(steps, [(15000, 0), (20000, 1)]);
    assert_eq!(r.least, [340, 0]);
    assert_eq!(
        r.beyond,
        [Apart {
            lower: "cc".into(),
            upper: "upper".into(),
            least: 2000,
            reason: "the plates' space".into()
        }]
    );
    assert_eq!(
        r.stated,
        [Gap::AtLeast(0), Gap::Pinned(500), Gap::AtLeast(250)]
    );
    assert_eq!(r.frame_gaps, [Gap::Pinned(0)]);
    assert_eq!(
        r.align,
        Some(Align::Named(vec!["upper".into(), "cc".into()]))
    );
    let sources: Vec<i32> = r.shapes.iter().map(|s| s.source).collect();
    assert_eq!(sources, [1, 0, 2]);
    // The placed block's records, carried as written.
    let [group] = r.matched_groups.as_slice() else {
        panic!("one group: {:?}", r.matched_groups);
    };
    assert_eq!(
        (
            group.group.as_str(),
            group.members.as_slice(),
            group.no_unrelated_conductors,
            group.equal_metal_coverage
        ),
        (
            "XC/M1+M2",
            &["XC/M1".to_string(), "XC/M2".to_string()][..],
            true,
            false
        )
    );
    // A member: its path, its nets, its cell, its row and its channels.
    type Held<'a> = (&'a str, &'a [String], &'a str, &'a str, &'a [Rect]);
    let held: Vec<Held<'_>> = group
        .held
        .iter()
        .map(|m| {
            (
                m.member.as_str(),
                m.nets.as_slice(),
                m.instance.as_str(),
                m.row.as_str(),
                m.channels.as_slice(),
            )
        })
        .collect();
    let nets = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<String>>();
    let (m1, m2) = (
        nets(&["XC/tail", "a", "vss"]),
        nets(&["XC/tail", "b", "vss"]),
    );
    assert_eq!(
        held,
        [
            (
                "XC/M1",
                m1.as_slice(),
                "XC",
                "upper",
                &[
                    Rect::new(-300, 300, -150, 800),
                    Rect::new(150, 300, 300, 800)
                ][..]
            ),
            (
                "XC/M2",
                m2.as_slice(),
                "XC",
                "upper",
                &[Rect::new(-300, 1000, -150, 1500)][..]
            ),
        ]
    );
    let channels: Vec<(&str, &str, &[Rect])> = r
        .placed_channels
        .iter()
        .map(|c| (c.instance.as_str(), c.row.as_str(), c.channels.as_slice()))
        .collect();
    assert_eq!(
        channels,
        [(
            "XC",
            "upper",
            &[
                Rect::new(-450, 300, -400, 800),
                Rect::new(-300, 300, -150, 800),
                Rect::new(150, 300, 300, 800),
                Rect::new(-300, 1000, -150, 1500)
            ][..]
        )]
    );
}

fn conflict(m: &mut lowering::RoomRequest) -> &mut lowering::Conflict {
    m.conflict.get_or_insert_default()
}

fn factors(m: &mut lowering::RoomRequest) -> &mut Vec<String> {
    &mut conflict(m).factors.get_or_insert_default().factors
}

#[test]
fn the_rooms_request_refuses_what_its_records_cant_hold() {
    let mut cases: Vec<(Edit<lowering::RoomRequest>, String)> = vec![
        (
            Box::new(|m| drop(m.request.take())),
            "room.request: unset".into(),
        ),
        (
            Box::new(|m| drop(m.conflict.take())),
            "room.conflict: unset".into(),
        ),
        (
            Box::new(|m| drop(m.request.get_or_insert_default().rules.take())),
            "room.request.rules: unset".into(),
        ),
        (
            Box::new(|m| m.orders[0].direction = EnumValue::from(0)),
            "room.orders[0].direction: unspecified".into(),
        ),
        (
            Box::new(|m| drop(m.crossings[0].band.take())),
            "room.crossings[0].band: unset".into(),
        ),
        (
            Box::new(|m| {
                let crossing = m.crossings[0].clone();
                m.crossings.push(crossing);
            }),
            "room.crossings: Crossing(owner='a', layer='m3', band=Band(statement='matched M1 \
             M2', row='$row.upper', y0=0, y1=280, frame='$zero')) comes twice"
                .into(),
        ),
        (
            Box::new(|m| drop(factors(m).remove(1))),
            "room.conflict.factors: 1 for 2 rows, one each".into(),
        ),
        (
            Box::new(|m| factors(m).push("1".into())),
            "room.conflict.factors: 3 for 2 rows, one each".into(),
        ),
        (
            Box::new(|m| conflict(m).rows[0].axes[0] = EnumValue::from(2)),
            "room.conflict.rows[0].axes: ['x', ''], but its terms give ['y', '']".into(),
        ),
        (
            Box::new(|m| {
                conflict(m).rows[0].axes.remove(1);
            }),
            "room.conflict.rows[0].axes: ['y'], but its terms give ['y', '']".into(),
        ),
        (
            Box::new(|m| conflict(m).rows[1].edges[2] = EnumValue::from(3)),
            "room.conflict.rows[1].edges: ['', '', 'bottom'], but its terms give ['', '', \
             'top']"
                .into(),
        ),
        (
            Box::new(|m| conflict(m).rows[0].axes[1] = EnumValue::from(0)),
            "room.conflict.rows[0].axes[1]: unspecified".into(),
        ),
        (
            Box::new(|m| conflict(m).rows[1].edges[0] = EnumValue::from(9)),
            "room.conflict.rows[1].edges[0]: unknown value 9".into(),
        ),
        (
            // The request comes before the conflict.
            Box::new(|m| {
                factors(m)[0] = "x".into();
                drop(m.request.get_or_insert_default().graph.take());
            }),
            "room.request.graph: unset".into(),
        ),
        (
            // The rows come before the factors, and a row's axes before its
            // edges.
            Box::new(|m| {
                factors(m)[0] = "x".into();
                conflict(m).rows[1].edges[0] = EnumValue::from(9);
                conflict(m).rows[1].axes[0] = EnumValue::from(9);
            }),
            "room.conflict.rows[1].axes[0]: unknown value 9".into(),
        ),
        (
            // The conflict comes before the orders.
            Box::new(|m| {
                m.orders[0].direction = EnumValue::from(0);
                factors(m)[0] = "x".into();
            }),
            "room.conflict.factors.factors[0]: 'x', not an integer in decimal".into(),
        ),
    ];
    // Past the digits that Python's `int()` and `str()` take by default.
    cases.push((
        Box::new(|m| factors(m)[1] = "1".repeat(4301)),
        "room.conflict.factors.factors[1]: an integer of 4301 digits, past the 4300 that a \
         factor may have"
            .into(),
    ));
    cases.push((
        Box::new(|m| factors(m)[1] = format!("-{}", "9".repeat(4301))),
        "room.conflict.factors.factors[1]: an integer of 4301 digits, past the 4300 that a \
         factor may have"
            .into(),
    ));
    // A factor as `str` writes an integer, and no other way.
    for text in ["1.5", "+3", "", "01", " 4", "-0", "1_000", "\u{663}"] {
        cases.push((
            Box::new(move |m| factors(m)[1] = text.into()),
            format!(
                "room.conflict.factors.factors[1]: {}, not an integer in decimal",
                quoted(text)
            ),
        ));
    }
    let message = written_room_request();
    for (i, (edit, words)) in cases.into_iter().enumerate() {
        let mut edited = message.clone();
        edit(&mut edited);
        match room_request_of_message(&edited) {
            Ok(_) => panic!("case {i} accepted instead of refused: {words}"),
            Err(refused) => assert_eq!(refused, words, "case {i}"),
        }
    }
    // A conflict alone names its fields after "conflict".
    let mut alone = message.conflict.as_option().expect("a conflict").clone();
    alone.factors.get_or_insert_default().factors[0] = "1e3".into();
    assert_eq!(
        conflict_of_message(&alone).expect_err("refused"),
        "conflict.factors.factors[0]: '1e3', not an integer in decimal"
    );
}

#[test]
fn the_rooms_request_takes_and_gives_its_every_value() {
    let r = room_request_of_message(&written_room_request()).expect("the written request");
    assert_eq!(r.request.circuit.name, "rows");
    let rows = r.request.placed.native_rows.as_ref().expect("rows");
    assert_eq!(rows.rows.len(), 2);
    let c = &r.conflict;
    assert_eq!(c.rows.len(), 2);
    assert_eq!(
        c.rows[0].terms,
        [("w.y".to_string(), 1), ("$row.upper".to_string(), -1)]
    );
    assert_eq!((c.rows[0].lower, c.rows[0].upper), (0, None));
    assert_eq!((c.rows[1].lower, c.rows[1].upper), (5, Some(9)));
    assert_eq!(
        (c.rows[1].names.clone(), c.rows[1].source.as_str()),
        (vec!["w".to_string()], "c")
    );
    assert_eq!(c.factors, Some(vec![BigInt::from(1), BigInt::from(1)]));
    assert_eq!((c.grid, c.of, c.off_grid, c.chooses), (5, 10, false, false));
    assert_eq!(r.orders.len(), 1);
    assert_eq!(r.orders[0].name, "completed");
    assert_eq!(r.crossings.len(), 1);
    // What the way back takes: no factors, factors past 64 bits, a count
    // below 0, which the lowering only writes, and a conflict of no rows.
    let taken = |edit: &dyn Fn(&mut lowering::RoomRequest)| {
        let mut message = written_room_request();
        edit(&mut message);
        room_request_of_message(&message).expect("taken").conflict
    };
    assert_eq!(taken(&|m| drop(conflict(m).factors.take())).factors, None);
    let big = taken(&|m| {
        *factors(m) = vec![
            "18446744073709551616".into(),
            format!("-{}", "9".repeat(30)),
        ]
    });
    let nines: BigInt = "9".repeat(30).parse().expect("digits");
    assert_eq!(big.factors, Some(vec![BigInt::from(1u128 << 64), -nines]));
    assert_eq!(
        taken(&|m| *factors(m) = vec!["0".into(), "-1".into()]).factors,
        Some(vec![BigInt::from(0), BigInt::from(-1)])
    );
    assert_eq!(taken(&|m| conflict(m).of = -3).of, -3);
    let most = taken(&|m| *factors(m) = vec!["1".repeat(4300), format!("-{}", "9".repeat(4300))]);
    let ones: BigInt = "1".repeat(4300).parse().expect("digits");
    let nines: BigInt = "9".repeat(4300).parse().expect("digits");
    assert_eq!(most.factors, Some(vec![ones, -nines]));
    let none = taken(&|m| {
        conflict(m).rows.clear();
        factors(m).clear();
    });
    assert_eq!((none.rows.len(), none.factors), (0, Some(Vec::new())));
}

#[test]
fn the_room_refuses_after_its_conflict_what_the_conflict_refuses() {
    let cases: Vec<(Edit<lowering::Room>, &str)> = vec![
        (
            Box::new(|m| {
                m.conflict
                    .get_or_insert_default()
                    .factors
                    .get_or_insert_default()
                    .factors[0] = "x".into()
            }),
            "room.conflict.factors.factors[0]: 'x', not an integer in decimal",
        ),
        (
            Box::new(|m| m.conflict.get_or_insert_default().rows[1].edges[1] = EnumValue::from(1)),
            "room.conflict.rows[1].edges: ['', ''], but its terms give ['', 'top']",
        ),
    ];
    assert_refused(&written_room(), room_of_message, cases);
}

#[test]
fn the_room_gives_its_every_value_and_whether_it_widens() {
    let r = room_of_message(&written_room()).expect("the written room");
    let gaps = r.gaps.as_ref().expect("gaps");
    assert_eq!(
        gaps,
        &[
            RowGap {
                upper: "upper".into(),
                lower: "lower".into(),
                placed: 160,
                least: 475,
                free: false,
                frame: String::new(),
            },
            RowGap {
                upper: "a".into(),
                lower: "b".into(),
                placed: 0,
                least: 5,
                free: true,
                frame: "f".into(),
            },
        ]
    );
    assert_eq!(r.of, "The room of the frames");
    let c = r.conflict.as_ref().expect("a conflict");
    assert_eq!(c.factors, Some(vec![BigInt::from(7), BigInt::from(-2)]));
    assert_eq!(c.stopped, "the metric solve's budget ran out");
    assert_eq!((c.of, c.off_grid, c.chooses), (12, true, true));
    assert_eq!(c.rows[1].unit, "cuts");
    assert_eq!(
        r.frames,
        [FrameGap {
            left: "left".into(),
            right: "right".into(),
            placed: 100,
            least: 300,
            free: true,
        }]
    );
    assert!(r.framed);
    let names = ["p.y", "q.y"].map(String::from).to_vec();
    assert_eq!(r.undetermined, Some(Undetermined { names: Some(names) }));
    // A gap wider than placed that the layout pins: it widens no gap alone.
    assert!(!r.widens());
    let taken = |edit: &dyn Fn(&mut lowering::Room)| {
        let mut message = written_room();
        edit(&mut message);
        room_of_message(&message).expect("taken")
    };
    let free = taken(&|m| m.gaps.get_or_insert_default().gaps[0].free = true);
    assert!(free.widens());
    assert_eq!(taken(&|m| drop(m.gaps.take())).gaps, None);
    assert_eq!(
        taken(&|m| m.gaps.get_or_insert_default().gaps.clear()).gaps,
        Some(Vec::new())
    );
    assert_eq!(taken(&|m| drop(m.conflict.take())).conflict, None);
    let boxed = taken(&|m| drop(m.undetermined.get_or_insert_default().unanchored.take()));
    assert_eq!(boxed.undetermined, Some(Undetermined { names: None }));
    assert_eq!(taken(&|m| drop(m.undetermined.take())).undetermined, None);
}

#[test]
fn what_a_drawing_drew_refuses_what_its_records_cant_hold() {
    use statements_rust_proto::ledare::{Cleared, Statement, statement};
    let ordered = || written_drawn().orders_found[0].clone();
    let cleared = Statement {
        kind: Some(statement::Kind::Cleared(Box::new(Cleared {
            rows: vec!["r".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let cases: Vec<(Edit<lowering::Drawn>, &str)> = vec![
        (
            Box::new(|m| drop(m.discovery.take())),
            "drawn.discovery: unset",
        ),
        (
            Box::new(|m| drop(m.objective.take())),
            "drawn.objective: unset",
        ),
        (Box::new(|m| drop(m.work.take())), "drawn.work: unset"),
        (
            // The messages that it requires in their order: the discovery,
            // the objective, the work.
            Box::new(|m| {
                drop(m.work.take());
                drop(m.objective.take());
            }),
            "drawn.objective: unset",
        ),
        (
            Box::new(|m| {
                drop(m.work.take());
                drop(m.discovery.take());
            }),
            "drawn.discovery: unset",
        ),
        (
            Box::new(|m| m.discovery.get_or_insert_default().passes[0].r#pass = EnumValue::from(0)),
            "drawn.discovery.passes[0].pass: unspecified",
        ),
        (
            Box::new(|m| m.work.get_or_insert_default().passes[1].r#pass = EnumValue::from(5)),
            "drawn.work.passes[1].pass: unknown value 5",
        ),
        (
            Box::new(|m| {
                m.work.get_or_insert_default().passes[0].spent[0].call = EnumValue::from(0)
            }),
            "drawn.work.passes[0].spent[0].call: unspecified",
        ),
        (
            Box::new(move |m| m.kept.push(ordered())),
            "drawn.kept[3]: Ordered, not a spacing, a width or a statement of the same metal",
        ),
        (
            Box::new(|m| m.kept[1] = Default::default()),
            "drawn.kept[1]: statement: its kind is unset",
        ),
        (
            // Every kept statement decoded before any is read for its kind.
            Box::new(move |m| {
                m.kept[0] = ordered();
                m.kept[2] = Default::default();
            }),
            "drawn.kept[2]: statement: its kind is unset",
        ),
        (
            // The kept statements come before every field but the
            // presence of the messages that it requires.
            Box::new(move |m| {
                drop(m.shapes[0].shape.take());
                m.kept[0] = ordered();
            }),
            "drawn.kept[0]: Ordered, not a spacing, a width or a statement of the same metal",
        ),
        (
            Box::new(|m| drop(m.shapes[0].shape.take())),
            "drawn.shapes[0].shape: unset",
        ),
        (
            Box::new(|m| m.shapes[0].shape.get_or_insert_default().source = EnumValue::from(9)),
            "drawn.shapes[0].shape.source: unknown value 9",
        ),
        (
            Box::new(|m| drop(m.access_bounds[0].obstacle.take())),
            "drawn.access_bounds[0]: access bound obstacle: unset",
        ),
        (
            Box::new(|m| {
                drop(
                    m.access_bounds[0]
                        .obstacle
                        .get_or_insert_default()
                        .rect
                        .take(),
                )
            }),
            "drawn.access_bounds[0]: access bound obstacle.rect: unset",
        ),
        (
            // Its rectangle comes before its source, unlike a shape's.
            Box::new(|m| {
                let obstacle = m.access_bounds[0].obstacle.get_or_insert_default();
                obstacle.source = EnumValue::from(7);
                obstacle.rect.get_or_insert_default().x1 = 0;
            }),
            "drawn.access_bounds[0]: access bound obstacle.rect: empty rectangle (0, 0)-(0, \
             0.1) um",
        ),
        (
            Box::new(|m| {
                m.access_bounds[0].obstacle.get_or_insert_default().source = EnumValue::from(7)
            }),
            "drawn.access_bounds[0]: access bound obstacle.source: unknown value 7",
        ),
        (
            Box::new(|m| m.access_bounds[0].side = EnumValue::from(0)),
            "drawn.access_bounds[0]: access bound side: unspecified",
        ),
        (
            Box::new(|m| m.orders[0].direction = EnumValue::from(0)),
            "drawn.orders[0].direction: unspecified",
        ),
        (
            Box::new(|m| drop(m.pins[0].shape.take())),
            "drawn.pins[0].shape: unset",
        ),
        (
            // Its side comes before its shape.
            Box::new(|m| {
                drop(m.to_edges[1].shape.take());
                m.to_edges[1].side = EnumValue::from(9);
            }),
            "drawn.to_edges[1].side: unknown value 9",
        ),
        (
            Box::new(|m| drop(m.to_edges[0].shape.take())),
            "drawn.to_edges[0].shape: unset",
        ),
        (
            Box::new(|m| m.meeting[0].side = EnumValue::from(0)),
            "drawn.meeting[0].side: unspecified",
        ),
        (
            Box::new(|m| {
                let spaced = m.kept[0].clone();
                m.orders_found.push(spaced);
            }),
            "drawn.orders_found[1]: Spaced, not an order",
        ),
        (
            Box::new(move |m| m.orders_found.push(cleared.clone())),
            "drawn.orders_found[1]: Cleared, not an order",
        ),
        (
            Box::new(|m| m.orders_found[0] = Default::default()),
            "drawn.orders_found[0]: statement: its kind is unset",
        ),
        (
            Box::new(|m| m.vias_found.push("u".into())),
            "drawn.vias_found: 'u' comes twice",
        ),
        (
            Box::new(|m| drop(m.named_cuts[0].cut.take())),
            "drawn.named_cuts[0].cut: unset",
        ),
        (
            Box::new(|m| {
                m.named_cuts[0]
                    .cut
                    .get_or_insert_default()
                    .rect
                    .get_or_insert_default()
                    .y1 = 10
            }),
            "drawn.named_cuts[0].cut.rect: empty rectangle (0.01, 0.01)-(0.06, 0.01) um",
        ),
        (
            Box::new(|m| {
                let found = &mut m.discovery.get_or_insert_default().passes[0];
                found
                    .clusters
                    .get_or_insert_default()
                    .pairs
                    .push(lowering::ClusterPair {
                        layer: "via9".into(),
                        vias: vec!["u".into(), "v".into()],
                        ..Default::default()
                    });
            }),
            "drawn.discovery.passes[0].clusters.pairs[0].layer: 'via9', of which gaps holds none",
        ),
        (Box::new(|m| drop(m.choices.take())), "drawn.choices: unset"),
        (
            // The messages that it requires in their order: the work, the
            // choices.
            Box::new(|m| {
                drop(m.choices.take());
                drop(m.work.take());
            }),
            "drawn.work: unset",
        ),
        (
            // Its choices after its work.
            Box::new(|m| {
                choices(m).rooms[0].way = EnumValue::from(0);
                m.work.get_or_insert_default().passes[1].r#pass = EnumValue::from(5);
            }),
            "drawn.work.passes[1].pass: unknown value 5",
        ),
        (
            Box::new(|m| choices(m).rooms[0].way = EnumValue::from(0)),
            "drawn.choices.rooms[0].way: unspecified",
        ),
        (
            Box::new(|m| choices(m).rooms[1].mode = EnumValue::from(7)),
            "drawn.choices.rooms[1].mode: unknown value 7",
        ),
        (
            Box::new(|m| choices(m).rooms[2].mode = EnumValue::from(0)),
            "drawn.choices.rooms[2].mode: unspecified",
        ),
        (
            Box::new(|m| choices(m).rooms[0].vias[0].cuts.push("via1".into())),
            "drawn.choices.rooms[0].vias[0].cuts: 'via1' comes twice",
        ),
        (
            Box::new(|m| choices(m).rooms[2].choice = "u".into()),
            "drawn.choices.rooms: 'u' comes twice",
        ),
        (
            // A room is read before its name keys it.
            Box::new(|m| {
                let room = &mut choices(m).rooms[2];
                room.choice = "u".into();
                room.way = EnumValue::from(9);
            }),
            "drawn.choices.rooms[2].way: unknown value 9",
        ),
        (
            Box::new(|m| drop(choices(m).orders[0].order.take())),
            "drawn.choices.orders[0].order: unset",
        ),
        (
            Box::new(|m| {
                choices(m).orders[1].order.get_or_insert_default().relation = EnumValue::from(0)
            }),
            "drawn.choices.orders[1].order: statement.ordered.relation: unspecified",
        ),
        (
            Box::new(|m| choices(m).sides[0].relation = EnumValue::from(0)),
            "drawn.choices.sides[0].relation: unspecified",
        ),
        (
            Box::new(|m| choices(m).sides[1].relation = EnumValue::from(9)),
            "drawn.choices.sides[1].relation: unknown value 9",
        ),
        (
            // Two sides of one via, layer and item, which key a side.
            Box::new(|m| {
                let found = choices(m);
                let first = found.sides[0].clone();
                found.sides[1] = first;
                found.sides[1].relation = EnumValue::from(1);
            }),
            "drawn.choices.sides: ('u', 'm2', 's', None) comes twice",
        ),
        (
            // A side is read before its key keys it.
            Box::new(|m| {
                let found = choices(m);
                let first = found.sides[0].clone();
                found.sides[1] = first;
                found.sides[1].relation = EnumValue::from(9);
            }),
            "drawn.choices.sides[1].relation: unknown value 9",
        ),
        (
            Box::new(|m| drop(choices(m).gaps[0].stated.take())),
            "drawn.choices.gaps[0].stated: unset",
        ),
        (
            Box::new(|m| choices(m).gaps[1].stated = MessageField::some(Default::default())),
            "drawn.choices.gaps[1].stated: a gap is neither nm nor at_least",
        ),
        (
            Box::new(|m| {
                choices(m).frame_gaps[0].stated =
                    MessageField::some(gap(view::gap::Gap::AtLeast(-1)))
            }),
            "drawn.choices.frame_gaps[0].stated: at_least(-1): a gap is nonnegative integer \
             nanometres",
        ),
        (
            Box::new(|m| drop(choices(m).frame_gaps[1].stated.take())),
            "drawn.choices.frame_gaps[1].stated: unset",
        ),
        (
            // The rooms, then the orders, then the gaps, then the frames'.
            Box::new(|m| {
                let found = choices(m);
                drop(found.frame_gaps[0].stated.take());
                drop(found.gaps[0].stated.take());
                drop(found.orders[0].order.take());
                found.rooms[1].way = EnumValue::from(0);
            }),
            "drawn.choices.rooms[1].way: unspecified",
        ),
        (
            Box::new(|m| {
                let found = choices(m);
                drop(found.frame_gaps[0].stated.take());
                drop(found.gaps[0].stated.take());
                found.sides[0].relation = EnumValue::from(0);
                drop(found.orders[0].order.take());
            }),
            "drawn.choices.orders[0].order: unset",
        ),
        (
            // The sides after the orders, before the gaps.
            Box::new(|m| {
                let found = choices(m);
                drop(found.frame_gaps[0].stated.take());
                drop(found.gaps[0].stated.take());
                found.sides[0].relation = EnumValue::from(0);
            }),
            "drawn.choices.sides[0].relation: unspecified",
        ),
        (
            Box::new(|m| {
                let found = choices(m);
                drop(found.frame_gaps[0].stated.take());
                drop(found.gaps[0].stated.take());
            }),
            "drawn.choices.gaps[0].stated: unset",
        ),
    ];
    assert_refused(&written_drawn(), drawn_of_message, cases);
}

/// The written drawing's choices' values.
fn choices(m: &mut lowering::Drawn) -> &mut lowering::Choices {
    m.choices.get_or_insert_default()
}

#[test]
fn a_statement_found_that_is_no_order_is_named_by_its_class() {
    // Each relaxation by its own Python class, as `type(s).__name__` names it.
    use cell_rust_proto::ledare::RelaxationStatement;
    use statements_rust_proto::ledare::{Statement, statement::Kind as S};
    let relaxation = || {
        Box::new(RelaxationStatement {
            why: "as drawn".into(),
            ..Default::default()
        })
    };
    for (kind, class) in [
        (S::AllowMinSpace(relaxation()), "AllowMinSpace"),
        (S::NoWidening(relaxation()), "NoWidening"),
        (S::NoEndPads(relaxation()), "NoEndPads"),
    ] {
        let mut message = written_drawn();
        message.orders_found.push(Statement {
            kind: Some(kind),
            ..Default::default()
        });
        assert_eq!(
            drawn_of_message(&message).expect_err("refused"),
            format!("drawn.orders_found[1]: {class}, not an order")
        );
    }
}

#[test]
fn what_a_drawing_drew_gives_its_every_value() {
    let d = drawn_of_message(&written_drawn()).expect("the written result");
    assert_eq!(
        d.points,
        [("p".to_string(), 0, 5), ("q".to_string(), -10, 20)]
    );
    let m2 = Shape {
        source: 1,
        ..Shape::new("m2", Rect::new(0, 0, 100, 100), "x")
    };
    assert_eq!(d.shapes, [("w".to_string(), m2.clone())]);
    assert_eq!(d.shapes[0].1.source, 1);
    assert_eq!(d.constraints, 12);
    assert_eq!(
        d.runs,
        [("w".to_string(), vec!["w".to_string(), "w2".to_string()])]
    );
    assert_eq!(
        d.access_bounds,
        [AccessBound {
            access: "a".into(),
            obstacle: m2.clone(),
            side: BoundSide::Below,
            limit: 300,
        }]
    );
    // A bound above, as the message may hold either side.
    let mut above = written_drawn();
    above.access_bounds[0].side =
        EnumValue::from(graph_rust_proto::ledare::routing::access_bound::Side::ABOVE);
    let taken = drawn_of_message(&above).expect("a bound above");
    assert_eq!(taken.access_bounds[0].side, BoundSide::Above);
    // And beside a wide window, left or right of its obstacle, each way.
    for (side, read) in [
        (
            graph_rust_proto::ledare::routing::access_bound::Side::LEFT,
            BoundSide::Left,
        ),
        (
            graph_rust_proto::ledare::routing::access_bound::Side::RIGHT,
            BoundSide::Right,
        ),
    ] {
        let mut beside = written_drawn();
        beside.access_bounds[0].side = EnumValue::from(side);
        let taken = drawn_of_message(&beside).expect("a bound beside");
        assert_eq!(taken.access_bounds[0].side, read);
        assert_eq!(
            drawn_message(&taken).access_bounds[0].side,
            beside.access_bounds[0].side
        );
    }
    assert_eq!(d.orders[0].name, "completed: p left of q");
    assert_eq!(d.pins, [("x".to_string(), m2.clone())]);
    let edges: Vec<(&str, Edge)> = d
        .to_edges
        .iter()
        .map(|(g, e, _)| (g.as_str(), *e))
        .collect();
    assert_eq!(edges, [("w", Edge::Top), ("w2", Edge::Left)]);
    assert_eq!(d.meeting, [(Edge::Bottom, m2.clone(), true)]);
    let mut unexported_drawn = written_drawn();
    unexported_drawn.meeting[0].unexported = true;
    let unexported_taken = drawn_of_message(&unexported_drawn).expect("an unexported meeting");
    assert_eq!(unexported_taken.meeting, [(Edge::Bottom, m2, false)]);
    assert!(drawn_message(&unexported_taken).meeting[0].unexported);
    let kept: Vec<String> = d
        .kept
        .iter()
        .map(|k| match k {
            Kept::Spaced(s) => s.to_string(),
            Kept::Widened(w) => w.to_string(),
            Kept::SameMetal(m) => m.to_string(),
        })
        .collect();
    assert_eq!(
        kept,
        [
            "spacing(\"x\", \"y\", times=2)",
            "min_width(\"x\", 400, layers=\"m2\")",
            "same_metal(\"x\", \"y\", coverage=\"equal\")",
        ]
    );
    assert_eq!(d.cuts_kept[0].0, "v");
    assert_eq!(d.orders_found[0].to_string(), "order('q', 'p', 'above')");
    assert_eq!(
        d.vias_found,
        BTreeSet::from(["u".to_string(), "v".to_string()])
    );
    assert_eq!(d.named_cuts[0].via, "v");
    assert_eq!(d.named_cuts[0].cut.rect, Rect::new(10, 10, 60, 60));
    assert_eq!(d.discovery.groups, [vec!["u".to_string(), "v".to_string()]]);
    let found = d.discovery.passes[0].clusters.as_ref().expect("clusters");
    assert_eq!(found.gaps.get(&"via1".to_string()), Some(&(360, 405)));
    assert_eq!(d.discovery.passes[0].pass, Pass::Decide);
    // Each level its own value, so that two read in each other's places
    // show.
    assert_eq!(
        d.objective,
        Objective {
            connections_by_one_cut: 1,
            line_ends: 2,
            box_height: Some(3000),
            box_width: Some(4000),
            wire_length: 5000,
            bounded_edges: -600,
            choices_not_preferred: 7,
            rows_between: vec![1500, 400],
        }
    );
    // Its decide pass's levels, each its own value, and none where the
    // message leaves them unset, as a drawing whose decide pass drew.
    assert_eq!(
        d.decided,
        Some(DecidedLevels {
            wire_length: 5060,
            bounded_edges: -610,
        })
    );
    let mut undecided = written_drawn();
    drop(undecided.decided.take());
    let taken = drawn_of_message(&undecided).expect("a drawing whose decide pass drew");
    assert_eq!(taken.decided, None);
    // Its decide pass's point of each node, by name, each its own value.
    assert_eq!(
        d.decided_points,
        [("u".to_string(), -150, 1800), ("v".to_string(), 250, 1850)]
    );
    assert_eq!(
        d.work,
        Work {
            passes: vec![
                PassWork {
                    pass: Pass::Draw,
                    spent: vec![Spent {
                        call: Call::Solve,
                        calls: 1,
                        units: 1.5,
                    }],
                    units: 1.5,
                },
                PassWork {
                    pass: Pass::Room,
                    spent: Vec::new(),
                    units: 0.0,
                },
            ],
            units: 1.5,
        }
    );
    // A box's side left unset is None, apart from one of 0.
    let mut boxless = written_drawn();
    let objective = boxless.objective.get_or_insert_default();
    objective.box_height = Some(0);
    objective.box_width = None;
    let taken = drawn_of_message(&boxless).expect("a drawing of a flat box");
    assert_eq!(
        (taken.objective.box_height, taken.objective.box_width),
        (Some(0), None)
    );
    // Each choice's value as written: a room of each way and each mode,
    // its vias in their order, each with its net and its cuts, and the
    // group without statements, its own or another, and v's alone given
    // by a statement; an order open and one stated; gaps between rows and
    // between frames, each of a pinned and of an open statement.
    let room = |choice: &str, vias: &[(&str, &str, &[&str])], way, mode, free: &str| RoomTaken {
        choice: choice.into(),
        vias: vias
            .iter()
            .map(|(via, net, cuts)| RoomVia {
                via: (*via).into(),
                net: (*net).into(),
                cuts: cuts.iter().map(|c| (*c).into()).collect(),
            })
            .collect(),
        way,
        mode,
        free: free.into(),
        stated: choice == "v",
    };
    let ordered = |first: &str, second: &str, relation, layers: &[&str]| statements::Ordered {
        first: first.into(),
        second: second.into(),
        relation,
        layers: layers.iter().map(|l| (*l).into()).collect(),
    };
    let between = |upper: &str, lower: &str, frame: &str, nm, stated| GapTaken {
        upper: upper.into(),
        lower: lower.into(),
        frame: frame.into(),
        nm,
        stated,
    };
    let across = |left: &str, right: &str, nm, stated| FrameGapTaken {
        left: left.into(),
        right: right.into(),
        nm,
        stated,
    };
    assert_eq!(
        d.choices,
        Choices {
            rooms: vec![
                room(
                    "u",
                    &[("u", "x", &["via1", "via2"]), ("w", "y", &["via1"])],
                    Way::X,
                    RoomMode::Auto,
                    "u"
                ),
                room(
                    "v",
                    &[("v", "x", &["via1"])],
                    Way::One,
                    RoomMode::Stated,
                    "u"
                ),
                room("t", &[("t", "y", &["via2"])], Way::Y, RoomMode::Auto, "t"),
            ],
            orders: vec![
                OrderTaken {
                    order: ordered("p", "q", statements::Relation::LeftOf, &["m2"]),
                    open: true,
                    stated: false,
                },
                OrderTaken {
                    order: ordered("q", "p", statements::Relation::Above, &[]),
                    open: false,
                    stated: true,
                },
            ],
            sides: vec![
                SideTaken {
                    via: "u".into(),
                    layer: "m2".into(),
                    other: "s".into(),
                    relation: statements::Relation::RightOf,
                    shape: None,
                },
                SideTaken {
                    via: "w".into(),
                    layer: "via1".into(),
                    other: "existing geometry".into(),
                    relation: statements::Relation::Below,
                    shape: Some(1),
                },
            ],
            gaps: vec![
                between("a", "b", "f", 300, Gap::AtLeast(200)),
                between("c", "d", "g", 500, Gap::Pinned(500)),
            ],
            frame_gaps: vec![
                across("f", "g", 900, Gap::AtLeast(0)),
                across("g", "h", 1200, Gap::Pinned(1200)),
            ],
            sites: Vec::new(),
        }
    );
    // What the way back takes of the choices: names that aren't keys, a
    // gap's or a via's in two rooms, twice, an order twice, and none.
    let mut twice = written_drawn();
    let found = choices(&mut twice);
    found.gaps[1].upper = "a".into();
    found.gaps[1].lower = "b".into();
    let shared = found.rooms[1].vias[0].clone();
    found.rooms[0].vias.push(shared);
    let order = found.orders[0].clone();
    found.orders.push(order);
    // Two sides that differ in their layer alone, in their item alone, or
    // in their shape alone, are two keys.
    let first = found.sides[0].clone();
    found.sides.push(lowering::SideTaken {
        layer: "m3".into(),
        ..first.clone()
    });
    found.sides.push(lowering::SideTaken {
        other: "t".into(),
        ..first.clone()
    });
    found.sides.push(lowering::SideTaken {
        shape: Some(0),
        ..first
    });
    let taken = drawn_of_message(&twice).expect("names that key nothing");
    assert_eq!(taken.choices.sides.len(), 5);
    assert_eq!(
        (
            taken.choices.gaps[1].upper.as_str(),
            taken.choices.orders.len()
        ),
        ("a", 3)
    );
    let mut none = written_drawn();
    *choices(&mut none) = Default::default();
    let taken = drawn_of_message(&none).expect("no choice");
    assert_eq!(taken.choices, Choices::default());
    // What the way back takes: nothing drawn, an empty discovery.
    let mut empty = written_drawn();
    for field in [&mut empty.kept, &mut empty.orders_found] {
        field.clear();
    }
    empty.points.clear();
    empty.shapes.clear();
    empty.named_cuts.clear();
    empty.vias_found.clear();
    *empty.discovery.get_or_insert_default() = Default::default();
    let taken = drawn_of_message(&empty).expect("taken");
    assert!(taken.kept.is_empty() && taken.discovery.passes.is_empty());
}

use lowering::__buffa::oneof::failure::Failure as F;
use lowering::__buffa::oneof::unproven::Lacking as K;
use lowering::conflict_row::Axis;

/// The least length in nm whose um no float holds
/// (`conflicts::past_float`).
fn past_float_nm() -> BigInt {
    BigInt::from(1000) * ((BigInt::from(1) << 1024) - (BigInt::from(1) << 970))
}

fn constraint(m: &mut lowering::Failure) -> &mut lowering::ConstraintFailure {
    match &mut m.failure {
        Some(F::Conflict(c)) => c,
        _ => panic!("the written failure's conflict"),
    }
}

fn failed_conflict(m: &mut lowering::Failure) -> &mut lowering::Conflict {
    constraint(m).conflict.get_or_insert_default()
}

/// The written failure, the variable of `row`'s `term` `name`, with no
/// axis, as a choice's binary's name gives.
fn variable(row: usize, term: usize, name: &str) -> Edit<lowering::Failure> {
    let name = name.to_string();
    Box::new(move |m| {
        let r = &mut failed_conflict(m).rows[row];
        r.terms[term].variable = name.clone();
        r.axes[term] = EnumValue::from(Axis::AXIS_NONE);
    })
}

/// A conflict, its text saying its excess (neither stopped, choosing nor
/// off the grid), on a grid of 1 nm, its factors' excess `excess`.
fn past_float(c: &mut lowering::Conflict, excess: &BigInt) {
    c.stopped.clear();
    c.chooses = false;
    c.off_grid = false;
    c.grid = 1;
    c.rows[0].lower = 1;
    c.rows[0].upper = Some(1);
    let factors = &mut c.factors.get_or_insert_default().factors;
    factors[0] = excess.to_string();
    for f in factors.iter_mut().skip(1) {
        *f = "0".into();
    }
}

/// The written failure's conflict of 33 rows, copies of its first after
/// it, without factors, `row`'s first variable `name`, its narrowing
/// stopped unless not `stopped`.
fn many(row: usize, name: &str, stopped: bool) -> Edit<lowering::Failure> {
    let rename = variable(row, 0, name);
    Box::new(move |m| {
        let c = failed_conflict(m);
        if stopped {
            c.stopped = "the metric solve's budget ran out".into();
        }
        drop(c.factors.take());
        let first = c.rows[0].clone();
        c.rows.extend(std::iter::repeat_n(first, 30));
        rename(m);
    })
}

fn unanchored_message(points: &[(&str, Axis)]) -> lowering::Unanchored {
    lowering::Unanchored {
        names: vec!["a.x".into(), "b.y".into()],
        points: points
            .iter()
            .map(|&(point, axis)| lowering::Point {
                point: point.into(),
                axis: EnumValue::from(axis),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn unseparated_message() -> lowering::Unseparated {
    lowering::Unseparated {
        first: "h".into(),
        first_layer: "m1".into(),
        first_net: "n".into(),
        second: "g".into(),
        second_layer: "m2".into(),
        second_net: "k".into(),
        by: EnumValue::from(lowering::unseparated::By::SPACING),
        gap: 300,
        statement: "spaced(h, g)".into(),
        one_net: true,
        ..Default::default()
    }
}

/// An unproven pair h and g ruled out, the h left of g, by one row,
/// g.x - h.x >= 1 grid step.
fn ruled_out_message() -> lowering::RuledOut {
    use lowering::conflict_row::{Axis, Edge};
    lowering::RuledOut {
        items: vec!["h".into(), "g".into()],
        relations: vec![lowering::Ruled {
            order: MessageField::some(graph_rust_proto::ledare::routing::SpatialOrder {
                direction: EnumValue::from(
                    graph_rust_proto::ledare::routing::spatial_order::Direction::LEFT_TO_RIGHT,
                ),
                items: vec!["h".into(), "g".into()],
                ..Default::default()
            }),
            conflict: MessageField::some(lowering::Conflict {
                rows: vec![lowering::ConflictRow {
                    terms: vec![
                        lowering::Term {
                            variable: "g.x".into(),
                            coefficient: 1,
                            ..Default::default()
                        },
                        lowering::Term {
                            variable: "h.x".into(),
                            coefficient: -1,
                            ..Default::default()
                        },
                    ],
                    lower: 1,
                    reason: "h left of g".into(),
                    axes: vec![EnumValue::from(Axis::X); 2],
                    edges: vec![EnumValue::from(Edge::EDGE_NONE); 2],
                    ..Default::default()
                }],
                grid: 5,
                factors: MessageField::some(lowering::Factors {
                    factors: vec!["1".into()],
                    ..Default::default()
                }),
                of: 1,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A failure of an unseparated pair, ruled out as `ruled_out_message` is
/// edited by `edit`.
fn ruled_unproven(edit: impl Fn(&mut lowering::Ruled)) -> F {
    let mut ruled = ruled_out_message();
    edit(&mut ruled.relations[0]);
    F::Unproven(Box::new(lowering::Unproven {
        lacking: Some(K::Unseparated(Box::new(unseparated_message()))),
        ruled_out: MessageField::some(ruled),
        ..Default::default()
    }))
}

#[test]
fn a_failure_refuses_what_its_records_cant_hold() {
    let unproven = |lacking: K| {
        F::Unproven(Box::new(lowering::Unproven {
            lacking: Some(lacking),
            ..Default::default()
        }))
    };
    let cases: Vec<(Edit<lowering::Failure>, &str)> = vec![
        (
            Box::new(|m| m.failure = None),
            "failure: its failure is unset",
        ),
        (
            Box::new(|m| constraint(m).held = Some(EnumValue::from(0))),
            "failure.conflict.held: unspecified",
        ),
        (
            Box::new(|m| constraint(m).held = Some(EnumValue::from(9))),
            "failure.conflict.held: unknown value 9",
        ),
        (
            // The held kind before the conflict, the conflict before the
            // lead.
            Box::new(|m| {
                constraint(m).held = Some(EnumValue::from(0));
                failed_conflict(m).factors.get_or_insert_default().factors[0] = "x".into();
            }),
            "failure.conflict.held: unspecified",
        ),
        (
            Box::new(|m| {
                failed_conflict(m).factors.get_or_insert_default().factors[0] = "x".into();
                constraint(m).lead = EnumValue::from(0);
            }),
            "failure.conflict.conflict.factors.factors[0]: 'x', not an integer in decimal",
        ),
        (
            Box::new(|m| {
                drop(constraint(m).conflict.take());
                constraint(m).lead = EnumValue::from(0);
            }),
            "failure.conflict: neither held nor conflict is set",
        ),
        (
            Box::new(|m| constraint(m).lead = EnumValue::from(0)),
            "failure.conflict.lead: unspecified",
        ),
        (
            Box::new(|m| constraint(m).lead = EnumValue::from(7)),
            "failure.conflict.lead: unknown value 7",
        ),
        (
            // The orders before the crossings.
            Box::new(|m| {
                constraint(m).orders[0].direction = EnumValue::from(0);
                constraint(m).crossings.get_or_insert_default().crossings[0]
                    .band
                    .take();
            }),
            "failure.conflict.orders[0].direction: unspecified",
        ),
        (
            Box::new(|m| {
                drop(
                    constraint(m).crossings.get_or_insert_default().crossings[0]
                        .band
                        .take(),
                )
            }),
            "failure.conflict.crossings.crossings[0].band: unset",
        ),
        (
            Box::new(|m| {
                let mut u = unanchored_message(&[("a", Axis::X), ("b", Axis::Y)]);
                u.points[0].axis = EnumValue::from(0);
                m.failure = Some(F::Unanchored(Box::new(u)));
            }),
            "failure.unanchored.points[0].axis: unspecified",
        ),
        (
            Box::new(|m| {
                let u = unanchored_message(&[("a", Axis::X), ("b", Axis::X)]);
                m.failure = Some(F::Unanchored(Box::new(u)));
            }),
            "failure.unanchored.points: [('a', 'x'), ('b', 'x')], but its names give \
             [('a', 'x'), ('b', 'y')]",
        ),
        (
            Box::new(|m| {
                let u = unanchored_message(&[("a", Axis::X)]);
                m.failure = Some(F::Unanchored(Box::new(u)));
            }),
            "failure.unanchored.points: [('a', 'x')], but its names give \
             [('a', 'x'), ('b', 'y')]",
        ),
        (
            Box::new(|m| {
                m.failure = Some(F::Unproven(Box::default()));
            }),
            "failure.unproven: its lacking (corner, unfilled or unseparated) is unset",
        ),
        (
            Box::new(move |m| {
                m.failure = Some(unproven(K::Corner(Box::default())));
            }),
            "failure.unproven.corner.kind: unspecified",
        ),
        (
            Box::new(move |m| {
                let mut x = unseparated_message();
                x.by = EnumValue::from(7);
                m.failure = Some(unproven(K::Unseparated(Box::new(x))));
            }),
            "failure.unproven.unseparated.by: unknown value 7",
        ),
        (
            Box::new(|m| m.failure = Some(ruled_unproven(|r| drop(r.order.take())))),
            "failure.unproven.ruled_out.relations[0].order: unset",
        ),
        (
            Box::new(|m| {
                m.failure = Some(ruled_unproven(|r| {
                    r.order.get_or_insert_default().direction = EnumValue::from(7)
                }))
            }),
            "failure.unproven.ruled_out.relations[0].order.direction: unknown value 7",
        ),
        (
            Box::new(|m| m.failure = Some(ruled_unproven(|r| drop(r.conflict.take())))),
            "failure.unproven.ruled_out.relations[0].conflict: unset",
        ),
        (
            // Its text says each relation's rows, which read a choice's
            // binary's option.
            Box::new(|m| {
                m.failure = Some(ruled_unproven(|r| {
                    let row = &mut r.conflict.get_or_insert_default().rows[0];
                    row.terms[0].variable = "$choice.v.x".into();
                    row.axes[0] = EnumValue::from(lowering::conflict_row::Axis::AXIS_NONE);
                }))
            }),
            "failure.unproven.ruled_out.relations[0].conflict.rows[0].terms[0].variable: \
             '$choice.v.x', a choice's binary without its option's number, which the error's \
             text reads",
        ),
        (
            Box::new(|m| m.failure = Some(F::Refused(Box::default()))),
            "failure.refused.kind: unspecified",
        ),
        (
            Box::new(|m| {
                m.failure = Some(F::Refused(Box::new(lowering::Refused {
                    kind: EnumValue::from(4),
                    ..Default::default()
                })))
            }),
            "failure.refused.kind: unknown value 4",
        ),
        (
            Box::new(|m| m.failure = Some(F::Invalid(Box::default()))),
            "failure.invalid.kind: unspecified",
        ),
        (
            Box::new(|m| {
                m.failure = Some(F::Invalid(Box::new(lowering::Invalid {
                    kind: EnumValue::from(3),
                    ..Default::default()
                })))
            }),
            "failure.invalid.kind: unknown value 3",
        ),
    ];
    assert_refused(&written_failure(), error_of_message, cases);
}

#[test]
fn a_failure_refuses_a_conflict_whose_text_cant_be_written() {
    let choice = "a choice's binary without its option's number, which the error's text reads";
    let excess = "failure.conflict.conflict.factors: they add up to an excess past a float's \
                  range in um, in which the error's text says it";
    let rows = "failure.conflict.conflict.rows";
    let unnumbered = |row: usize, term: usize, name: &str| -> (Edit<lowering::Failure>, String) {
        (
            variable(row, term, name),
            format!(
                "{rows}[{row}].terms[{term}].variable: {}, {choice}",
                quoted(name)
            ),
        )
    };
    let mut cases: Vec<(Edit<lowering::Failure>, String)> = vec![
        (
            Box::new(|m| past_float(failed_conflict(m), &past_float_nm())),
            excess.into(),
        ),
        (
            Box::new(|m| past_float(failed_conflict(m), &-past_float_nm())),
            excess.into(),
        ),
        // Of a row of a choice's binaries alone, its first and its last; of
        // a row of an option, the one; each without digits, of others than
        // ASCII digits, which `int()` would read but the lowering never
        // writes, of more than 4300, leading zeros among them, or of 4300
        // nines, whose number from 1 has more.
        unnumbered(0, 0, "$choice.v.x"),
        unnumbered(0, 1, "$choice.v."),
        unnumbered(0, 0, "$choice.v"),
        unnumbered(0, 0, "$choice.v.\u{661}"),
        unnumbered(1, 2, "$choice.v.+1"),
        unnumbered(1, 2, "$choice.v. 1"),
        unnumbered(1, 2, "$choice.v.1_0"),
        unnumbered(0, 0, &format!("$choice.v.{}", "0".repeat(4301))),
        unnumbered(1, 2, &format!("$choice.v.{}", "9".repeat(4300))),
        (
            // The lead before the text.
            Box::new(|m| {
                variable(0, 0, "$choice.v.x")(m);
                constraint(m).lead = EnumValue::from(0);
            }),
            "failure.conflict.lead: unspecified".into(),
        ),
        (
            // The excess, which the head says, before the rows.
            Box::new(|m| {
                variable(0, 0, "$choice.v.x")(m);
                past_float(failed_conflict(m), &past_float_nm());
            }),
            excess.into(),
        ),
        (
            // The first row before the second, and of a row its first
            // binary before its last.
            Box::new(|m| {
                variable(1, 2, "$choice.v.x")(m);
                variable(0, 1, "$choice.w")(m);
                variable(0, 0, "$choice.v")(m);
            }),
            format!("{rows}[0].terms[0].variable: '$choice.v', {choice}"),
        ),
        (
            // The text before the orders.
            Box::new(|m| {
                variable(0, 0, "$choice.v.x")(m);
                constraint(m).orders[0].direction = EnumValue::from(0);
            }),
            format!("{rows}[0].terms[0].variable: '$choice.v.x', {choice}"),
        ),
        // Of the 30 rows that a stopped narrowing's text shows, and of every
        // one where it didn't stop.
        (
            many(29, "$choice.v.x", true),
            format!("{rows}[29].terms[0].variable: '$choice.v.x', {choice}"),
        ),
        (
            many(32, "$choice.v.x", false),
            format!("{rows}[32].terms[0].variable: '$choice.v.x', {choice}"),
        ),
    ];
    let written = written_failure();
    for (i, (edit, words)) in cases.drain(..).enumerate() {
        let mut edited = written.clone();
        edit(&mut edited);
        assert_eq!(error_of_message(&edited).err(), Some(words), "case {i}");
    }
}

#[test]
fn accepted_conflicts_preserve_option_names_factors_excess_and_text_flags() {
    // Four rules: held failures skip conflict text; stopped text omits rows
    // after SHOWN; mixed rows with several choices do not number them; read
    // option suffixes allow leading zeros and at most 4300 ASCII digits.
    // Excess is checked against the float boundary only when text says it.
    let cases: Vec<(&str, Edit<lowering::Failure>)> = vec![
        (
            "held, its conflict's text unread",
            Box::new(|m| {
                constraint(m).held =
                    Some(EnumValue::from(lowering::constraint_failure::Held::UNHELD));
                variable(0, 0, "$choice.v.x")(m);
                past_float(failed_conflict(m), &past_float_nm());
            }),
        ),
        // Stopped text shows rows 0..30; row 30's suffix is not read.
        ("past the shown rows", many(30, "$choice.v.x", true)),
        (
            // Two choices mixed with p.x match neither text-numbering form.
            "among other variables",
            Box::new(|m| {
                variable(1, 2, "$choice.v.x")(m);
                variable(1, 1, "$choice.w.x")(m);
            }),
        ),
        // Option suffixes are ASCII digits, not canonical factor decimals.
        ("leading zeros", variable(0, 0, "$choice.v.007")),
        (
            // 10^4299-1 becomes 10^4299 when numbered from one: 4300 digits.
            "4299 nines",
            variable(1, 2, &format!("$choice.v.{}", "9".repeat(4299))),
        ),
        (
            // The last binary of an all-choice row is numbered too.
            "4299 nines last",
            variable(0, 1, &format!("$choice.v.{}", "9".repeat(4299))),
        ),
        (
            // All 4300 characters are legal; their option value is zero.
            "4300 zeros",
            variable(0, 0, &format!("$choice.v.{}", "0".repeat(4300))),
        ),
        (
            // A leading zero stays in the variable; the one-based number fits.
            "a zero and 4299 nines",
            variable(1, 2, &format!("$choice.v.0{}", "9".repeat(4299))),
        ),
        (
            // 10^4299+1 still has 4300 digits, unlike 4300 nines plus one.
            "a one and 4299 zeros",
            variable(0, 1, &format!("$choice.v.1{}", "0".repeat(4299))),
        ),
        (
            // The positive length is strictly below the first float overflow.
            "one nm short",
            Box::new(|m| past_float(failed_conflict(m), &(past_float_nm() - 1))),
        ),
        (
            // Text checks magnitude, so the negative boundary is symmetric.
            "one nm short below 0",
            Box::new(|m| past_float(failed_conflict(m), &(1 - past_float_nm()))),
        ),
        (
            // Stopped text reports why narrowing stopped, not its excess.
            "stopped",
            Box::new(|m| {
                past_float(failed_conflict(m), &past_float_nm());
                failed_conflict(m).stopped = "stopped".into();
            }),
        ),
        (
            // A choice conflict does not express an excess as a length.
            "choosing",
            Box::new(|m| {
                past_float(failed_conflict(m), &past_float_nm());
                failed_conflict(m).chooses = true;
            }),
        ),
        (
            // A grid conflict has no length-valued excess in its text.
            "off the grid",
            Box::new(|m| {
                past_float(failed_conflict(m), &past_float_nm());
                failed_conflict(m).off_grid = true;
            }),
        ),
        (
            // No certificate means no factors and an excess of zero.
            "without factors",
            Box::new(|m| {
                past_float(failed_conflict(m), &past_float_nm());
                drop(failed_conflict(m).factors.take());
            }),
        ),
    ];
    for (what, edit) in cases {
        let mut edited = written_failure();
        edit(&mut edited);
        let Failure::Constraint(taken) =
            error_of_message(&edited).unwrap_or_else(|why| panic!("{what}: {why}"))
        else {
            panic!("a constraint failure");
        };
        let given = failed_conflict(&mut edited);
        let c = taken
            .conflict
            .as_ref()
            .expect("the explicit conflict survives");
        // Variables are copied strings. In particular, 007 stays 007; the
        // decimal suffix is validated for text, not used to rename a variable.
        assert_eq!(c.rows.len(), given.rows.len(), "{what}");
        for (row, input) in c.rows.iter().zip(&given.rows) {
            assert_eq!(
                row.terms,
                input
                    .terms
                    .iter()
                    .map(|t| (t.variable.clone(), t.coefficient))
                    .collect::<Vec<_>>(),
                "{what}"
            );
            assert_eq!((row.lower, row.upper), (input.lower, input.upper), "{what}");
            assert_eq!(
                (&row.reason, &row.names, &row.source),
                (&input.reason, &input.names, &input.source),
                "{what}"
            );
        }
        let boundary = past_float_nm();
        let expected_excess = match what {
            "held, its conflict's text unread" | "stopped" | "choosing" | "off the grid" => {
                boundary
            }
            "one nm short" => boundary - 1,
            "one nm short below 0" => 1 - boundary,
            "past the shown rows" | "without factors" => BigInt::from(0),
            // Written lower bounds 1,2 and upper bound 3: 1+2*2-3*3=-4.
            _ => BigInt::from(-4),
        };
        let expected_factors = match what {
            "past the shown rows" | "without factors" => None,
            "held, its conflict's text unread"
            | "one nm short"
            | "one nm short below 0"
            | "stopped"
            | "choosing"
            | "off the grid" => Some(vec![
                expected_excess.clone(),
                BigInt::from(0),
                BigInt::from(0),
            ]),
            _ => Some([1, 2, -3].map(BigInt::from).to_vec()),
        };
        assert_eq!(c.factors, expected_factors, "{what}");
        assert_eq!(c.excess(), expected_excess, "{what}");
        assert_eq!(
            taken.held,
            (what == "held, its conflict's text unread").then_some(Held::Unheld)
        );
        assert_eq!(c.chooses, what == "choosing");
        assert_eq!(c.off_grid, what == "off the grid");
        assert_eq!(
            c.stopped,
            match what {
                "past the shown rows" => "the metric solve's budget ran out",
                "stopped" => "stopped",
                _ => "",
            }
        );
        assert_eq!((c.grid, c.of), (given.grid, 12));
        assert_eq!(taken.reason, "the rows");
        assert_eq!(taken.notes, ["a note"]);
    }
}

#[test]
fn the_written_failure_gives_its_every_value() {
    let Failure::Constraint(c) = error_of_message(&written_failure()).expect("the failure") else {
        panic!("a constraint's failure");
    };
    assert_eq!(c.held, None);
    let conflict = c.conflict.as_ref().expect("a conflict");
    assert_eq!(conflict.rows.len(), 3);
    assert_eq!(conflict.rows[1].source, "c");
    assert_eq!(conflict.rows[2].upper, Some(3));
    assert_eq!(
        conflict.factors,
        Some([1, 2, -3].map(BigInt::from).to_vec())
    );
    assert_eq!(conflict.excess(), BigInt::from(-4));
    assert_eq!((conflict.grid, conflict.of), (5, 12));
    assert_eq!(c.reason, "the rows");
    assert_eq!(c.lead, Lead::Conflict);
    assert_eq!(c.notes, ["a note"]);
    assert_eq!(c.orders.len(), 1);
    assert_eq!(c.orders[0].items, ["p", "q"]);
    let crossings = c.crossings.as_ref().expect("crossings");
    assert_eq!(
        crossings.iter().map(crossing_repr).collect::<Vec<String>>(),
        [
            "Crossing(owner='a', layer='m3', band=Band(statement='matched M1 M2', \
          row='$row.upper', y0=0, y1=280, frame='$zero'))"
        ]
    );
    // Without crossings found, None; with none, empty.
    let mut message = written_failure();
    drop(constraint(&mut message).crossings.take());
    let Ok(Failure::Constraint(none)) = error_of_message(&message) else {
        panic!("taken");
    };
    assert_eq!(none.crossings, None);
    constraint(&mut message).crossings.get_or_insert_default();
    let Ok(Failure::Constraint(empty)) = error_of_message(&message) else {
        panic!("taken");
    };
    assert_eq!(empty.crossings, Some(BTreeSet::new()));
    // Held, with no conflict.
    let mut held = written_failure();
    constraint(&mut held).held = Some(EnumValue::from(
        lowering::constraint_failure::Held::RUN_CYCLE,
    ));
    drop(constraint(&mut held).conflict.take());
    constraint(&mut held).lead = EnumValue::from(lowering::constraint_failure::Lead::FRAMES);
    let Ok(Failure::Constraint(h)) = error_of_message(&held) else {
        panic!("taken");
    };
    assert_eq!(
        (h.held, h.conflict, h.lead),
        (Some(Held::RunCycle), None, Lead::Frames)
    );
}

#[test]
fn each_other_failure_gives_its_every_value() {
    let of = |failure: F| {
        error_of_message(&lowering::Failure {
            failure: Some(failure),
            ..Default::default()
        })
        .expect("taken")
    };
    // Unanchored's names sorted, as metric.py's `Unanchored` sorts them,
    // after its points checked in the message's order.
    let mut u = unanchored_message(&[("b", Axis::Y), ("a", Axis::X)]);
    u.names = vec!["b.y".into(), "a.x".into()];
    assert_eq!(
        of(F::Unanchored(Box::new(u))),
        Failure::Unanchored(vec!["a.x".into(), "b.y".into()])
    );
    let names = lowering::Names {
        names: vec!["q.x".into(), "p.y".into()],
        ..Default::default()
    };
    assert_eq!(
        of(F::BoxDependent(Box::new(names))),
        Failure::BoxDependent(vec!["q.x".into(), "p.y".into()])
    );
    let unproven = lowering::Unproven {
        lacking: Some(K::Unseparated(Box::new(unseparated_message()))),
        lacks: vec![lowering::Lack {
            first: "h".into(),
            first_layer: "m1".into(),
            second: "g".into(),
            second_layer: "m2".into(),
            first_fill: "f".into(),
            ruled_out: true,
            unseparated: true,
            ..Default::default()
        }],
        others: 2,
        ruled_out: MessageField::some(ruled_out_message()),
        ..Default::default()
    };
    assert_eq!(
        of(F::Unproven(Box::new(unproven))),
        Failure::Unproven(Unproven {
            lacking: Lacking::Unseparated(Unseparated {
                first: "h".into(),
                first_layer: "m1".into(),
                first_net: "n".into(),
                second: "g".into(),
                second_layer: "m2".into(),
                second_net: "k".into(),
                by: By::Spacing,
                gap: 300,
                statement: "spaced(h, g)".into(),
                one_net: true,
            }),
            lacks: vec![Lack {
                first: "h".into(),
                first_layer: "m1".into(),
                second: "g".into(),
                second_layer: "m2".into(),
                first_fill: "f".into(),
                second_fill: String::new(),
                ruled_out: true,
                unseparated: true,
            }],
            others: 2,
            ruled_out: Some(RuledOut {
                items: vec!["h".into(), "g".into()],
                relations: vec![Ruled {
                    order: ruled_out_message().relations[0]
                        .order
                        .as_option()
                        .expect("its order")
                        .clone(),
                    conflict: Conflict {
                        rows: vec![Row {
                            terms: vec![("g.x".into(), 1), ("h.x".into(), -1)],
                            lower: 1,
                            upper: None,
                            reason: "h left of g".into(),
                            names: Vec::new(),
                            unit: String::new(),
                            source: String::new(),
                            enforcement: None,
                        }],
                        grid: 5,
                        factors: Some(vec![BigInt::from(1)]),
                        of: 1,
                        stopped: String::new(),
                        off_grid: false,
                        chooses: false,
                        parts: Vec::new(),
                        sites: None,
                    },
                }],
            }),
        })
    );
    // Without its pair ruled out, none, and a lack not marked so.
    let Failure::Unproven(bare) = of(F::Unproven(Box::new(lowering::Unproven {
        lacking: Some(K::Unseparated(Box::new(unseparated_message()))),
        lacks: vec![lowering::Lack::default()],
        ..Default::default()
    }))) else {
        panic!("unproven");
    };
    assert_eq!((bare.ruled_out, bare.lacks[0].ruled_out), (None, false));
    let corner = lowering::Corner {
        first: "u".into(),
        second: "v".into(),
        layer: "m1".into(),
        net: "n".into(),
        distance: 200,
        kind: EnumValue::from(lowering::corner::Kind::WIDTH),
        figure: 230,
        ..Default::default()
    };
    let Failure::Unproven(u) = of(F::Unproven(Box::new(lowering::Unproven {
        lacking: Some(K::Corner(Box::new(corner))),
        ..Default::default()
    }))) else {
        panic!("unproven");
    };
    assert_eq!(
        u.lacking,
        Lacking::Corner(Corner {
            first: "u".into(),
            second: "v".into(),
            layer: "m1".into(),
            net: "n".into(),
            distance: 200,
            kind: CornerKind::Width,
            figure: 230,
        })
    );
    for across in [Some(60), None] {
        let unfilled = lowering::Unfilled {
            first: "u".into(),
            layer: "m2".into(),
            gap: 100,
            space: 140,
            fill: true,
            across,
            least: 140,
            ..Default::default()
        };
        let Failure::Unproven(u) = of(F::Unproven(Box::new(lowering::Unproven {
            lacking: Some(K::Unfilled(Box::new(unfilled))),
            others: -1,
            ..Default::default()
        }))) else {
            panic!("unproven");
        };
        let Lacking::Unfilled(f) = u.lacking else {
            panic!("unfilled");
        };
        assert_eq!((f.across, f.fill, f.gap, u.others), (across, true, 100, -1));
    }
    use lowering::{invalid, refused};
    for (kind, class) in [
        (refused::Kind::REQUEST, RefusedKind::Request),
        (refused::Kind::GEOMETRY, RefusedKind::Geometry),
        (refused::Kind::FAULT, RefusedKind::Fault),
    ] {
        let message = lowering::Refused {
            kind: EnumValue::from(kind),
            text: "no such net".into(),
            ..Default::default()
        };
        assert_eq!(
            of(F::Refused(Box::new(message))),
            Failure::Refused {
                kind: class,
                text: "no such net".into()
            }
        );
    }
    for (kind, class) in [
        (invalid::Kind::CELL_ERROR, InvalidKind::CellError),
        (invalid::Kind::TECH_ERROR, InvalidKind::TechError),
    ] {
        let message = lowering::Invalid {
            kind: EnumValue::from(kind),
            text: "no layer m9".into(),
            ..Default::default()
        };
        assert_eq!(
            of(F::Invalid(Box::new(message))),
            Failure::Invalid {
                kind: class,
                text: "no layer m9".into()
            }
        );
    }
}

/// The written room, its first row's first variable a choice's binary
/// without its option's number, of no axis.
fn unnumbered_room(m: &mut lowering::Room) {
    let row = &mut m.conflict.get_or_insert_default().rows[0];
    row.terms[0].variable = "$choice.v.x".into();
    row.axes[0] = EnumValue::from(Axis::AXIS_NONE);
}

/// A work limit's message: of `pass`, what met `limit`, whether it is the
/// budget's as the limit says, and the calls' spent work, a solve's 2.5
/// units in two calls and a minimum's 0.75 in three, each a sum of powers
/// of two, which a float holds exactly.
fn work_limit_message(
    what: &str,
    limit: lowering::__buffa::oneof::work_limit::Limit,
    pass: lowering::Pass,
) -> lowering::WorkLimit {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    let spent = |call, calls, units| lowering::Spent {
        call: EnumValue::from(call),
        calls,
        units,
        ..Default::default()
    };
    lowering::WorkLimit {
        out_of_budget: matches!(limit, L::Budget(_)),
        what: what.into(),
        limit: Some(limit),
        r#pass: EnumValue::from(pass),
        spent: vec![
            spent(lowering::spent::Call::SOLVE, 2, 2.5),
            spent(lowering::spent::Call::MINIMUM, 3, 0.75),
        ],
        ..Default::default()
    }
}

#[test]
fn a_work_limit_gives_its_record_and_is_written_again_as_it_is() {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // The three limits, each at a value of its own and in a pass of its
    // own, so that a limit read from another field of the oneof, as the
    // budget from the work's, both doubles, or a pass read as another
    // shows; and a solve's two calls before a minimum's three, so that
    // calls and units read from each other's fields, or the kinds in
    // another order, show. The budget's what is empty, as the metric
    // names none. Each is written again as the same message.
    let record_spent = vec![
        work::Spent {
            call: work::Call::Solve,
            calls: 2,
            units: 2.5,
        },
        work::Spent {
            call: work::Call::Minimum,
            calls: 3,
            units: 0.75,
        },
    ];
    for (what, limit, pass, record, given) in [
        (
            "the tie-break for a",
            L::Work(20.0),
            lowering::Pass::DECIDE,
            work::Limit::Work(20.0),
            work::Pass::Decide,
        ),
        (
            "the minimum of b - a",
            L::Conflicts(5_000),
            lowering::Pass::DRAW,
            work::Limit::Conflicts(5_000),
            work::Pass::Draw,
        ),
        (
            "",
            L::Budget(220.0),
            lowering::Pass::ROOM,
            work::Limit::Budget(220.0),
            work::Pass::Room,
        ),
        (
            "",
            L::Budget(110.0),
            lowering::Pass::SINGLE_CUT,
            work::Limit::Budget(110.0),
            work::Pass::SingleCut,
        ),
    ] {
        let message = lowering::Failure {
            failure: Some(F::WorkLimit(Box::new(work_limit_message(
                what, limit, pass,
            )))),
            ..Default::default()
        };
        let failure = error_of_message(&message).expect("taken");
        assert_eq!(
            failure,
            Failure::WorkLimit {
                pass: given,
                limited: work::Limited {
                    what: what.into(),
                    limit: record,
                    spent: record_spent.clone(),
                },
                open: None,
            }
        );
        assert_eq!(
            failure_message(&failure)
                .expect("no factor")
                .encode_to_vec(),
            message.encode_to_vec()
        );
    }
}

#[test]
fn a_work_limit_refuses_what_its_record_cant_hold() {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // Each refusal of a work limit's message, by its rule: the limit unset;
    // `out_of_budget` that gainsays the limit, which picks the failure's
    // class, both ways and for both of a solve's limits; the pass and a
    // call's kind UNSPECIFIED or unknown; and a kind of call twice. Read
    // in the order limit, out of budget, pass, spent: of two refusals,
    // the first in that order is the one made.
    let budget = || lowering::Failure {
        failure: Some(F::WorkLimit(Box::new(work_limit_message(
            "",
            L::Budget(110.0),
            lowering::Pass::ROOM,
        )))),
        ..Default::default()
    };
    fn limit(m: &mut lowering::Failure) -> &mut lowering::WorkLimit {
        match &mut m.failure {
            Some(F::WorkLimit(limit)) => limit,
            _ => panic!("a work limit"),
        }
    }
    let cases: Vec<(Edit<lowering::Failure>, &str)> = vec![
        (
            Box::new(|m| limit(m).limit = None),
            "failure.work_limit: its limit is unset",
        ),
        (
            Box::new(|m| limit(m).limit = Some(L::Work(10.0))),
            "failure.work_limit.out_of_budget: true, but its limit is a solve's work limit",
        ),
        (
            Box::new(|m| limit(m).limit = Some(L::Conflicts(100_000))),
            "failure.work_limit.out_of_budget: true, but its limit is a solve's conflict limit",
        ),
        (
            Box::new(|m| limit(m).out_of_budget = false),
            "failure.work_limit.out_of_budget: false, but its limit is the budget",
        ),
        (
            Box::new(|m| limit(m).r#pass = EnumValue::from(0)),
            "failure.work_limit.pass: unspecified",
        ),
        (
            Box::new(|m| limit(m).r#pass = EnumValue::from(9)),
            "failure.work_limit.pass: unknown value 9",
        ),
        (
            Box::new(|m| limit(m).spent[1].call = EnumValue::from(0)),
            "failure.work_limit.spent[1].call: unspecified",
        ),
        (
            Box::new(|m| limit(m).spent[1].call = EnumValue::from(7)),
            "failure.work_limit.spent[1].call: unknown value 7",
        ),
        (
            Box::new(|m| {
                limit(m).spent[1].call = EnumValue::from(lowering::spent::Call::SOLVE);
            }),
            "failure.work_limit.spent: 'solve' comes twice",
        ),
        (
            Box::new(|m| {
                limit(m).limit = None;
                limit(m).r#pass = EnumValue::from(0);
            }),
            "failure.work_limit: its limit is unset",
        ),
        (
            Box::new(|m| {
                limit(m).out_of_budget = false;
                limit(m).r#pass = EnumValue::from(0);
            }),
            "failure.work_limit.out_of_budget: false, but its limit is the budget",
        ),
        (
            Box::new(|m| {
                limit(m).r#pass = EnumValue::from(0);
                limit(m).spent[1].call = EnumValue::from(0);
            }),
            "failure.work_limit.pass: unspecified",
        ),
    ];
    assert_refused(&budget(), error_of_message, cases);
}

/// What a pass left open as its message: two groups of pairs, a segment
/// and a row's rail's, one pair of two relations, before a segment and a
/// row's metal's, two pairs of five, out of the most pairs' order, which
/// the record keeps; two pairs of their items, rooms out of their names'
/// order; and a value of its own in each count.
fn open_message() -> lowering::OpenChoices {
    let group = |first: &str, second: &str, pairs, relations| lowering::OrderKinds {
        first: first.into(),
        second: second.into(),
        pairs,
        relations,
        ..Default::default()
    };
    let pair = |item: &str, relations| lowering::OpenPair {
        items: vec!["wire".into(), item.into()],
        relations,
        ..Default::default()
    };
    lowering::OpenChoices {
        rooms: vec!["vq".into(), "vp".into()],
        order_kinds: vec![
            group("segment", "rail", 1, 2),
            group("segment", "metal", 2, 5),
        ],
        pairs: vec![pair("r.mid", 2), pair("m.left", 3)],
        row_gaps: 2,
        frame_gaps: 3,
        pad_sides: 4,
        frame_sides: 5,
        same_metal: 6,
        latch_up_steps: 7,
        ..Default::default()
    }
}

#[test]
fn a_work_limit_holds_what_its_pass_left_open_both_ways() {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // A decide pass's work limit whose pass left open `open_message`: its
    // record holds each field as the message does, the groups' kinds by
    // their words and in the message's order, and is written again as the
    // same message, so that a field read from another's, a kind read as
    // another, or groups sorted again, shows. One whose pass left nothing
    // open holds an empty record, set, which is written again set; one that
    // holds none, as a work limit that a pass's solve didn't meet, is
    // written again without one.
    let mut limit = work_limit_message(
        "the fewest single cuts",
        L::Work(10.0),
        lowering::Pass::DECIDE,
    );
    limit.open = MessageField::some(open_message());
    let message = |limit: &lowering::WorkLimit| lowering::Failure {
        failure: Some(F::WorkLimit(Box::new(limit.clone()))),
        ..Default::default()
    };
    let failure = error_of_message(&message(&limit)).expect("taken");
    let Failure::WorkLimit {
        open: Some(open), ..
    } = &failure
    else {
        panic!("a work limit that names what its pass left open: {failure:?}");
    };
    let group = |first, second, pairs, relations| failures::OrderKinds {
        first,
        second,
        pairs,
        relations,
    };
    let pair = |item: &str, relations| failures::OpenPair {
        items: vec!["wire".into(), item.into()],
        relations,
    };
    assert_eq!(
        *open,
        failures::OpenChoices {
            rooms: vec!["vq".into(), "vp".into()],
            order_kinds: vec![
                group(failures::ItemKind::Segment, failures::ItemKind::Rail, 1, 2),
                group(failures::ItemKind::Segment, failures::ItemKind::Metal, 2, 5),
            ],
            pairs: vec![pair("r.mid", 2), pair("m.left", 3)],
            row_gaps: 2,
            frame_gaps: 3,
            pad_sides: 4,
            frame_sides: 5,
            same_metal: 6,
            latch_up_steps: 7,
            site_rects: 0,
        }
    );
    let written = |limit: &lowering::WorkLimit| {
        let failure = error_of_message(&message(limit)).expect("taken");
        failure_message(&failure)
            .expect("no factor")
            .encode_to_vec()
    };
    assert_eq!(written(&limit), message(&limit).encode_to_vec());
    // A group whose kinds come out of their order, (metal, segment), that
    // no other group holds either way round: taken, and written again as
    // given.
    let mut reversed = open_message();
    reversed.order_kinds[1].first = "metal".into();
    reversed.order_kinds[1].second = "segment".into();
    limit.open = MessageField::some(reversed);
    assert_eq!(written(&limit), message(&limit).encode_to_vec());
    limit.open = MessageField::some(lowering::OpenChoices::default());
    let failure = error_of_message(&message(&limit)).expect("taken");
    assert!(matches!(
        failure,
        Failure::WorkLimit { open: Some(ref open), .. } if *open == failures::OpenChoices::default()
    ));
    assert_eq!(written(&limit), message(&limit).encode_to_vec());
    limit.open = MessageField::none();
    assert_eq!(written(&limit), message(&limit).encode_to_vec());
}

#[test]
fn a_work_limit_refuses_open_choices_of_no_kind_or_a_group_twice() {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // Each refusal of what a pass left open, by its rule: a word that names
    // no kind of item, a client's ("wire", "track") or none, of a group's
    // first kind or its second; and a group of two kinds that comes twice,
    // either way round, as a group is of its two kinds unordered, named in
    // their order. Read group by group, each group's first kind before its second, and
    // each group checked against those before it as it is read: of two
    // refusals, the first so read is the one made, and the work limit's
    // own refusals, its pass's among them, before any of its open choices'.
    let mut limit = work_limit_message("", L::Budget(110.0), lowering::Pass::ROOM);
    limit.open = MessageField::some(open_message());
    let given = lowering::Failure {
        failure: Some(F::WorkLimit(Box::new(limit))),
        ..Default::default()
    };
    fn open(m: &mut lowering::Failure) -> &mut lowering::OpenChoices {
        match &mut m.failure {
            Some(F::WorkLimit(limit)) => limit.open.get_or_insert_default(),
            _ => panic!("a work limit"),
        }
    }
    let cases: Vec<(Edit<lowering::Failure>, &str)> = vec![
        (
            Box::new(|m| open(m).order_kinds[1].first = "wire".into()),
            "failure.work_limit.open.order_kinds[1].first: 'wire' names no kind of item",
        ),
        (
            Box::new(|m| open(m).order_kinds[0].second = String::new()),
            "failure.work_limit.open.order_kinds[0].second: '' names no kind of item",
        ),
        (
            Box::new(|m| open(m).order_kinds[1].second = "rail".into()),
            "failure.work_limit.open.order_kinds: ('segment', 'rail') comes twice",
        ),
        (
            Box::new(|m| {
                open(m).order_kinds[1].first = "rail".into();
                open(m).order_kinds[1].second = "segment".into();
            }),
            "failure.work_limit.open.order_kinds: ('segment', 'rail') comes twice",
        ),
        (
            Box::new(|m| {
                open(m).order_kinds[0].first = "track".into();
                open(m).order_kinds[0].second = "wire".into();
            }),
            "failure.work_limit.open.order_kinds[0].first: 'track' names no kind of item",
        ),
        (
            Box::new(|m| {
                open(m).order_kinds[1].second = "rail".into();
                let mut later = open(m).order_kinds[0].clone();
                later.first = "strap".into();
                open(m).order_kinds.push(later);
            }),
            "failure.work_limit.open.order_kinds: ('segment', 'rail') comes twice",
        ),
        (
            Box::new(|m| {
                open(m).order_kinds[0].first = "rail".into();
                open(m).order_kinds[0].second = "x".into();
            }),
            "failure.work_limit.open.order_kinds[0].second: 'x' names no kind of item",
        ),
        (
            Box::new(|m| {
                open(m).order_kinds[0].first = "wire".into();
                if let Some(F::WorkLimit(limit)) = &mut m.failure {
                    limit.r#pass = EnumValue::from(0);
                }
            }),
            "failure.work_limit.pass: unspecified",
        ),
    ];
    assert_refused(&given, error_of_message, cases);
}

/// The written room, none of its gaps wider than placed, nor its frames
/// unless not `frames`.
fn unwidened(m: &mut lowering::Room, frames: bool) {
    for g in &mut m.gaps.get_or_insert_default().gaps {
        g.least = g.placed;
    }
    if frames {
        for f in &mut m.frames {
            f.least = f.placed;
        }
    }
}

#[test]
fn the_room_refuses_a_conflict_whose_text_cant_be_written_where_a_text_describes_it() {
    let unnumbered = "room.conflict.rows[0].terms[0].variable: '$choice.v.x', a choice's \
                      binary without its option's number, which the error's text reads";
    let cases: Vec<(Edit<lowering::Room>, &str)> = vec![
        (
            Box::new(|m| {
                unnumbered_room(m);
                drop(m.gaps.take());
            }),
            unnumbered,
        ),
        (
            Box::new(|m| {
                past_float(m.conflict.get_or_insert_default(), &past_float_nm());
                drop(m.gaps.take());
            }),
            "room.conflict.factors: they add up to an excess past a float's range in um, \
             in which the error's text says it",
        ),
    ];
    assert_refused(&written_room(), room_of_message, cases);
    let taken: Vec<(&str, Edit<lowering::Room>)> = vec![
        ("undetermined", Box::new(unnumbered_room)),
        (
            "a gap that widens",
            Box::new(|m| {
                unnumbered_room(m);
                drop(m.undetermined.take());
            }),
        ),
        (
            "a frame that widens",
            Box::new(|m| {
                unnumbered_room(m);
                unwidened(m, false);
                drop(m.undetermined.take());
            }),
        ),
        (
            "no gap that widens",
            Box::new(|m| {
                unnumbered_room(m);
                unwidened(m, true);
                drop(m.undetermined.take());
            }),
        ),
        (
            "unframed, no gap that widens",
            Box::new(|m| {
                unnumbered_room(m);
                unwidened(m, false);
                drop(m.undetermined.take());
                m.framed = false;
            }),
        ),
        (
            // The positive length is strictly below the first float overflow.
            "one nm short",
            Box::new(|m| {
                past_float(m.conflict.get_or_insert_default(), &(past_float_nm() - 1));
                drop(m.gaps.take());
            }),
        ),
    ];
    for (what, edit) in taken {
        let mut edited = written_room();
        edit(&mut edited);
        assert!(room_of_message(&edited).is_ok(), "{what}");
    }
}

#[test]
fn request_refusals_name_each_enum_rectangle_and_row_reference() {
    use graph_rust_proto::ledare::routing::{
        Boundary, NativeAccess, Node, SameMetal, Spacing, node,
    };
    use statements_rust_proto::ledare::statement;
    // One written request, mutated at the public conversion boundary. Enum
    // zero means unspecified; unknown numbers retain their value and path.
    let cases: Vec<(&str, Edit<lowering::Request>, &str)> = vec![
        (
            "an abutting side must be a known edge",
            Box::new(|m| placed(m).abutting[1] = EnumValue::from(9)),
            "request.placed.abutting[1]: unknown value 9",
        ),
        (
            "a top-level object's rectangle must have positive width and height",
            Box::new(|m| m.objects.get_or_insert_default().objects[0].rect = rect(0, 0, 0, 0)),
            "request.objects.objects[0].rect: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "a first-request pin must have positive width: x1 equals x0",
            Box::new(|m| {
                m.pins[0]
                    .shape
                    .get_or_insert_default()
                    .rect
                    .get_or_insert_default()
                    .x1 = -1200
            }),
            "request.pins[0].shape.rect: empty rectangle (-1.2, -0.8)-(-1.2, 1.2) um",
        ),
        (
            "two_cuts.along accepts only a declared axis",
            Box::new(|m| {
                let Some(statement::Kind::TwoCuts(c)) = &mut m.stated[1].kind else {
                    panic!("two cuts")
                };
                c.along = EnumValue::from(9);
            }),
            "request.stated[1]: statement.two_cuts.along: unknown value 9",
        ),
        (
            "a graph pin must specify native_area",
            Box::new(|m| {
                let Some(node::Kind::Pin(p)) = &mut graph(m).nodes[0].kind else {
                    panic!("pin")
                };
                p.native_area = EnumValue::from(0);
            }),
            "request.graph: graph.nodes[0].pin.native_area: unspecified",
        ),
        (
            "a boundary must specify its side",
            Box::new(|m| {
                graph(m).nodes.push(Node {
                    kind: Some(node::Kind::Boundary(Box::new(Boundary {
                        name: "edge".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
            }),
            "request.graph: graph.nodes[4].boundary.side: unspecified",
        ),
        (
            "a segment direction must belong to the direction enum",
            Box::new(|m| graph(m).segments[0].direction = EnumValue::from(7)),
            "request.graph: graph.segments[0].direction: unknown value 7",
        ),
        (
            "a correspondence requires about before its transform is read",
            Box::new(|m| {
                graph(m).correspondences.push(Correspondence {
                    name: "c".into(),
                    ..Default::default()
                })
            }),
            "request.graph: graph.correspondences[0].about: unset",
        ),
        (
            "an access must specify its side",
            Box::new(|m| {
                graph(m).accesses.push(NativeAccess {
                    name: "a".into(),
                    ..Default::default()
                })
            }),
            "request.graph: graph.accesses[0].side: unspecified",
        ),
        (
            "a same-metal statement must specify its coverage kind",
            Box::new(|m| {
                graph(m).same_metals.push(SameMetal {
                    name: "same".into(),
                    ..Default::default()
                })
            }),
            "request.graph: graph.same_metals[0].coverage: unspecified",
        ),
        (
            "spacing names are unique within the graph",
            Box::new(|m| {
                let spacing = Spacing {
                    name: "apart".into(),
                    ..Default::default()
                };
                graph(m).spacings.extend([spacing.clone(), spacing]);
            }),
            "request.graph: graph.spacings: the name 'apart' repeats, where the lowering asks for unique names",
        ),
        (
            "a native-row shape's source must belong to cell.proto",
            Box::new(|m| {
                let mut shape = m.placed.shapes[0].clone();
                shape.source = EnumValue::from(99);
                rows(m).shapes.push(shape);
            }),
            "request.placed.native_rows: shapes[0].source: unknown value 99",
        ),
        (
            "a row's frame must exist when frames are supplied",
            Box::new(|m| {
                rows(m).frames.push(frame(&["upper"]));
                rows(m).rows[0].frame = "left".into();
            }),
            "request.placed.native_rows.rows[0].frame: 'left' names no frame",
        ),
        (
            "each reach endpoint must name an existing row",
            Box::new(|m| {
                rows(m).reaches.push(view::Reach {
                    lower: "gone".into(),
                    upper: "upper".into(),
                    ..Default::default()
                })
            }),
            "request.placed.native_rows.reaches[0]: 'gone' names no row",
        ),
        (
            "an owner's row must exist after its shape index resolves",
            Box::new(|m| {
                let shape = m.placed.shapes[0].clone();
                rows(m).shapes.push(shape);
                rows(m).owners.push(view::Owner {
                    shape: 0,
                    row: "gone".into(),
                    ..Default::default()
                });
            }),
            "request.placed.native_rows.owners[0].row: 'gone' names no row",
        ),
        (
            "a stepped reach also requires existing endpoint rows",
            Box::new(|m| {
                rows(m).stepped.push(view::Stepped {
                    row: "upper".into(),
                    steps: vec![view::StepReach {
                        reach: MessageField::some(view::Reach {
                            lower: "none".into(),
                            upper: "upper".into(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
            }),
            "request.placed.native_rows.stepped[0].steps[0]: 'none' names no row",
        ),
        (
            "an unset native-row pin rectangle reads as zero area",
            Box::new(|m| {
                rows(m).pins.push(view::Pin {
                    name: "p".into(),
                    ..Default::default()
                })
            }),
            "request.placed.native_rows: pins[0].shape.rect: empty rectangle (0, 0)-(0, 0) um",
        ),
    ];
    assert_format_refusals(&request(), request_of_message, cases);
    // These two fields belong to Drawing, after its valid first request.
    assert_format_refusals(
        &written(),
        drawing_of_message,
        vec![
            (
                "a drawing shape's source must belong to cell.proto",
                Box::new(|m| m.shapes[0].source = EnumValue::from(5)),
                "drawing.shapes[0].source: unknown value 5",
            ),
            (
                "the drawing's own row envelope must be nonempty",
                Box::new(|m| {
                    drop(
                        m.native_rows.get_or_insert_default().rows[0]
                            .envelope
                            .take(),
                    )
                }),
                "drawing.native_rows: rows[0].envelope: empty rectangle (0, 0)-(0, 0) um",
            ),
        ],
    );
}

#[test]
fn standalone_rows_refuse_missing_gap_kinds_bad_sources_duplicates_and_empty_rectangles() {
    // Rows decoding checks values, not cross-row references. Its rectangles
    // use nm/1000 in their words; an unset rectangle has four zero edges.
    let cases: Vec<(&str, Edit<view::Rows>, &str)> = vec![
        (
            "frame gaps need the same nm/at_least oneof as row gaps",
            Box::new(|m| m.frame_gaps[0] = Default::default()),
            "a gap is neither nm nor at_least",
        ),
        (
            "alignment side zero is neither top nor bottom",
            Box::new(|m| {
                m.align.get_or_insert_default().align =
                    Some(view::align::Align::Side(EnumValue::from(0)))
            }),
            "align: side 0 is neither top nor bottom",
        ),
        (
            "a rail is a contact and needs a contact kind",
            Box::new(|m| m.rows[0].rail.get_or_insert_default().kind = EnumValue::from(0)),
            "contact 'upper.rail': kind 0 is none of a contact's",
        ),
        (
            "contact kind eight is unknown, rather than unspecified",
            Box::new(|m| m.rows[1].contacts[0].kind = EnumValue::from(8)),
            "contact 'cc.C1.a': kind 8 is none of a contact's",
        ),
        (
            "only a rail stands upright",
            Box::new(|m| m.rows[1].contacts[0].upright = true),
            "contact 'cc.C1.a': it stands upright, but is no rail",
        ),
        (
            "a tap row's rail lies across",
            Box::new(|m| m.rows[0].rail.get_or_insert_default().upright = true),
            "contact 'upper.rail': a tap row's rail lies across its row, so it doesn't stand \
             upright",
        ),
        (
            "objects form a mapping keyed by name",
            Box::new(|m| m.objects.push(m.objects[0].clone())),
            "objects: 'row.upper' comes twice",
        ),
        (
            "anchors form a mapping keyed by name",
            Box::new(|m| m.anchors.push(m.anchors[0].clone())),
            "anchors: 'row.upper' comes twice",
        ),
        (
            "owners form a mapping keyed by the indexed shape",
            Box::new(|m| m.owners.push(m.owners[0].clone())),
            "owners: Shape(layer='m1', rect=Rect(x0=-100, y0=300, x1=100, y1=600), net='a', source=2, relaxed_strip=True) comes twice",
        ),
        (
            "a top-level shape rejects an unknown source",
            Box::new(|m| m.shapes[0].source = EnumValue::from(99)),
            "shapes[0].source: unknown value 99",
        ),
        (
            "a frame's shape has the same source rule at its own path",
            Box::new(|m| m.frames[1].shapes[0].source = EnumValue::from(99)),
            "frames[1].shapes[0].source: unknown value 99",
        ),
        (
            "a contact's shape rejects source three",
            Box::new(|m| {
                m.rows[0].contacts[1].shape.get_or_insert_default().source = EnumValue::from(3)
            }),
            "rows[0].contacts[1].shape.source: unknown value 3",
        ),
        (
            "a rail's shape rejects source three",
            Box::new(|m| {
                m.rows[0]
                    .rail
                    .get_or_insert_default()
                    .shape
                    .get_or_insert_default()
                    .source = EnumValue::from(3)
            }),
            "rows[0].rail.shape.source: unknown value 3",
        ),
        (
            "a shape with x1=x0 has no area",
            Box::new(|m| m.shapes[2].rect.get_or_insert_default().x1 = -100),
            "shapes[2].rect: empty rectangle (-0.1, 0.3)-(-0.1, 0.6) um",
        ),
        (
            "a contact region with y1=y0 has no area",
            Box::new(|m| m.rows[0].contacts[0].region.get_or_insert_default().y1 = 200),
            "rows[0].contacts[0].region: empty rectangle (-0.15, 0.2)-(0.15, 0.2) um",
        ),
        (
            "a frame extent with x0=x1 has no area",
            Box::new(|m| m.frames[0].extent.get_or_insert_default().x0 = 700),
            "frames[0].extent: empty rectangle (0.7, 0.05)-(0.7, 0.95) um",
        ),
        (
            "an unset standalone object rectangle reads as zero area",
            Box::new(|m| drop(m.objects[4].rect.take())),
            "objects[4].rect: empty rectangle (0, 0)-(0, 0) um",
        ),
        (
            "a checked contact without canonical site_region is refused rather than using its bbox",
            Box::new(|m| {
                m.rows[0].contacts[0].checked_site = true;
                m.rows[0].contacts[0].site_region.take();
            }),
            "rows[0].contacts[0].site_region: checked site is missing canonical site_region",
        ),
        (
            "a checked contact with an empty site_region is refused",
            Box::new(|m| {
                m.rows[0].contacts[0].checked_site = true;
                m.rows[0].contacts[0].site_region.get_or_insert_default();
            }),
            "rows[0].contacts[0].site_region: site region is empty",
        ),
    ];
    assert_format_refusals(&written_rows(), rows_messages::rows_of_message, cases);
}

#[test]
fn room_requests_require_request_before_conflict_and_default_only_the_lists() {
    assert_format_refusals(
        &written_room_request(),
        room_request_of_message,
        vec![(
            "request is required before conflict is read",
            Box::new(|m| drop((m.request.take(), m.conflict.take()))),
            "room.request: unset",
        )],
    );
    let mut message = written_room_request();
    message.orders.clear();
    message.crossings.clear();
    let taken = room_request_of_message(&message).expect("optional repeated fields");
    assert!(taken.orders.is_empty() && taken.crossings.is_empty());
    // Clearing these lists cannot change the explicit two-row conflict.
    let c = &taken.conflict;
    assert_eq!(
        conflict_message(c).expect("written factors"),
        *message.conflict
    );
    assert_eq!((c.grid, c.of), (5, 10));
    assert_eq!(c.factors, Some(vec![BigInt::from(1), BigInt::from(1)]));
    assert_eq!(c.rows.len(), 2);
    assert_eq!(
        c.rows[0].terms,
        [("w.y".into(), 1), ("$row.upper".into(), -1)]
    );
    assert_eq!(
        c.rows[1].terms,
        [
            ("$row.upper".into(), 1),
            ("w.y".into(), -1),
            ("$top".into(), 1)
        ]
    );
    // Positive factors use lower bounds: 1*0 + 1*5 = 5 grid units.
    assert_eq!(
        (c.rows[1].lower, c.rows[1].upper, c.excess()),
        (5, Some(9), BigInt::from(5))
    );
}

#[test]
fn drawn_refusals_follow_required_fields_sides_and_named_cut_precedence() {
    use statements_rust_proto::ledare::{Cleared, Statement, statement};
    assert_format_refusals(
        &written_drawn(),
        drawn_of_message,
        vec![
            (
                "discovery presence is required before checking kept kinds",
                Box::new(|m| {
                    drop(m.discovery.take());
                    m.kept[0] = m.orders_found[0].clone();
                }),
                "drawn.discovery: unset",
            ),
            (
                "a drawn shape requires its own rectangle",
                Box::new(|m| drop(m.shapes[0].shape.get_or_insert_default().rect.take())),
                "drawn.shapes[0].shape.rect: unset",
            ),
            (
                "to_edges must specify the edge side",
                Box::new(|m| m.to_edges[0].side = EnumValue::from(0)),
                "drawn.to_edges[0].side: unspecified",
            ),
            (
                "meeting side nine is unknown, rather than unspecified",
                Box::new(|m| m.meeting[0].side = EnumValue::from(9)),
                "drawn.meeting[0].side: unknown value 9",
            ),
            (
                "a meeting record requires its shape",
                Box::new(|m| drop(m.meeting[0].shape.take())),
                "drawn.meeting[0].shape: unset",
            ),
            (
                "named cuts are read before the kinds of orders_found",
                Box::new(|m| {
                    drop(m.named_cuts[0].cut.take());
                    m.orders_found.push(Statement {
                        kind: Some(statement::Kind::Cleared(Box::new(Cleared {
                            rows: vec!["r".into()],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                }),
                "drawn.named_cuts[0].cut: unset",
            ),
        ],
    );
}

#[test]
fn failure_refusals_distinguish_missing_conflict_unspecified_enums_and_whole_row_variables() {
    assert_format_refusals(
        &written_failure(),
        error_of_message,
        vec![
            (
                "without held or conflict a valid lead still cannot describe a failure",
                Box::new(|m| drop(constraint(m).conflict.take())),
                "failure.conflict: neither held nor conflict is set",
            ),
            (
                "an unspecified order direction is refused even with valid crossings",
                Box::new(|m| constraint(m).orders[0].direction = EnumValue::from(0)),
                "failure.conflict.orders[0].direction: unspecified",
            ),
            (
                "$row.y is a whole axis-free variable, not point $row on axis y",
                Box::new(|m| {
                    m.failure = Some(F::Unanchored(Box::new(lowering::Unanchored {
                        names: vec!["$row.y".into()],
                        points: vec![lowering::Point {
                            point: "$row".into(),
                            axis: EnumValue::from(Axis::Y),
                            ..Default::default()
                        }],
                        ..Default::default()
                    })))
                }),
                "failure.unanchored.points: [('$row', 'y')], but its names give [('$row.y', '')]",
            ),
            (
                "Unseparated.By zero is unspecified; BY_NONE is a nonzero legal reason",
                Box::new(|m| {
                    let mut lacking = unseparated_message();
                    lacking.by = EnumValue::from(0);
                    m.failure = Some(F::Unproven(Box::new(lowering::Unproven {
                        lacking: Some(K::Unseparated(Box::new(lacking))),
                        ..Default::default()
                    })));
                }),
                "failure.unproven.unseparated.by: unspecified",
            ),
        ],
    );
}

#[test]
fn every_held_kind_maps_to_its_reason_with_or_without_an_explicit_conflict() {
    use lowering::constraint_failure::Held as H;
    // A held kind supplies the failure reason, so no conflict is required.
    // Supplying a conflict still preserves its fields, without reading text.
    for (wire, held, cause) in [
        (H::UNHELD, Held::Unheld, "an unheld constraint"),
        (
            H::REFLECTION_GRID,
            Held::ReflectionGrid,
            "a reflection off the grid",
        ),
        (
            H::OWN_IMAGE,
            Held::OwnImage,
            "an object cannot be its own image",
        ),
        (H::OFF_GRID, Held::OffGrid, "a pinned value off the grid"),
        (
            H::NOT_WHERE,
            Held::NotWhere,
            "a pinned value at the wrong coordinate",
        ),
        (H::RUN_CYCLE, Held::RunCycle, "a cycle of directed runs"),
    ] {
        for with_conflict in [false, true] {
            let mut message = written_failure();
            constraint(&mut message).held = Some(EnumValue::from(wire));
            if !with_conflict {
                drop(constraint(&mut message).conflict.take());
            }
            let Failure::Constraint(c) = error_of_message(&message).expect(cause) else {
                panic!("constraint")
            };
            assert_eq!(c.held, Some(held), "{cause}");
            assert_eq!(c.conflict.is_some(), with_conflict, "{cause}");
            if let Some(conflict) = c.conflict {
                assert_eq!(
                    (conflict.grid, conflict.of, conflict.excess()),
                    (5, 12, BigInt::from(-4))
                );
                assert_eq!(
                    conflict.factors,
                    Some([1, 2, -3].map(BigInt::from).to_vec())
                );
            }
            assert_eq!(c.reason, "the rows", "{cause}");
            assert_eq!(c.lead, Lead::Conflict);
            assert_eq!(c.notes, ["a note"]);
        }
    }
}

#[test]
fn each_failure_lead_preserves_the_same_conflict_and_notes() {
    use lowering::constraint_failure::Lead as L;
    for (wire, lead, cause) in [
        (
            L::CONFLICT,
            Lead::Conflict,
            "the conflict leads the description",
        ),
        (
            L::ROWS,
            Lead::Rows,
            "room between rows leads the description",
        ),
        (
            L::FRAMES,
            Lead::Frames,
            "room between frames leads the description",
        ),
    ] {
        let mut message = written_failure();
        constraint(&mut message).lead = EnumValue::from(wire);
        let Failure::Constraint(c) = error_of_message(&message).expect(cause) else {
            panic!("constraint")
        };
        assert_eq!(c.lead, lead, "{cause}");
        assert_eq!(c.held, None);
        assert_eq!(c.reason, "the rows");
        assert_eq!(c.notes, ["a note"]);
        // Only lead changed: the explicitly written conflict is copied whole.
        assert_eq!(
            conflict_message(c.conflict.as_ref().expect("conflict")).expect("factors"),
            *constraint(&mut message).conflict
        );
    }
}

#[test]
fn unanchored_names_sort_whole_variables_and_preserve_point_axes() {
    for (names, points, expected_names, expected_pairs, cause) in [
        (
            vec![],
            vec![],
            vec![],
            vec![],
            "empty names require empty points",
        ),
        (
            vec!["b.y", "$row.x", "a.x"],
            vec![("b", Axis::Y), ("$row.x", Axis::AXIS_NONE), ("a", Axis::X)],
            vec!["$row.x", "a.x", "b.y"],
            vec![
                ("$row.x", EnumValue::from(Axis::AXIS_NONE)),
                ("a", EnumValue::from(Axis::X)),
                ("b", EnumValue::from(Axis::Y)),
            ],
            "ordinary suffixes give coordinates; a $row variable is whole and axis-free",
        ),
    ] {
        let mut u = unanchored_message(&points);
        u.names = names.into_iter().map(String::from).collect();
        let message = lowering::Failure {
            failure: Some(F::Unanchored(Box::new(u))),
            ..Default::default()
        };
        let decoded = error_of_message(&message).expect(cause);
        assert_eq!(
            decoded,
            Failure::Unanchored(expected_names.iter().copied().map(String::from).collect()),
            "{cause}"
        );
        // The encoder sorts names, and rebuilds the corresponding point/axis
        // pairs in that order, rather than sorting the two lists separately.
        let encoded = failure_message(&decoded).expect("no factors");
        let Some(F::Unanchored(again)) = encoded.failure else {
            panic!("unanchored")
        };
        assert_eq!(again.names, expected_names, "{cause}");
        let pairs = again
            .points
            .iter()
            .map(|p| (p.point.as_str(), p.axis))
            .collect::<Vec<_>>();
        assert_eq!(pairs, expected_pairs, "{cause}");
    }
}

#[test]
fn every_unseparated_reason_preserves_the_pair_gap_and_statement() {
    use lowering::unseparated::By as B;
    for (wire, by, cause) in [
        (B::BY_NONE, By::None, "no stated separation rule"),
        (B::TOP_PLATE, By::TopPlate, "a capacitor top plate"),
        (B::BOTTOM_PLATE, By::BottomPlate, "a capacitor bottom plate"),
        (B::SPACING, By::Spacing, "a spacing statement"),
        (B::ARRAY, By::Array, "a cut-array clearance"),
    ] {
        let mut lacking = unseparated_message();
        lacking.by = EnumValue::from(wire);
        let message = lowering::Failure {
            failure: Some(F::Unproven(Box::new(lowering::Unproven {
                lacking: Some(K::Unseparated(Box::new(lacking))),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let Failure::Unproven(u) = error_of_message(&message).expect(cause) else {
            panic!("unproven")
        };
        // Every reason changes just the enum; identity, layers, nets and
        // geometry are field copies of the same written pair.
        assert_eq!(
            u.lacking,
            Lacking::Unseparated(Unseparated {
                first: "h".into(),
                first_layer: "m1".into(),
                first_net: "n".into(),
                second: "g".into(),
                second_layer: "m2".into(),
                second_net: "k".into(),
                by,
                gap: 300,
                statement: "spaced(h, g)".into(),
                one_net: true,
            }),
            "{cause}"
        );
        assert!(u.lacks.is_empty());
        assert_eq!(u.others, 0);
    }
}

#[test]
fn absent_and_empty_failure_crossings_remain_distinct_when_orders_and_notes_are_empty() {
    for (present, cause) in [
        (false, "no crossings observation"),
        (true, "an observation with no crossings"),
    ] {
        let mut message = written_failure();
        let c = constraint(&mut message);
        c.orders.clear();
        c.notes.clear();
        c.crossings = if present {
            MessageField::some(Default::default())
        } else {
            MessageField::none()
        };
        let Failure::Constraint(c) = error_of_message(&message).expect(cause) else {
            panic!("constraint")
        };
        assert!(c.orders.is_empty() && c.notes.is_empty());
        assert_eq!(c.crossings, present.then(BTreeSet::new), "{cause}");
        assert_eq!(c.reason, "the rows");
        assert_eq!(c.lead, Lead::Conflict);
        // Lists are independent of the explicit conflict and its factors.
        assert_eq!(
            conflict_message(c.conflict.as_ref().expect("conflict")).expect("factors"),
            *constraint(&mut message).conflict
        );
        let encoded = failure_message(&Failure::Constraint(c)).expect("factors");
        let Some(F::Conflict(encoded)) = encoded.failure else {
            panic!("constraint")
        };
        assert_eq!(encoded.crossings.is_set(), present, "{cause}");
    }
}

#[test]
fn descriptor_module_graph_and_orders_are_copied_as_nested_messages() {
    let mut message = written();
    // These fields deliberately differ from the baseline. Conversion copies
    // the descriptor/module/graph/orders rather than rebuilding a subset.
    first(&mut message).rules.get_or_insert_default().family = "nested rules".into();
    first(&mut message)
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default()
        .ports[0]
        .name = "signal".into();
    graph(first(&mut message)).segments[0].width = 35;
    decision(&mut message).orders[0].label = "decision order".into();
    let taken = drawing_of_message(&message).expect("nested field copies");
    assert_eq!(taken.first.rules, *message.first.rules);
    assert_eq!(taken.first.circuit.module, *message.first.circuit.module);
    assert_eq!(taken.first.graph, *message.first.graph);
    assert_eq!(taken.decision.orders, message.decision.orders);
    assert_eq!(taken.first.graph.orders, message.first.graph.orders);
}

#[test]
fn a_decision_and_a_drawing_carry_each_sites_chosen_alternative_both_ways() {
    let site = |site: &str, alternative: &str| lowering::SiteChoice {
        site: site.into(),
        alternative: alternative.into(),
        ..Default::default()
    };
    // The decision's, by site, in their order, and back as they were.
    let mut message = written().decision.as_option().expect("a decision").clone();
    message.site_choices = vec![site("t", "two_vias"), site("s", "aligned")];
    let decision = decision_of_message(&message).expect("a decision");
    assert_eq!(
        decision
            .site_choices
            .iter()
            .map(|(s, a)| (s.as_str(), a.as_str()))
            .collect::<Vec<_>>(),
        [("t", "two_vias"), ("s", "aligned")]
    );
    assert_eq!(
        decision_message(&decision).site_choices,
        message.site_choices
    );
    // A site twice, or a choice without a name, names no graph's choice.
    let mut twice = message.clone();
    twice.site_choices.push(site("t", "aligned"));
    assert_eq!(
        decision_of_message(&twice).expect_err("refused"),
        "decision.site_choices: 't' comes twice"
    );
    let mut nameless = message.clone();
    nameless.site_choices[1].alternative.clear();
    assert_eq!(
        decision_of_message(&nameless).expect_err("refused"),
        "decision.site_choices[1]: a site's choice needs the site's and the alternative's names"
    );
    // A drawing's choices report them alike.
    let mut drawn = written_drawn();
    choices(&mut drawn).sites = vec![site("s", "reach_upper")];
    let taken = drawn_of_message(&drawn).expect("a drawing");
    assert_eq!(
        taken.choices.sites,
        [("s".to_string(), "reach_upper".to_string())]
    );
    assert_eq!(
        drawn_message(&taken)
            .choices
            .as_option()
            .expect("choices")
            .sites,
        choices(&mut drawn).sites
    );
    choices(&mut drawn).sites.push(site("s", "aligned"));
    assert_eq!(
        drawn_of_message(&drawn).expect_err("refused"),
        "drawn.choices.sites: 's' comes twice"
    );
}

#[test]
fn a_conflicts_sites_go_both_ways_and_an_alternative_is_ruled_out_or_of_a_conflict() {
    let one = |reason: &str| Conflict {
        rows: vec![Row::new(&[("p.y", 1)], 1, None, reason)],
        grid: 5,
        factors: Some(vec![BigInt::from(1)]),
        of: 3,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    for sites in [
        SiteConflict {
            site: "s".into(),
            sites: vec!["s".into(), "t".into()],
            alternatives: vec![
                AlternativeConflict {
                    alternative: "aligned".into(),
                    excluded: "its windows don't overlap".into(),
                    conflict: None,
                },
                AlternativeConflict {
                    alternative: "two_vias".into(),
                    excluded: String::new(),
                    conflict: Some(one("pads")),
                },
            ],
        },
        SiteConflict {
            site: String::new(),
            sites: vec!["s".into(), "t".into()],
            alternatives: Vec::new(),
        },
    ] {
        let conflict = Conflict {
            sites: Some(Box::new(sites)),
            ..one("joint")
        };
        let message = encoding::conflict_message(&conflict).expect("written");
        assert_eq!(conflict_of_message(&message).expect("read"), conflict);
    }
    let mut both = encoding::conflict_message(&Conflict {
        sites: Some(Box::new(SiteConflict {
            site: "s".into(),
            sites: vec!["s".into()],
            alternatives: vec![AlternativeConflict {
                alternative: "a".into(),
                excluded: "why".into(),
                conflict: Some(one("r")),
            }],
        })),
        ..one("joint")
    })
    .expect("written");
    let words = "conflict.sites.alternatives[0]: 'a', either ruled out with why or of a \
                 conflict, one of the two";
    assert_eq!(conflict_of_message(&both).expect_err("refused"), words);
    let alternative = &mut both.sites.get_or_insert_default().alternatives[0];
    alternative.excluded.clear();
    alternative.conflict = MessageField::none();
    assert_eq!(conflict_of_message(&both).expect_err("refused"), words);
}

/// A subcell's axis on the grid decodes as written, and is refused without a
/// name or rows, or where a pair's rows aren't two of the request's.
#[test]
fn a_grid_axis_decodes_and_is_refused_malformed() {
    let axis = |name: &str, pairs: &[(&str, &str)]| lowering::GridAxis {
        name: name.into(),
        midway: (pairs.iter())
            .map(|&(upper, lower)| lowering::RowsMidway {
                upper: upper.into(),
                lower: lower.into(),
                twice_nm: -15,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let decoded = |axis: lowering::GridAxis| {
        let mut m = request();
        let mut below = rows(&mut m).rows[0].clone();
        below.name = "below".into();
        let held = rows(&mut m);
        held.rows.push(below);
        held.least = vec![0];
        held.stated = vec![gap(view::gap::Gap::AtLeast(0))];
        placed(&mut m).grid_axis = MessageField::some(axis);
        request_of_message(&m).map(|request| request.placed.grid_axis)
    };
    assert_eq!(
        request_of_message(&request())
            .expect("valid")
            .placed
            .grid_axis,
        None
    );
    assert_eq!(
        decoded(axis("m", &[("upper", "below")])),
        Ok(Some(request::GridAxis {
            name: "m".into(),
            midway: vec![request::RowsMidway {
                upper: "upper".into(),
                lower: "below".into(),
                twice_nm: -15,
            }],
        }))
    );
    for (bad, words) in [
        (axis("", &[("upper", "below")]), ".name: empty"),
        (axis("m", &[]), ".midway: empty"),
        (
            axis("m", &[("gone", "below")]),
            ".midway[0].upper: no native row 'gone'",
        ),
        (
            axis("m", &[("upper", "below"), ("upper", "gone")]),
            ".midway[1].lower: no native row 'gone'",
        ),
        (
            axis("m", &[("upper", "upper")]),
            ".midway[0]: 'upper' both the upper row and the lower",
        ),
    ] {
        let refused = decoded(bad).expect_err("refused");
        assert_eq!(refused, format!("request.placed.grid_axis{words}"));
    }
}

#[test]
fn bound_lines_decode_all_sources_and_refuse_malformed_fields() {
    use lowering::__buffa::oneof::bound_line::Source as S;
    use lowering::__buffa::oneof::line_term::Kind as TK;
    use lowering::__buffa::oneof::mirror_source::Kind as MK;
    use request::{BoundLine, LineAxis, LineSource, LineTerm, MirrorSource, PlacedLine};

    let mut base = request();
    let seg_term = |name: &str| lowering::LineTerm {
        kind: Some(TK::Segment(name.into())),
        ..Default::default()
    };
    let placed_msg = |row: &str, frame: &str, q: i64| lowering::PlacedLine {
        row: row.into(),
        frame: frame.into(),
        local_quarter_nm: q,
        ..Default::default()
    };
    placed(&mut base).bound_lines = vec![
        lowering::BoundLine {
            label: "wire_y".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: -250,
            source: Some(S::Single(Box::new(seg_term("w1")))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "bisector_y".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 500,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(lowering::LineTerm {
                    kind: Some(TK::RailRow("mid".into())),
                    ..Default::default()
                }),
                second: MessageField::some(lowering::LineTerm {
                    kind: Some(TK::Placed(Box::new(placed_msg("upper", "f0", 401)))),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "mirror_all".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 300,
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: "m".into(),
                sources: vec![
                    lowering::MirrorSource {
                        kind: Some(MK::FrameOrigin(String::new())),
                        ..Default::default()
                    },
                    lowering::MirrorSource {
                        kind: Some(MK::RailRow("mid".into())),
                        ..Default::default()
                    },
                    lowering::MirrorSource {
                        kind: Some(MK::PassiveRows(Box::new(lowering::PassiveRowPair {
                            upper: "top_cap".into(),
                            lower: "bot_cap".into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    lowering::MirrorSource {
                        kind: Some(MK::Placed(Box::new(placed_msg("sub", "", -12)))),
                        ..Default::default()
                    },
                    lowering::MirrorSource {
                        kind: Some(MK::Correspondence("sym".into())),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let decoded = request_of_message(&base).expect("valid bound lines");
    assert_eq!(
        decoded.placed.bound_lines,
        vec![
            BoundLine {
                label: "wire_y".into(),
                axis: LineAxis::Y,
                at_nm: -250,
                source: LineSource::Single(LineTerm::Segment("w1".into())),
            },
            BoundLine {
                label: "bisector_y".into(),
                axis: LineAxis::Y,
                at_nm: 500,
                source: LineSource::Midpoint {
                    first: LineTerm::RailRow("mid".into()),
                    second: LineTerm::Placed(PlacedLine {
                        row: "upper".into(),
                        frame: "f0".into(),
                        local_quarter_nm: 401,
                        source_id: String::new(),
                    }),
                },
            },
            BoundLine {
                label: "mirror_all".into(),
                axis: LineAxis::Y,
                at_nm: 300,
                source: LineSource::Mirror {
                    name: "m".into(),
                    sources: vec![
                        MirrorSource::FrameOrigin(String::new()),
                        MirrorSource::RailRow("mid".into()),
                        MirrorSource::PassiveRows {
                            upper: "top_cap".into(),
                            lower: "bot_cap".into(),
                        },
                        MirrorSource::Placed(PlacedLine {
                            row: "sub".into(),
                            frame: String::new(),
                            local_quarter_nm: -12,
                            source_id: String::new(),
                        }),
                        MirrorSource::Correspondence("sym".into()),
                    ],
                },
            },
        ]
    );

    let bad = |line: lowering::BoundLine| {
        let mut m = request();
        placed(&mut m).bound_lines = vec![line];
        request_of_message(&m).expect_err("refused")
    };
    assert_eq!(
        bad(lowering::BoundLine {
            label: String::new(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            source: Some(S::Single(Box::new(seg_term("w")))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].label: empty"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::LINE_AXIS_UNSPECIFIED),
            source: Some(S::Single(Box::new(seg_term("w")))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].axis: unspecified"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            source: None,
            ..Default::default()
        }),
        "request.placed.bound_lines[0].source: unset"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            source: Some(S::Single(Box::default())),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].single.kind: unset"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            source: Some(S::Single(Box::new(seg_term("")))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].single.segment: empty"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(seg_term("a")),
                second: MessageField::none(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].midpoint.second: unset"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: "m".into(),
                sources: Vec::new(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].mirror.sources: empty"
    );
    assert_eq!(
        bad(lowering::BoundLine {
            label: "x".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: "m".into(),
                sources: vec![lowering::MirrorSource {
                    kind: Some(MK::PassiveRows(Box::new(lowering::PassiveRowPair {
                        upper: "u".into(),
                        lower: String::new(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }),
        "request.placed.bound_lines[0].mirror.sources[0].passive_rows.lower: empty"
    );
}

#[test]
fn bound_lines_reject_duplicate_canonical_positions_and_allow_distinct_coincident_lines() {
    use lowering::__buffa::oneof::bound_line::Source as S;
    use lowering::__buffa::oneof::line_term::Kind as TK;
    use lowering::__buffa::oneof::mirror_source::Kind as MK;

    let seg_term = |name: &str| lowering::LineTerm {
        kind: Some(TK::Segment(name.into())),
        ..Default::default()
    };
    let single =
        |label: &str, axis: lowering::LineAxis, at_nm: i64, seg: &str| lowering::BoundLine {
            label: label.into(),
            axis: EnumValue::from(axis),
            at_nm,
            source: Some(S::Single(Box::new(seg_term(seg)))),
            ..Default::default()
        };
    let mid =
        |label: &str, axis: lowering::LineAxis, at_nm: i64, a: &str, b: &str| lowering::BoundLine {
            label: label.into(),
            axis: EnumValue::from(axis),
            at_nm,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(seg_term(a)),
                second: MessageField::some(seg_term(b)),
                ..Default::default()
            }))),
            ..Default::default()
        };
    let mirror = |label: &str, axis: lowering::LineAxis, at_nm: i64, name: &str, srcs: Vec<MK>| {
        lowering::BoundLine {
            label: label.into(),
            axis: EnumValue::from(axis),
            at_nm,
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: name.into(),
                sources: srcs
                    .into_iter()
                    .map(|k| lowering::MirrorSource {
                        kind: Some(k),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    };

    // 1. Duplicate single segment under different labels -> rejected.
    let mut dup_single = request();
    placed(&mut dup_single).bound_lines = vec![
        single("first_alias", lowering::LineAxis::Y, 200, "w1"),
        single("second_alias", lowering::LineAxis::Y, 200, "w1"),
    ];
    let err = request_of_message(&dup_single).expect_err("duplicate single rejected");
    assert!(
        err.contains("request.placed.bound_lines")
            && err.contains("duplicate y position")
            && err.contains("'first_alias'")
            && err.contains("'second_alias'"),
        "unexpected error: {err}"
    );

    // 2. Reversed bisector operands under different labels -> rejected.
    let mut dup_mid = request();
    placed(&mut dup_mid).bound_lines = vec![
        mid("mid_ab", lowering::LineAxis::Y, 400, "s_a", "s_b"),
        mid("mid_ba", lowering::LineAxis::Y, 400, "s_b", "s_a"),
    ];
    let err = request_of_message(&dup_mid).expect_err("reversed midpoint rejected");
    assert!(
        err.contains("request.placed.bound_lines")
            && err.contains("duplicate y position")
            && err.contains("'mid_ab'")
            && err.contains("'mid_ba'"),
        "unexpected error: {err}"
    );

    // 2b. Self-bisector `midline(x, x)` collapses to single `x` -> rejected as duplicate.
    let mut dup_self_mid = request();
    placed(&mut dup_self_mid).bound_lines = vec![
        single("single_w1", lowering::LineAxis::Y, 200, "w1"),
        mid("self_mid_w1", lowering::LineAxis::Y, 200, "w1", "w1"),
    ];
    let err = request_of_message(&dup_self_mid).expect_err("self-bisector duplicate rejected");
    assert!(
        err.contains("request.placed.bound_lines")
            && err.contains("duplicate y position")
            && err.contains("'single_w1'")
            && err.contains("'self_mid_w1'"),
        "unexpected error: {err}"
    );

    // 3. Reordered / deduplicated mirror source sets under different labels/names -> rejected.
    let mut dup_mirror = request();
    placed(&mut dup_mirror).bound_lines = vec![
        mirror(
            "m1",
            lowering::LineAxis::Y,
            500,
            "alpha",
            vec![MK::RailRow("mid".into()), MK::Correspondence("sym".into())],
        ),
        mirror(
            "m2",
            lowering::LineAxis::Y,
            500,
            "beta",
            vec![
                MK::Correspondence("sym".into()),
                MK::RailRow("mid".into()),
                MK::RailRow("mid".into()),
            ],
        ),
    ];
    let err = request_of_message(&dup_mirror).expect_err("canonical mirror duplicate rejected");
    assert!(
        err.contains("request.placed.bound_lines")
            && err.contains("duplicate y position")
            && err.contains("'m1'")
            && err.contains("'m2'"),
        "unexpected error: {err}"
    );

    // 4. Distinct sources that happen to coincide at the same coordinate (and same node on
    //    different axes) MUST be permitted!
    let mut distinct = request();
    placed(&mut distinct).bound_lines = vec![
        single("w1_at_400", lowering::LineAxis::Y, 400, "w1"),
        single("w2_at_400", lowering::LineAxis::Y, 400, "w2"),
        mid("mid_at_400", lowering::LineAxis::Y, 400, "w1", "w2"),
        lowering::BoundLine {
            label: "node_x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 400,
            source: Some(S::Single(Box::new(lowering::LineTerm {
                kind: Some(TK::Node("p".into())),
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "node_y".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 400,
            source: Some(S::Single(Box::new(lowering::LineTerm {
                kind: Some(TK::Node("p".into())),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let decoded = request_of_message(&distinct).expect("distinct coincident lines permitted");
    assert_eq!(decoded.placed.bound_lines.len(), 5);

    // 5. Distinct coincident `PlacedLine` landmarks (two different rows at the
    //    same horizontal coordinate, and two distinct `source_id` landmarks on
    //    the exact same row/frame/coordinate, including inside midpoints and
    //    mirrors) MUST be permitted; duplicate `source_id` (even with different
    //    anchor spelling) MUST be rejected.
    let placed_term = |row: &str, frame: &str, q: i64, id: &str| lowering::LineTerm {
        kind: Some(TK::Placed(Box::new(lowering::PlacedLine {
            row: row.into(),
            frame: frame.into(),
            local_quarter_nm: q,
            source_id: id.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut distinct_placed = request();
    placed(&mut distinct_placed).bound_lines = vec![
        lowering::BoundLine {
            label: "row_u_x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term("row_u", "", 4000, "")))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "row_l_x".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term("row_l", "", 4000, "")))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "child1_same_row".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term(
                "row_u", "", 4000, "X1.clk",
            )))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "child2_same_row".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term(
                "row_u", "", 4000, "X2.clk",
            )))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "mid_child1".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(placed_term("row_u", "", 4000, "X1.clk")),
                second: MessageField::some(seg_term("w1")),
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "mid_child2".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(placed_term("row_u", "", 4000, "X2.clk")),
                second: MessageField::some(seg_term("w1")),
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "mirror_child1".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: "mx1".into(),
                sources: vec![lowering::MirrorSource {
                    kind: Some(MK::Placed(Box::new(lowering::PlacedLine {
                        row: "row_u".into(),
                        frame: String::new(),
                        local_quarter_nm: 4000,
                        source_id: "X1.sym".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "mirror_child2".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Mirror(Box::new(lowering::MirrorAxis {
                name: "mx2".into(),
                sources: vec![lowering::MirrorSource {
                    kind: Some(MK::Placed(Box::new(lowering::PlacedLine {
                        row: "row_u".into(),
                        frame: String::new(),
                        local_quarter_nm: 4000,
                        source_id: "X2.sym".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let decoded = request_of_message(&distinct_placed)
        .expect("distinct coincident placed lines must be permitted");
    assert_eq!(decoded.placed.bound_lines.len(), 8);

    // Same `source_id` under different anchor spellings -> duplicate rejected.
    let mut dup_id = request();
    placed(&mut dup_id).bound_lines = vec![
        lowering::BoundLine {
            label: "a".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term(
                "row_u", "", 4000, "X1.clk",
            )))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "b".into(),
            axis: EnumValue::from(lowering::LineAxis::X),
            at_nm: 1000,
            source: Some(S::Single(Box::new(placed_term("", "f0", 4000, "X1.clk")))),
            ..Default::default()
        },
    ];
    let err = request_of_message(&dup_id).expect_err("duplicate source_id rejected");
    assert!(
        err.contains("duplicate x position") && err.contains("'X1.clk'"),
        "unexpected error: {err}"
    );

    // Self-bisector `midline(w1, w1)` collapses to `Single(w1)` and collides with `midline(w1)`.
    let mut self_bisector = request();
    placed(&mut self_bisector).bound_lines = vec![
        lowering::BoundLine {
            label: "midline(w1)".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 500,
            source: Some(S::Single(Box::new(seg_term("w1")))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "midline(w1, w1)".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 500,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(seg_term("w1")),
                second: MessageField::some(seg_term("w1")),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let err = request_of_message(&self_bisector).expect_err("self-bisector duplicate rejected");
    assert!(
        err.contains("duplicate y position")
            && err.contains("midline(w1)")
            && err.contains("midline(w1, w1)"),
        "unexpected error: {err}"
    );

    // Reversed bisector `midline(w1, w2)` vs `midline(w2, w1)` collides cleanly.
    let mut rev_bisector = request();
    placed(&mut rev_bisector).bound_lines = vec![
        lowering::BoundLine {
            label: "midline(w1, w2)".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 500,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(seg_term("w1")),
                second: MessageField::some(seg_term("w2")),
                ..Default::default()
            }))),
            ..Default::default()
        },
        lowering::BoundLine {
            label: "midline(w2, w1)".into(),
            axis: EnumValue::from(lowering::LineAxis::Y),
            at_nm: 500,
            source: Some(S::Midpoint(Box::new(lowering::LineMidpoint {
                first: MessageField::some(seg_term("w2")),
                second: MessageField::some(seg_term("w1")),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let err = request_of_message(&rev_bisector).expect_err("reversed bisector duplicate rejected");
    assert!(
        err.contains("duplicate y position")
            && err.contains("midline(w1, w2)")
            && err.contains("midline(w2, w1)"),
        "unexpected error: {err}"
    );
}
