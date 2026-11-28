//! The requests that the Python's tests wrote by hand as messages and
//! handed the program through lowered.py's `result_of`: the program's
//! refusal of an access whose landing names no node (assembled_test.py),
//! of a spacing past 64 bits (reading_test.py), of values past a 64-bit
//! type (past_64_bits_test.py), and of a waiver by paths of no recorded
//! group (matched_gates_test.py's `PlacedGatesTest`).

use buffa::MessageField;
use circuit_rust_proto::ledare::__buffa::oneof::module::Body;
use circuit_rust_proto::ledare::{Module, Netlist, Port, module, port};
use graph_rust_proto::ledare::routing as graph;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

use crate::request_testing::{descriptor, pin, rect, request_pin, shape};
use crate::{first, needed_room};

/// The hand-written drawing request's first request (testdata/drawing.txtpb),
/// its rules `pdk`'s, as each of the tests here read it.
fn drawing_first(pdk: &str) -> lowering::Request {
    crate::request_testing::first(pdk)
}

const ASSEMBLED: &str = "ledare.layout.routing.lowering.assembled_test.AccessTest.\
                         test_an_access_that_lands_on_no_node_is_refused";
const READING: &str = "ledare.layout.routing.lowering.reading_test.SpacingTest.\
                       test_a_first_request_of_a_spacing_past_64_bits_is_refused";
const HELD_WHATEVER: &str = "ledare.layout.routing.lowering.past_64_bits_test.ReviewTest.\
                             test_an_order_held_whatever_the_coordinates_is_refused";
const CANT_HOLD: &str = "ledare.layout.routing.lowering.past_64_bits_test.ReviewTest.\
                         test_an_order_that_cant_hold_is_refused";
const FRAMES: &str = "ledare.layout.routing.lowering.past_64_bits_test.FramesTest.\
                      test_the_reviews_requests_are_refused";
const EXTENT: &str = "ledare.layout.routing.lowering.past_64_bits_test.FillsAndProofTest.\
                      test_a_gap_whose_extent_passes_64_bits";
const WAIVER: &str = "ledare.layout.routing.lowering.matched_gates_test.PlacedGatesTest.\
                      test_the_program_refuses_a_waiver_by_paths_of_no_recorded_group";

/// Each case here by its Python test's id, with its requests in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (ASSEMBLED, assembled().into_iter().map(first).collect()),
        (READING, vec![first(reading())]),
        (HELD_WHATEVER, vec![first(orders("A", "B"))]),
        (CANT_HOLD, vec![first(orders("B", "A"))]),
        (
            FRAMES,
            [frames_across(), frames_edge()]
                .into_iter()
                .map(|rows| first(frames_request(rows)))
                .collect(),
        ),
        (
            EXTENT,
            extents()
                .into_iter()
                .flat_map(|(height, transposed)| {
                    let m = tall_request(height, transposed);
                    [first(m.clone()), needed_room(m)]
                })
                .collect(),
        ),
        (
            WAIVER,
            WAIVERS
                .iter()
                .map(|(members, _)| first(waiver(members)))
                .collect(),
        ),
    ]
}

/// An access `acc` from the pin `pin` that lands on `nowhere`, which no
/// node is, on the hand-written first request without its order of rows,
/// which the assembly refuses first.
fn access_request(pdk: &str, from: &str) -> lowering::Request {
    let mut m = drawing_first(pdk);
    let graph = m.graph.get_or_insert_default();
    graph.orders.clear();
    graph.accesses.push(graph::NativeAccess {
        name: "acc".into(),
        pin: from.into(),
        landing: "nowhere".into(),
        side: graph::native_access::Side::UP.into(),
        ..Default::default()
    });
    m
}

/// assembled_test.py's requests: an access from pin `pa`, on sky130A and
/// on gf180mcuD, and one from no pin of the routing, on sky130A.
pub fn assembled() -> Vec<lowering::Request> {
    vec![
        access_request("sky130A", "pa"),
        access_request("gf180mcuD", "pa"),
        access_request("sky130A", "nothing"),
    ]
}

