// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering requests and production drawer diagnostics of
//! `ledare/layout/stick/cases/room_test.py`'s three direct-`apply_lowering`
//! `RoomTest` cases on `landings/track`: a conflict across x says nothing of
//! the rows (`NoRoom`), a conflict that no gaps fix says so, and on free gaps
//! the error leads with what no gaps fix (`draw_lowering::failed_of`).

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows::contact;
use rows_cases::layerless;

use crate::stick_frames_rooms::no_end_pads_message;
use crate::stick_schematics::landings_track;
use crate::{StickPrepared, at_gaps};

fn prepared_track(gaps: &[Option<i64>]) -> StickPrepared {
    let placing = at_gaps(gaps);
    let mut prep = StickPrepared::prepare(&landings_track(), "gf180mcuD", Some(&placing));
    prep.state(&[no_end_pads_message("the test's subject isn't the rooms")]);
    prep
}

fn tail_sd_sources(prep: &StickPrepared) -> Vec<String> {
    let placed = prep.rows();
    let rows = placed.rows.as_option().expect("rows");
    let tail = &rows.rows[1];
    tail.contacts
        .iter()
        .filter(|c| {
            c.kind.as_known() == Some(contact::Kind::SD)
                && c.shape.as_option().is_some_and(|s| s.net == "tail")
        })
        .map(|c| c.name.clone())
        .collect()
}

fn order(direction: Order, items: &[&str], name: &str) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        name: name.into(),
        ..Default::default()
    }
}

fn within_graph(prep: &StickPrepared) -> graph::Graph {
    let sources = tail_sd_sources(prep);
    let source = &sources[0];
    let placed = prep.rows();
    let tail_name = &placed.rows.as_option().expect("rows").rows[1].name;
    let obstacle = format!("row.{tail_name}");
    graph::Graph {
        nodes: vec![
            lowering_cases::request_testing::pin("pin", source, NativeArea::OFF),
            lowering_cases::request_testing::via("via", "m1", "m2", Some("pin"), None),
            lowering_cases::request_testing::junction("end", "m2", false),
        ],
        segments: vec![lowering_cases::request_testing::segment(
            "stub",
            "m2",
            "via",
            "end",
            Direction::RIGHT,
            0,
            false,
        )],
        orders: vec![order(Order::BOTTOM_TO_TOP, &[&obstacle, "via"], "above")],
        ..Default::default()
    }
}

/// Runs `first`, whose failure asks for a room, and passes the failed
/// outcome through production `draw_lowering::failed_of`, exercising
/// `lowering.rs`'s pinned vs. free-gaps room handling and `Lead::Rows`
/// selection.
fn conflict_and_refusal(
    prep: &StickPrepared,
    req: lowering::Request,
) -> (lowering::Result, draw_lowering::Refusal) {
    let first_msg = first(req.clone());
    let first_res = result_of(&first_msg);
    // The failure asks for a room, as `failed_of` asks it.
    StickPrepared::room_request(&req, &first_res);
    let refusal = draw_lowering::failed_of(
        &req,
        &first_res,
        None,
        &Expanded::default(),
        &prep.said(),
        &[],
    )
    .unwrap_or_else(|r| panic!("failed_of refused: {}", r.failure.said()));
    (first_res, refusal)
}

/// Two vias at the tail's outer drains, the right ordered left of the left.
pub fn conflict_across_x() -> (lowering::Result, draw_lowering::Refusal) {
    let prep = prepared_track(&[Some(0), Some(0)]);
    let sources = tail_sd_sources(&prep);
    let left = &sources[0];
    let right = sources.last().expect("right drain");
    let graph = graph::Graph {
        nodes: vec![
            lowering_cases::request_testing::pin("left_pin", left, NativeArea::OFF),
            lowering_cases::request_testing::via("left_via", "m1", "m2", Some("left_pin"), None),
            lowering_cases::request_testing::pin("right_pin", right, NativeArea::OFF),
            lowering_cases::request_testing::via("right_via", "m1", "m2", Some("right_pin"), None),
        ],
        segments: vec![lowering_cases::request_testing::segment(
            "link",
            "m2",
            "left_via",
            "right_via",
            Direction::RIGHT,
            0,
            false,
        )],
        orders: vec![order(
            Order::LEFT_TO_RIGHT,
            &["right_via", "left_via"],
            "crossed",
        )],
        ..Default::default()
    };
    let req = layerless(prep.first_request(Some(&graph)));
    conflict_and_refusal(&prep, req)
}

/// A via on the tail's drain ordered above the tail's own bound, on pinned
/// `(0, 0)` gaps.
pub fn where_no_gaps_would_do() -> (lowering::Result, draw_lowering::Refusal) {
    let prep = prepared_track(&[Some(0), Some(0)]);
    let graph = within_graph(&prep);
    let req = layerless(prep.first_request(Some(&graph)));
    conflict_and_refusal(&prep, req)
}

/// The same conflict on free `(None, None)` gaps and on pinned `(0, 0)` gaps.
pub fn on_free_gaps() -> Vec<(bool, lowering::Result, draw_lowering::Refusal)> {
    [([None, None], true), ([Some(0), Some(0)], false)]
        .into_iter()
        .map(|(gaps, leads)| {
            let prep = prepared_track(&gaps);
            let graph = within_graph(&prep);
            let req = layerless(prep.first_request(Some(&graph)));
            let (first_res, refusal) = conflict_and_refusal(&prep, req);
            (leads, first_res, refusal)
        })
        .collect()
}
