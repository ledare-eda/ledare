// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of rail_continues_test.py: a rail's landings as the
//! lowering takes them from a graph written by hand, on a tail's row above
//! its tap, placed from declarations: a pad that the rail holds, and a
//! wire that continues the rail beyond its end, on to a landing and from
//! there to the cell's edge, and what the lowering refuses of one.

use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::first;
use lowering_cases::request_testing::{boundary, pin, segment, via};
use lowering_rust_proto::ledare::lowering;

use crate::declared::{Nmos, block, declarations, ground, inout, taps, taps_of_rail, transistors};
use crate::{Placed, layerless, place};

/// The id of rail_continues_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.rail_continues_test.RailContinuesTest.",
            $name
        )
    };
}

/// The tap row's rail, as the rows name its pin.
pub const RAIL: &str = "taps.rail";

/// The tail's sources on vss, as the rows name their pins
/// (`tail.sources("vss", kind="sd")`).
pub const SOURCES: [&str; 7] = [
    "tail.vss.sd.9",
    "tail.vss.sd.10",
    "tail.vss.sd.11",
    "tail.vss.sd.12",
    "tail.vss.sd.13",
    "tail.vss.sd.14",
    "tail.vss.sd.15",
];

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let on = |graph: graph::Graph| first(layerless(placed().request(&graph, &[], &[])));
    vec![
        (
            id!("test_a_pad_that_the_rail_holds_needs_no_space_from_its_straps"),
            vec![on(strapped())],
        ),
        (
            id!("test_a_wire_continues_the_rail_on_from_one_that_does"),
            vec![on(continued(Side::LEFT))],
        ),
        (
            id!("test_it_goes_on_from_such_a_wire_only"),
            refused().into_iter().map(|(_, graph)| on(graph)).collect(),
        ),
        (
            id!("test_it_goes_on_one_way_from_a_wire_that_continues_the_rail"),
            vec![on(continued(Side::RIGHT))],
        ),
    ]
}

/// A tail, M0 of twelve fingers beside its diode, M5, of two, split about
/// the axis, above a tap of vss, on gf180mcuD.
pub fn placed() -> Placed {
    placed_on(taps("taps", "vss"))
}

/// The tail above a tap of vss whose rail is 1 um tall, more than a via's
/// pad.
pub fn placed_on_a_wide_rail() -> Placed {
    placed_on(taps_of_rail("taps", "vss", 1000))
}

fn placed_on(tap: placement_rust_proto::ledare::rows::DeclaredRow) -> Placed {
    let package = block(
        "rail_tail",
        "gf180mcuD",
        &[
            Nmos {
                name: "M0",
                width_nm: 24_000,
                length_nm: 1000,
                fingers: 12,
                pins: ["tail", "ibias", "vss", "vss"],
            },
            Nmos {
                name: "M5",
                width_nm: 4000,
                length_nm: 1000,
                fingers: 2,
                pins: ["ibias", "ibias", "vss", "vss"],
            },
        ],
        &[],
        &[inout("tail"), inout("ibias"), ground("vss")],
    );
    place(
        package,
        "gf180mcuD",
        declarations(
            vec![
                transistors("tail", &["M5", "M0"], Some(&["M0", "M5"]), "down"),
                tap,
            ],
            &[],
        ),
    )
}

/// A via at a pin of the rail up to the top edge on m2, and a strap from
/// each source down to another, with no order between them.
pub fn strapped() -> graph::Graph {
    let mut graph = graph::Graph::default();
    for (k, source) in SOURCES.iter().enumerate() {
        let (from, foot) = (format!("source{k}"), format!("foot{k}"));
        graph.nodes.push(pin(&from, source, NativeArea::OFF));
        graph.nodes.push(pin(&foot, RAIL, NativeArea::OFF));
        graph.segments.push(segment(
            &format!("strap{k}"),
            "m1",
            &from,
            &foot,
            Direction::DOWN,
            0,
            false,
        ));
    }
    graph.nodes.extend([
        pin("tap", RAIL, NativeArea::OFF),
        via("landing", "m1", "m2", Some("tap"), None),
        boundary("top", "m2", Side::TOP),
    ]);
    graph.segments.push(segment(
        "up",
        "m2",
        "landing",
        "top",
        Direction::UP,
        0,
        false,
    ));
    graph
}

/// The rail taken on to a landing beyond its left end, and on from there
/// to the cell's `side` edge, the port's pin the whole run, and a column up
/// from the landing to the top edge.
pub fn continued(side: Side) -> graph::Graph {
    let toward = if side == Side::LEFT {
        Direction::LEFT
    } else {
        Direction::RIGHT
    };
    graph::Graph {
        nodes: vec![
            pin("end", RAIL, NativeArea::OFF),
            via("landing", "m1", "m2", None, None),
            boundary("edge", "m1", side),
            boundary("top", "m2", Side::TOP),
        ],
        segments: vec![
            segment("to", "m1", "end", "landing", Direction::LEFT, 0, true),
            segment("on", "m1", "landing", "edge", toward, 0, true),
            segment("up", "m2", "landing", "top", Direction::UP, 0, false),
        ],
        exports: vec![graph::Export {
            net: "vss".into(),
            segment: "on".into(),
            run: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// What goes on from a wire that doesn't continue the rail, each with the
/// graph, in the test's order: a start that is no wire's end that
/// continues the rail; two that go on from one point; one on m2.
pub fn refused() -> Vec<(&'static str, graph::Graph)> {
    let graph = continued(Side::LEFT);
    let [to, on, up] = [0, 1, 2].map(|k| graph.segments[k].clone());
    let with = |segments: Vec<graph::Segment>| graph::Graph {
        segments,
        ..graph.clone()
    };
    let unmarked = graph::Segment {
        continues: false,
        ..to.clone()
    };
    let again = graph::Segment {
        name: "on.2".into(),
        ..on.clone()
    };
    let on_m2 = graph::Segment {
        layer: "m2".into(),
        ..on.clone()
    };
    vec![
        (
            "no wire's end",
            with(vec![unmarked, on.clone(), up.clone()]),
        ),
        (
            "two from one point",
            with(vec![to.clone(), on, up.clone(), again]),
        ),
        ("on m2", with(vec![to, on_m2, up])),
    ]
}

/// A via at a pin of the rail up to m2, whose run down to the bottom edge,
/// shorter the lower the via, pulls it down the rail: no Python test's,
/// a case of its own (commit 787f8d263), which no recording held.
pub fn pulled_down() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("tap", RAIL, NativeArea::OFF),
            via("landing", "m1", "m2", Some("tap"), None),
            boundary("bottom", "m2", Side::BOTTOM),
        ],
        segments: vec![segment(
            "down",
            "m2",
            "landing",
            "bottom",
            Direction::DOWN,
            0,
            false,
        )],
        ..Default::default()
    }
}