/// reading_test.py's request: of the reading's spacing of x from vss,
/// unfinished, 2^62 times, beside a shape of vss drawn before the routing.
pub fn reading() -> lowering::Request {
    let mut m = drawing_first("sky130A");
    let placed = m.placed.get_or_insert_default();
    placed.frozen = false;
    placed
        .shapes
        .push(shape("m2", "vss", rect(2000, 0, 2400, 400)));
    m.circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default()
        .body = Some(Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into(), "vss".into()],
        ..Default::default()
    })));
    m.graph
        .get_or_insert_default()
        .spacings
        .push(graph::Spacing {
            name: "apart".into(),
            a: vec!["x".into()],
            b: vec!["vss".into()],
            times: 1 << 62,
            ..Default::default()
        });
    m
}

pub const MOST: i64 = i64::MAX;
pub const LEAST: i64 = i64::MIN;

/// A module of `name`, manufacturable, of the ports `ports`, each `INOUT`.
pub(crate) fn module_of(name: &str, ports: &[&str]) -> Module {
    Module {
        name: name.into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: (*p).into(),
                direction: port::Direction::INOUT.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A first request's circuit, of `module`, named as it is.
pub(crate) fn circuit(module: Module) -> lowering::Circuit {
    lowering::Circuit {
        name: module.name.clone(),
        module: MessageField::some(module),
        ..Default::default()
    }
}

/// An exported native pin and two fixed, layerless objects at either end
/// of 64 bits, `first` ordered left of `second`, on sky130A
/// (past_64_bits_test.py's `_orders`).
pub fn orders(before: &str, after: &str) -> lowering::Request {
    let mut m = lowering::Request {
        placed: MessageField::some(lowering::Placed::default()),
        completion: lowering::request::Completion::RULE.into(),
        rules: MessageField::some(descriptor("sky130A")),
        circuit: MessageField::some(circuit(module_of("review", &["a"]))),
        ..Default::default()
    };
    let graph = m.graph.get_or_insert_default();
    graph.nodes.push(pin("p", "p", graph::pin::NativeArea::OFF));
    graph.exports.push(graph::Export {
        net: "a".into(),
        segment: "p".into(),
        ..Default::default()
    });
    m.pins.push(request_pin(
        "p",
        shape("m1", "a", rect(-100, -100, 100, 100)),
    ));
    let objects = m.objects.get_or_insert_default();
    for (name, x0, x1) in [
        ("A", LEAST + 1000, LEAST + 2000),
        ("B", MOST - 1999, MOST - 999),
    ] {
        objects
            .objects
            .push(crate::request_testing::object(name, rect(x0, 0, x1, 100)));
    }
    m.graph
        .get_or_insert_default()
        .orders
        .push(graph::SpatialOrder {
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec![before.into(), after.into()],
            ..Default::default()
        });
    m
}

/// Two frames side by side, left and right, each of one row of its name,
/// 100 nm square, and an m1 shape that the row owns, aligned at their
/// tops, their gap free (past_64_bits_test.py's `_frames_rows`).
pub fn frames_rows() -> placed::Rows {
    let mut rows = placed::Rows::default();
    for (name, x) in [("left", 0), ("right", 1000)] {
        let envelope = rect(x, 0, x + 100, 100);
        rows.rows.push(placed::Row {
            name: name.into(),
            frame: name.into(),
            envelope: MessageField::some(envelope.clone()),
            ..Default::default()
        });
        let s = shape("m1", name, envelope.clone());
        rows.frames.push(placed::Frame {
            name: name.into(),
            rows: vec![name.into()],
            offset: x,
            envelope: MessageField::some(envelope.clone()),
            extent: MessageField::some(envelope),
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
        gap: Some(placed::__buffa::oneof::gap::Gap::AtLeast(0)),
        ..Default::default()
    });
    rows.align.get_or_insert_default().align = Some(placed::__buffa::oneof::align::Align::Side(
        placed::align::Side::TOP.into(),
    ));
    rows
}

/// The review's first request of frames: both copies of left's shape far
/// right, past 64 bits as far as the rules between them reach.
pub fn frames_across() -> placed::Rows {
    let mut across = frames_rows();
    across.frames[0].shapes[0].rect = MessageField::some(rect(MOST - 200, 0, MOST - 100, 100));
    across.shapes[0].rect = MessageField::some(rect(MOST - 200, 0, MOST - 100, 100));
    across
}

/// The review's second: right's row stood near the top of 64 bits, its
/// shape's edge past them.
pub fn frames_edge() -> placed::Rows {
    let mut edge = frames_rows();
    edge.rows[1].offset = MOST - 1002;
    edge.rows[1].envelope = MessageField::some(rect(1000, MOST - 1002, 1100, MOST - 902));
    let envelope = edge.rows[1].envelope.clone();
    edge.frames[1].envelope = envelope.clone();
    edge.frames[1].extent = envelope;
    edge.owners.truncate(1);
    edge.edges.push(placed::Edges {
        shape: 1,
        bottom: MessageField::some(placed::Edge {
            row: "right".into(),
            above: 2000,
            ..Default::default()
        }),
        top: MessageField::some(placed::Edge {
            row: "right".into(),
            above: 2100,
            ..Default::default()
        }),
        ..Default::default()
    });
    edge
}

/// A first request of `rows` alone, on sky130A
/// (past_64_bits_test.py's `_frames_request`).
pub fn frames_request(rows: placed::Rows) -> lowering::Request {
    lowering::Request {
        completion: lowering::request::Completion::RULE.into(),
        rules: MessageField::some(descriptor("sky130A")),
        circuit: MessageField::some(lowering::Circuit {
            name: "probe".into(),
            module: MessageField::some(Module {
                name: "probe".into(),
                ..Default::default()
            }),
            ..Default::default()
        }),
        graph: MessageField::some(graph::Graph::default()),
        placed: MessageField::some(lowering::Placed {
            native_rows: MessageField::some(rows),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The review's heights, each along y and along x: 2^63 - 8 nm of common
/// extent, within 64 bits, and 1000 nm more, past them.
pub fn extents() -> Vec<(i64, bool)> {
    let least = ((1i64 << 62) / 5) * 5;
    [least, least + 500]
        .into_iter()
        .flat_map(|height| [(height, false), (height, true)])
        .collect()
}

/// A review's request on sky130A: a wire up m1 from pin p to pin q,
/// `height` nm either side of the origin, beside metal of its net drawn
/// before the routing 100 nm to its right, joined to both pins;
/// `transposed`, a wire to the right and the metal above it
/// (past_64_bits_test.py's `_tall_request`).
pub fn tall_request(height: i64, transposed: bool) -> lowering::Request {
    let placed_at = |x0: i64, y0: i64, x1: i64, y1: i64| {
        if transposed {
            rect(y0, x0, y1, x1)
        } else {
            rect(x0, y0, x1, y1)
        }
    };
    let h = height;
    let mut module = module_of("review", &["x"]);
    module.body = Some(Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into()],
        ..Default::default()
    })));
    let mut m = lowering::Request {
        completion: lowering::request::Completion::RULE.into(),
        rules: MessageField::some(descriptor("sky130A")),
        circuit: MessageField::some(circuit(module)),
        ..Default::default()
    };
    let placed = m.placed.get_or_insert_default();
    for (x0, y0, x1, y1) in [
        (240, -h, 380, h),
        (0, -h, 380, -h + 140),
        (0, h - 140, 380, h),
    ] {
        placed
            .shapes
            .push(shape("m1", "x", placed_at(x0, y0, x1, y1)));
    }
    placed.extent = MessageField::some(placed_at(0, -h, 380, h));
    for (name, y0, y1) in [("p", -h, -h + 140), ("q", h - 140, h)] {
        m.pins.push(request_pin(
            name,
            shape("m1", "x", placed_at(0, y0, 140, y1)),
        ));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(pin(name, name, graph::pin::NativeArea::OFF));
    }
    m.graph
        .get_or_insert_default()
        .segments
        .push(crate::request_testing::segment(
            "wire",
            "m1",
            "p",
            "q",
            if transposed {
                graph::segment::Direction::RIGHT
            } else {
                graph::segment::Direction::UP
            },
            0,
            false,
        ));
    m.objects = MessageField::some(lowering::Objects::default());
    m
}

/// The waivers that matched_gates_test.py's `PlacedGatesTest` refuses: by
/// members' paths that name part of a recorded group, and that name
/// devices both ways, each with the words of its refusal, whole, where the
/// Python held a part of them.
pub const WAIVERS: [(&[&str], &str); 2] = [
    (
        &["XC/M1", "XC/M3"],
        "allow_unrelated_conductors('XC/M1', 'XC/M3', why=\"the parent's strap crosses\"): its \
         devices aren't all the members of one matched group of a block that the rows of cells \
         place that asks for no unrelated conductors (those that do: XC:M1/M2)",
    ),
    (
        &["XC/M1", "M2"],
        "allow_unrelated_conductors('XC/M1', 'M2', why=\"the parent's strap crosses\"): names M2 \
         by their names and XC/M1 by their paths, where a matched group is one block's, the \
         layout's own devices by their names or one placed block's by their paths",
    ),
];

/// The hand-written first request, unfinished and without its order, whose
/// rows record XC's group XC:M1/M2, with a waiver by `members`
/// (matched_gates_test.py's `_toy_first`, edited).
pub fn waiver(members: &[&str]) -> lowering::Request {
    let mut m = drawing_first("sky130A");
    m.placed.get_or_insert_default().frozen = false;
    m.graph.get_or_insert_default().orders.clear();
    let mut group = placed::MatchedGroup {
        group: "XC:M1/M2".into(),
        members: vec!["XC/M1".into(), "XC/M2".into()],
        no_unrelated_conductors: true,
        ..Default::default()
    };
    for (member, x) in [("XC/M1", 0), ("XC/M2", 1000)] {
        group.held.push(placed::MatchedMember {
            member: member.into(),
            nets: vec!["g".into(), "s".into(), "vss".into()],
            instance: "XC".into(),
            row: "upper".into(),
            channels: vec![rect(x, 200, x + 500, 700)],
            ..Default::default()
        });
    }
    m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default()
        .matched_groups
        .push(group);
    m.stated.push(Statement {
        kind: Some(Stated::AllowUnrelatedConductors(Box::new(
            cell_rust_proto::ledare::AllowUnrelatedConductors {
                members: members.iter().map(|&s| s.into()).collect(),
                why: "the parent's strap crosses".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    m
}

/// The hand-written first request on gf180mcuD with two accesses of one
/// name, from pa to v up, which the program's reading of the graph refuses
/// as malformed (graph_messages.rs's `check_graph`). lowered_test.py's
/// `test_a_graph_that_repeats_a_name_is_refused_in_the_conversions_words`
/// holds it of the Python's caller on the transition specimen, which
/// raises a LayoutError, as it holds the graph's other repeated names; the
/// lowering's crates held the others alone. A case of its own, which the
/// parity gate holds to no recording.
pub fn repeated_accesses() -> lowering::Request {
    let mut request = crate::request_testing::first("gf180mcuD");
    let access = graph::NativeAccess {
        name: "acc".into(),
        pin: "pa".into(),
        landing: "v".into(),
        side: graph::native_access::Side::UP.into(),
        ..Default::default()
    };
    if let Some(graph) = request.graph.as_option_mut() {
        graph.accesses = vec![access.clone(), access];
    }
    request
}
