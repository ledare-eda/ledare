// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The request of site_bounds_test.py's `SiteBoundsTest`, on segment_cases.py's
//! bend: an m1-m2 via and an m2-m3 via at one m2 junction, both stated at
//! two cuts along y, whose m2 pads the drawing draws 380 nm wide. Its cases
//! of no rows are the lowering's cases' (routing/lowering/cases/no_rows.rs).

use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::first;
use lowering_cases::request_testing::{boundary, junction, pin, segment, via};
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts};

use crate::segment_cases::{Kind, Prepared, prepare};

const ID: &str = "ledare.layout.routing.lowering.site_bounds_test.SiteBoundsTest.\
                  test_an_edge_holds_the_pads_that_the_ways_taken_draw";

/// The case here by its Python test's id, with its request.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![(ID, vec![first(junction_case().1)])]
}

/// The bend on gf180mcuD, and the request of its junction's vias, both
/// stated at two cuts along y, from R0's a on m1 to m3, which runs to the
/// cell's right edge (the test's `junction`).
pub fn junction_case() -> (Prepared, lowering::Request) {
    let case = prepare("gf180mcuD", Kind::Bend);
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "R0.a", NativeArea::OFF),
            junction("j", "m2", false),
            via("v1", "m1", "m2", Some("j"), None),
            via("v2", "m2", "m3", Some("j"), None),
            boundary("e", "m3", Side::RIGHT),
        ],
        segments: vec![
            segment("rise", "m1", "a", "v1", Direction::UP, 0, false),
            segment("out", "m3", "v2", "e", Direction::RIGHT, 0, false),
        ],
        exports: vec![graph::Export {
            net: "link".into(),
            segment: "rise".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let two = Statement {
        kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
            at: vec!["v1".into(), "v2".into()],
            along: two_cuts::Axis::Y.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let request = case.request(&graph, None, &[two]);
    (case, request)
}
