// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The request of matched_vias_test.py: the lowering's first vias above a
//! matched device's metal, beside a shield's gap, on rows placed from
//! declarations.

use cell_rust_proto::ledare::Shape;
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::request_testing::{boundary, pin, rect, segment, via};
use lowering_rust_proto::ledare::lowering;
use parameters_rust_proto::ledare::SingleCuts;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

use crate::declared::{
    Nmos, block, declarations, ground, inout, moderate_match, taps, transistors,
};
use crate::place;

const ID: &str = "ledare.layout.routing.lowering.matched_vias_test.ShieldsTest.\
                  test_matched_metal_keeps_out_of_a_shield_s_gap";

/// The case here by its Python test's id, with its request.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![(ID, vec![lowering_cases::first(matched_vias().request)])]
}

/// The case and what its test reads: the layout, the request, and the
/// shields of vss, of which the shield's check reads the pins (`landed`),
/// which shield b.
pub struct MatchedVias {
    pub placed: crate::Placed,
    pub request: lowering::Request,
    pub shields: Vec<Shape>,
}

/// A matched pair's strap of a, M1's, landed on by v, whose m2 track rises
/// beneath vss's m3, which shields b's m3 column beside it, 0.30 um off; v
/// stated at one cut, a's single cuts; an order keeps v above a's gate
/// head. On gf180mcuD, the pair 4 um wide and 1 um long above a tap of vss,
/// 1 um apart.
pub fn matched_vias() -> MatchedVias {
    let package = block(
        "kept",
        "gf180mcuD",
        &[
            Nmos {
                name: "M1",
                width_nm: 4000,
                length_nm: 1000,
                fingers: 1,
                pins: ["a", "a", "vss", "vss"],
            },
            Nmos {
                name: "M2",
                width_nm: 4000,
                length_nm: 1000,
                fingers: 1,
                pins: ["b", "b", "vss", "vss"],
            },
        ],
        &[moderate_match(&["M1", "M2"])],
        &[inout("a"), inout("b"), ground("vss")],
    );
    let mut placed = place(
        package,
        "gf180mcuD",
        declarations(
            vec![
                transistors("pair", &["M1", "M2"], None, "up"),
                taps("vss", "vss"),
            ],
            &[1000],
        ),
    );
    let graph = graph::Graph {
        nodes: vec![
            pin("h", "pair.a.sd.2", graph::pin::NativeArea::OFF),
            via("v", "m1", "m2", None, None),
            boundary("e", "m2", graph::boundary::Side::TOP),
        ],
        segments: vec![
            segment(
                "esc",
                "m1",
                "h",
                "v",
                graph::segment::Direction::UP,
                0,
                false,
            ),
            segment("s", "m2", "v", "e", graph::segment::Direction::UP, 0, false),
        ],
        orders: vec![graph::SpatialOrder {
            direction: graph::spatial_order::Direction::BOTTOM_TO_TOP.into(),
            items: vec!["native.pair.a.gate.0".into(), "v".into()],
            ..Default::default()
        }],
        accesses: vec![graph::NativeAccess {
            name: "acc".into(),
            pin: "h".into(),
            landing: "v".into(),
            side: graph::native_access::Side::UP.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    // The strap's pin, as the rows give it, which the shapes stand about.
    let strap = placed.pin("pair.a.sd.2");
    let x = (strap.x0 + strap.x1).div_euclid(2);
    let (low, high) = (strap.y0 + 755, strap.y1 + 105);
    let mut shields = Vec::new();
    for (x0, x1) in [(x - 1000, x + 150), (x + 1030, x + 2020)] {
        placed.draw("m3", "vss", rect(x0, low, x1, high));
        shields.push(crate::drawn("m3", "vss", rect(x0, low, x1, high)));
    }
    placed.draw("m3", "b", rect(x + 450, low, x + 730, high));
    let stated = vec![
        Statement {
            kind: Some(Stated::Shielded(Box::new(
                statements_rust_proto::ledare::Shielded {
                    net: "b".into(),
                    by: "vss".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        },
        Statement {
            kind: Some(Stated::SingleCuts(Box::new(SingleCuts {
                nets: vec!["a".into()],
                why: Some("a test's".into()),
                at: vec!["v".into()],
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let request = placed.request(&graph, &[], &stated);
    MatchedVias {
        placed,
        request,
        shields,
    }
}
