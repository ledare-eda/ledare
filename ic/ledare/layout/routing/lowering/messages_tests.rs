//! The decoders' own cases, each refusal's words written here as the Python
//! gave them: of testdata/drawing.txtpb's drawing request, its first
//! request and its decision, and of testdata/rows.txtpb's rows, edited into
//! each kind of refusal (a message unset, an enum UNSPECIFIED or unknown, a
//! key or a member twice, a rectangle unset or empty, a source unknown,
//! what the statements', the graph's and the rows' own conversions refuse,
//! and what the lowering would misread), the first of two that the decoding
//! meets, and the edits that it takes; and the values that the written
//! messages give. message_cases_tests.rs holds the decoding to the
//! Python's on every edit of message_edits.py while the Python decoders
//! stand; these stay after them.

use buffa::{EnumValue, Message, MessageField};
use graph_rust_proto::ledare::routing::{Correspondence, Pair, Width};
use lowered_rows::{Edges, Kind, Role};
use lowering::cut_choice::Way as W;
use placed::{Gap, Reach};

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
            Ok(_) => panic!("case {i} taken, where the Python refuses it: {words}"),
            Err(refused) => assert_eq!(refused, words, "case {i}"),
        }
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
            Box::new(|m| m.circuit.get_or_insert_default().edges[1].edge = EnumValue::from(9)),
            "request.circuit.edges[1].edge: unknown value 9",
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
            Box::new(|m| {
                let edge = m.circuit.edges[0].clone();
                m.circuit.get_or_insert_default().edges.push(edge);
            }),
            "request.circuit.edges: 'a' comes twice",
        ),
        (
            Box::new(|m| placed(m).abutting.push(EnumValue::from(1))),
            "request.placed.abutting: 'top' comes twice",
        ),
        (
            Box::new(|m| {
                let position = m.placed.pin_positions[0].clone();
                placed(m).pin_positions.push(position);
            }),
            "request.placed.pin_positions: 'b' comes twice",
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
            Box::new(|m| m.stated[0] = Default::default()),
            "request.stated[0]: statement: its kind is unset",
        ),
    ];
    assert_refused(&request(), request_of_message, cases);
}

#[test]
fn the_first_request_refuses_after_its_graph_and_its_rows_what_they_refuse() {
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
fn the_first_request_refuses_the_first_refusal_that_the_python_meets() {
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
                let offset = decision(m).offsets[0].clone();
                decision(m).offsets.push(offset);
            }),
            "drawing.decision.offsets: '$row.upper' comes twice",
        ),
        (
            // Its vias sorted, which a Python set's repr orders by their
            // hashes.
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
            Box::new(|m| m.extent.get_or_insert_default().y1 = 1450),
            "drawing.extent: empty rectangle (-0.7, 1.45)-(0.7, 1.45) um",
        ),
    ];
    assert_refused(&written(), drawing_of_message, cases);
}

#[test]
fn the_drawing_request_refuses_the_first_refusal_that_the_python_meets() {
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
fn the_decoding_takes_what_the_lowering_reads_no_more_of() {
    let cases: Vec<(&str, Edit<lowering::Drawing>)> = vec![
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
    ];
    for (name, edit) in cases {
        let mut edited = written();
        edit(&mut edited);
        if let Err(refused) = drawing_of_message(&edited) {
            panic!("{name}: refused, where the Python takes it: {refused}");
        }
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
    let edges: Vec<(&str, Edge)> = r
        .circuit
        .edges
        .iter()
        .map(|(p, e)| (p.as_str(), *e))
        .collect();
    assert_eq!(edges, [("a", Edge::Left), ("b", Edge::Right)]);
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
    let positions: Vec<(&str, i64)> = p
        .pin_positions
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(positions, [("b", 400), ("a", -400)]);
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
    let offsets: Vec<(&str, i64)> = c.offsets.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(offsets, [("$row.upper", 1520), ("$frame.left", -4000)]);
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
                .map(|(forced, pairs)| (forced.len(), pairs.iter().map(Vec::len).collect()));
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
    let r = rows_messages::rows_of_message(&written_rows()).expect("the written rows");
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
            None
        ]
    );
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
}
