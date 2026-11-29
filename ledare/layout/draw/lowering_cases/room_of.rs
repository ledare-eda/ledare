// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of room_of_test.py's cases: the room of a failed
//! lowering, a request of its own, as the drawing asks it (draw_lowering's
//! `room_request_of`), on M1's row above M2's and vss's tap, whose gaps
//! the rows pin, too narrow for x's wide track that an order holds between
//! the two rows; the room at the layout's stated orders and at a stated
//! order that the completion holds by its own relation; and the room of a
//! conflict of the rows' offsets alone, of a row named y. Each test's
//! requests are those of its run here (`asked`), in the order that the
//! Python's test sent them, as lowered.py's error asked its room when the
//! test read it.

use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use circuit_rust_proto::ledare::Package;
use draw_lowering::{Refusal, Said};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::request_testing::{pin, segment, via};
use lowering_cases::{Given, first};
use lowering_rust_proto::ledare::lowering;
use placement_rust_proto::ledare::rows::StatedGap;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Ordered, Statement, ordered};

use crate::asked::Asked;
use crate::declared::{
    Nmos, block, declarations_stated, exact, ground, inout, least, taps, transistors,
};
use crate::single_cut_vias::state;
use crate::{Placed, blank_diagram, place, room_request};

/// The id of room_of_test.py's test `$name` of the class `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.room_of_test.",
            $class,
            ".",
            $name
        )
    };
}

/// The PDK of the cases but the stated order's.
pub const PDK: &str = "gf180mcuD";

/// The stated order's PDK.
pub const HELD_PDK: &str = "sky130A";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            id!("RoomOfTest", "test_the_errors_room_is_its_room_requests"),
            errors_room().asked,
        ),
        (
            id!(
                "RoomOfTest",
                "test_the_rows_at_the_rooms_gaps_hold_the_track_and_no_nearer"
            ),
            rows_at_gaps().asked,
        ),
        (
            id!(
                "RoomOfTest",
                "test_the_room_holds_the_orders_that_the_layout_states"
            ),
            layout_orders().asked,
        ),
        (
            id!(
                "RoomOfTest",
                "test_the_room_holds_a_stated_order_as_the_draw_pass_holds_it"
            ),
            held_order().asked,
        ),
        (
            id!(
                "RowNamedYTest",
                "test_a_row_named_y_is_no_coordinate_to_the_room"
            ),
            named_y().asked,
        ),
    ]
}

/// The room that `result`, `request`'s failure, asks, as the drawing asks
/// it, asked in `asked`.
fn room_asked(
    asked: &mut Asked,
    request: &lowering::Request,
    result: &lowering::Result,
) -> lowering::Room {
    let room = asked.ask(room_request(request, result));
    let Some(Given::Room(room)) = room.result else {
        panic!("a room: {room:?}");
    };
    *room
}

