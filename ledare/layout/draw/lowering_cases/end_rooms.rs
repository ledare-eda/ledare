// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of the old end_rooms_test.py's cases on segment_cases.py's
//! specimens: `three_vias` mirrored, whose images keep mirrored rooms,
//! stated as `Layout.state` states on the placed rows (`state`); and two
//! pads of m1 above the bend's rows, joined on m2 with no boundary, whose
//! rooms the box that a later lowering reads holds. Its cases of pins
//! alone, no rows, are the lowering's cases' (routing/lowering/cases/
//! end_rooms.rs).

use cell_rust_proto::ledare::Rect as RectMessage;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::end_rooms::{no_end_pads, released};
use lowering_cases::first;
use lowering_cases::request_testing::{pin, request_pin, segment, via};
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::Statement;

use crate::Placed;
use crate::segment_cases::{Kind, Prepared, prepare, three_vias};
use crate::single_cut_vias::state;

/// The id of the old end_rooms_test.py's test `$name` of the class `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.end_rooms_test.",
            $class,
            ".",
            $name
        )
    };
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            id!(
                "EndRoomsTest",
                "test_images_keep_mirrored_rooms_and_no_second_cut_is_lost"
            ),
            [vec![], vec![released()], unalike(), alike()]
                .into_iter()
                .map(|stated| first(images(stated).1))
                .collect(),
        ),
        (
            id!(
                "BoxWithoutBoundaryTest",
                "test_the_cells_box_holds_the_rooms_where_no_boundary_reaches"
            ),
            vec![first(boxed().1)],
        ),
    ]
}

/// The mirror images' releases on unalike metals: vp's on m2, vq's on m3.
pub fn unalike() -> Vec<Statement> {
    vec![
        no_end_pads(&[], &["m2"], &["vp"], "the m2 of vp"),
        no_end_pads(&[], &["m3"], &["vq"], "the m3 of vq"),
    ]
}

/// The mirror images' releases alike, each by a statement of its own, both
/// on m2.
pub fn alike() -> Vec<Statement> {
    vec![
        no_end_pads(&[], &["m2"], &["vp"], "the m2 of vp"),
        no_end_pads(&[], &["m2"], &["vq"], "the m2 of vq"),
    ]
}

/// `three_vias` on gf180mcuD mirrored about x = 0, stated `stated` at
/// once where it states any (the test's `drawn`): the specimen and the
/// request of its graph.
pub fn images(stated: Vec<Statement>) -> (Prepared, lowering::Request) {
    let (mut case, graph) = three_vias("gf180mcuD", true);
    if !stated.is_empty() {
        state(&mut case.placed, stated);
    }
    let request = case.request(&graph, None, &[]);
    (case, request)
}

/// The extent of `placed`'s snapshot, as a lowering reads it
/// (`layout.snapshot().extent`): that of a request of no graph.
pub fn extent(placed: &Placed) -> RectMessage {
    let request = placed.request_of(&graph::Graph::default(), Vec::new(), None, &[]);
    request
        .placed
        .as_option()
        .and_then(|p| p.extent.as_option())
        .cloned()
        .expect("the snapshot's extent")
}

/// Two m1 pads of link 4 um above everything that the bend's rows on
/// gf180mcuD draw, 4 um apart, each with an m1-m2 via on it, joined on m2
/// by a run along x, and no boundary (the test's
/// `test_the_cells_box_holds_the_rooms_where_no_boundary_reaches`): the
/// specimen and the request.
pub fn boxed() -> (Prepared, lowering::Request) {
    let mut case = prepare("gf180mcuD", Kind::Bend);
    let y = extent(&case.placed).y1 + 4000;
    let mut pins = Vec::new();
    for (name, x) in [("p", 0), ("q", 4000)] {
        let r = geometry::Rect::centered(x, y, 380, 380).expect("a pad");
        let shape = case.placed.draw(
            "m1",
            "link",
            RectMessage {
                x0: r.x0,
                y0: r.y0,
                x1: r.x1,
                y1: r.y1,
                ..Default::default()
            },
        );
        pins.push(request_pin(name, shape));
    }
    let graph = graph::Graph {
        nodes: vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m1", "m2", Some("q"), None),
        ],
        segments: vec![segment(
            "link.run",
            "m2",
            "vp",
            "vq",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    };
    let request = case.placed.request_of(&graph, pins, None, &[]);
    (case, request)
}