/// The track between the rows at their least, which fails there: its first
/// request and what it gave (`failed`, the test's `_failed`), the room that
/// its failure's request finds (`asked_room`), and the drawing's own failure
/// of it (draw_lowering's `failed_of`), which reports the room that it asks
/// in its words (`refusal`). The requests: the first, the room's, and the
/// room's that the failure asks.
pub struct ErrorsRoom {
    pub request: lowering::Request,
    pub failed: lowering::Result,
    pub asked_room: lowering::Room,
    pub refusal: Refusal,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn errors_room() -> ErrorsRoom {
    let mut asked = Asked::default();
    let request = failed();
    let result = asked.ask(first(request.clone()));
    let asked_room = room_asked(&mut asked, &request, &result);
    let at = placed(PDK, "upper", vec![exact(0), exact(0)]);
    let diagram = blank_diagram("rows");
    let said = Said {
        block: &at.inputs.package.top,
        name: "rows",
        path: diagram.as_os_str(),
        script: false,
    };
    let refusal = asked
        .sent_by(|| {
            draw_lowering::failed_of(
                &request,
                &result,
                Some(&at.inputs.declarations),
                &Expanded::default(),
                &said,
                &[],
            )
        })
        .unwrap_or_else(|stopped| panic!("the failure read: {}", stopped.failure.said()));
    ErrorsRoom {
        request,
        failed: result,
        asked_room,
        refusal,
        asked: asked.0,
    }
}

/// The room of the track's failure between the rows at their least, and
/// the track's first requests on the rows pinned at its gaps (`held`) and
/// a grid step nearer (`nearer`), in that order.
pub struct AtGaps {
    pub room: lowering::Room,
    pub held: lowering::Result,
    pub nearer: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn rows_at_gaps() -> AtGaps {
    let mut asked = Asked::default();
    let request = failed();
    let result = asked.ask(first(request.clone()));
    let room = room_asked(&mut asked, &request, &result);
    let least = least_of(&room);
    let grid = tech::Tech::new(lowering_cases::request_testing::descriptor(PDK))
        .expect("the rules")
        .grid();
    let held = asked.ask(first(at_gaps(&least)));
    let nearer = asked.ask(first(at_gaps(&[least[0] - grid, least[1]])));
    AtGaps {
        room,
        held,
        nearer,
        asked: asked.0,
    }
}

/// The least gaps of `room`, top to bottom.
pub fn least_of(room: &lowering::Room) -> Vec<i64> {
    room.gaps
        .as_option()
        .expect("the room's gaps")
        .gaps
        .iter()
        .map(|g| g.least)
        .collect()
}

/// The rooms of the track between the rows at their least, held there by
/// the graph's order (`by_graph`) and by the layout's statements
/// (`stated`): the two first requests, then the stated one's room and the
/// graph's, as the test read them.
pub struct Orders {
    pub by_graph: lowering::Room,
    pub stated: lowering::Room,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn layout_orders() -> Orders {
    let mut asked = Asked::default();
    let (failed, ordered) = (failed(), stated_orders());
    let of_failed = asked.ask(first(failed.clone()));
    let of_ordered = asked.ask(first(ordered.clone()));
    let stated = room_asked(&mut asked, &ordered, &of_ordered);
    let by_graph = room_asked(&mut asked, &failed, &of_failed);
    Orders {
        by_graph,
        stated,
        asked: asked.0,
    }
}

/// The room of the held order's track at the rows' least (`room`), and the
/// track's first request on the rows at its gaps (`drawn`).
pub struct Held {
    pub room: lowering::Room,
    pub drawn: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn held_order() -> Held {
    let mut asked = Asked::default();
    let request = held(None);
    let result = asked.ask(first(request.clone()));
    let room = room_asked(&mut asked, &request, &result);
    let drawn = asked.ask(first(held(Some(&least_of(&room)))));
    Held {
        room,
        drawn,
        asked: asked.0,
    }
}

/// The crossed rows' first requests, the upper row named upper and y
/// (`of_named`, `of_y`), and what their rooms' requests, of no crossings,
/// gave (`rooms`), in that order.
pub struct NamedY {
    pub of_named: lowering::Result,
    pub of_y: lowering::Result,
    pub rooms: [lowering::Result; 2],
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn named_y() -> NamedY {
    let mut asked = Asked::default();
    let (named, y) = (crossed("upper"), crossed("y"));
    let of_named = asked.ask(first(named.clone()));
    let of_y = asked.ask(first(y.clone()));
    let rooms = [
        asked.ask(crossed_room(&named, &of_named)),
        asked.ask(crossed_room(&y, &of_y)),
    ];
    NamedY {
        of_named,
        of_y,
        rooms,
        asked: asked.0,
    }
}

/// M1 above M2, each a diode of two fingers, x's and y's, on `pdk`, the
/// block `rows`.
fn rows_block(pdk: &str) -> Package {
    let diode = |name, net| Nmos {
        name,
        width_nm: 2000,
        length_nm: 1000,
        fingers: 2,
        pins: [net, net, "vss", "vss"],
    };
    block(
        "rows",
        pdk,
        &[diode("M1", "x"), diode("M2", "y")],
        &[],
        &[inout("x"), inout("y"), ground("vss")],
    )
}

/// M1's row `upper` above M2's, lower, and vss's tap, on `pdk`, `gaps`
/// apart (the test's `_placed`, and `_crossed`'s rows).
pub fn placed(pdk: &str, upper: &str, gaps: Vec<StatedGap>) -> Placed {
    place(
        rows_block(pdk),
        pdk,
        declarations_stated(
            vec![
                transistors(upper, &["M1"], None, "down"),
                transistors("lower", &["M2"], None, "up"),
                taps("vss", "vss"),
            ],
            gaps,
        ),
    )
}

fn pinned(gaps: &[i64]) -> Vec<StatedGap> {
    gaps.iter().map(|&nm| exact(nm)).collect()
}

fn order(direction: Order, items: &[&str], name: &str) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        name: name.into(),
        ..Default::default()
    }
}

fn width(nets: &[&str], nm: i64, layers: &[&str]) -> graph::Width {
    graph::Width {
        name: "wide".into(),
        nets: nets.iter().map(|&n| n.into()).collect(),
        nm,
        layers: layers.iter().map(|&l| l.into()).collect(),
        ..Default::default()
    }
}

/// A shape of `net`'s `layer`.
pub fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    lowering_cases::request_testing::shape(
        layer,
        net,
        RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        },
    )
}

/// x's m2 track w, 4 um wide, between two pins beyond the rows, which an
/// order holds between the upper row and the lower, where `ordered` (the
/// test's `GRAPH`, or `UNORDERED`), and the pins.
pub fn track(ordered: bool) -> (graph::Graph, Vec<(&'static str, Shape)>) {
    let graph = graph::Graph {
        nodes: vec![
            pin("w0", "w0", NativeArea::OFF),
            pin("w1", "w1", NativeArea::OFF),
        ],
        segments: vec![segment("w", "m2", "w0", "w1", Direction::RIGHT, 0, false)],
        orders: if ordered {
            vec![order(
                Order::TOP_TO_BOTTOM,
                &["row.upper", "w", "row.lower"],
                "",
            )]
        } else {
            Vec::new()
        },
        widths: vec![width(&["x"], 4000, &["m2"])],
        ..Default::default()
    };
    let pins = vec![
        ("w0", shape("m2", "x", -12000, -8000, -8000, 12000)),
        ("w1", shape("m2", "x", 8000, -8000, 12000, 12000)),
    ];
    (graph, pins)
}

/// The first request of `graph` on `placed` at `pins` alone, the rows'
/// objects its objects (`lowered.request_of(snapshot, graph, pins,
/// objects_of(native))`); one that the lowering may not widen where not
/// `widen`.
pub fn request(
    placed: &Placed,
    graph: &graph::Graph,
    pins: &[(&str, Shape)],
    widen: bool,
) -> lowering::Request {
    let mut request = placed.request(graph, &[], &[]);
    request.pins = pins
        .iter()
        .map(|(name, shape)| lowering_cases::request_testing::request_pin(name, shape.clone()))
        .collect();
    request.widen = widen;
    request
}

/// The track on the rows at their least, pinned, which can't hold there
/// (the test's `_failed`): its first request, which the lowering may not
/// widen.
pub fn failed() -> lowering::Request {
    at_gaps(&[0, 0])
}

/// The track on the rows at their least, pinned, at its first pin alone,
/// so that its second terminal is of no pin, which the lowering refuses
/// (results_messages_test.py's refusal): its first request, which the
/// lowering may not widen.
pub fn half_pinned() -> lowering::Request {
    let (graph, pins) = track(true);
    request(
        &placed(PDK, "upper", pinned(&[0, 0])),
        &graph,
        &pins[..1],
        false,
    )
}

/// The track on the rows pinned at `gaps`, which the lowering may not
/// widen.
pub fn at_gaps(gaps: &[i64]) -> lowering::Request {
    let (graph, pins) = track(true);
    request(&placed(PDK, "upper", pinned(gaps)), &graph, &pins, false)
}

/// The statement that `first` stands `relation` `second`, on `layers`
/// (statements.py's `order`).
pub fn stated_order(
    first: &str,
    second: &str,
    relation: ordered::Relation,
    layers: &[&str],
) -> Statement {
    Statement {
        kind: Some(Stated::Ordered(Box::new(Ordered {
            first: first.into(),
            second: second.into(),
            relation: relation.into(),
            layers: layers.iter().map(|&l| l.into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The track held between the rows at their least by the layout's
/// statements, w below the upper row and above the lower, in place of the
/// graph's order (the test's `STATED` and `UNORDERED`).
pub fn stated_orders() -> lowering::Request {
    let mut placed = placed(PDK, "upper", pinned(&[0, 0]));
    state(
        &mut placed,
        vec![
            stated_order("w", "row.upper", ordered::Relation::BELOW, &[]),
            stated_order("w", "row.lower", ordered::Relation::ABOVE, &[]),
        ],
    );
    let (graph, pins) = track(false);
    request(&placed, &graph, &pins, false)
}

/// x's m2 wire w from a's pin to the via n on n0's larger pad, 4 um to its
/// right, and y's via v at v0, above w's run but left of n's pad, which
/// the layout states w below on m2; and x's m3 track wide, 3 um wide, which
/// an order holds between the upper row and the lower, too narrow for it
/// at their least; neither keeping a second cut (the test's `HELD`,
/// `HELD_PINS` and `HELD_STATED`): on sky130A, the rows at `gaps`, at their
/// least where None, the first request, which the lowering may not widen.
pub fn held(gaps: Option<&[i64]>) -> lowering::Request {
    let mut placed = placed(HELD_PDK, "upper", pinned(gaps.unwrap_or(&[0, 0])));
    let single = Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["x".into(), "y".into()],
                why: Some("the test's subject is the room, not the cuts".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    state(
        &mut placed,
        vec![
            single,
            stated_order("w", "v", ordered::Relation::BELOW, &["m2"]),
        ],
    );
    let off = NativeArea::OFF;
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", off),
            pin("n0", "n0", off),
            via("n", "m1", "m2", Some("n0"), None),
            pin("v0", "v0", off),
            via("v", "m1", "m2", Some("v0"), None),
            pin("wide0", "wide0", off),
            pin("wide1", "wide1", off),
        ],
        segments: vec![
            segment("w", "m2", "a", "n", Direction::RIGHT, 0, false),
            segment("wide", "m3", "wide0", "wide1", Direction::RIGHT, 0, false),
        ],
        orders: vec![order(
            Order::TOP_TO_BOTTOM,
            &["row.upper", "wide", "row.lower"],
            "",
        )],
        widths: vec![width(&["x"], 3000, &["m3"])],
        ..Default::default()
    };
    let pins = vec![
        ("a", shape("m2", "x", -2500, -10080, -1500, -9920)),
        ("n0", shape("m2", "x", 3500, -10500, 4500, -9500)),
        ("v0", shape("m2", "y", -160, -9860, 160, -9540)),
        ("wide0", shape("m3", "x", -12000, -8000, -8000, 12000)),
        ("wide1", shape("m3", "x", 8000, -8000, 12000, 12000)),
    ];
    request(&placed, &graph, &pins, false)
}

/// The first request where an order stands the lower row's bound above the
/// upper row's, named `upper`, every gap free, which the rows' order rules
/// out, a conflict of the rows' offsets alone (the test's `_crossed`).
pub fn crossed(upper: &str) -> lowering::Request {
    let placed = placed(PDK, upper, vec![least(0), least(0)]);
    let (track, pins) = track(true);
    let row = format!("row.{upper}");
    let graph = graph::Graph {
        nodes: track.nodes,
        segments: track.segments,
        orders: vec![order(Order::TOP_TO_BOTTOM, &["row.lower", &row], "crossed")],
        ..Default::default()
    };
    request(&placed, &graph, &pins, true)
}

/// The room's request of `request`'s conflict, `result`, as the test built
/// it, of no crossings (`RoomRequest(request, conflict, orders,
/// frozenset())`): the drawing's, its crossings cleared.
pub fn crossed_room(
    request: &lowering::Request,
    result: &lowering::Result,
) -> lowering::LoweringRequest {
    let mut room = room_request(request, result);
    let Some(lowering::__buffa::oneof::lowering_request::Request::Room(asked)) =
        room.request.as_mut()
    else {
        panic!("a room's request");
    };
    asked.crossings.clear();
    room
}
