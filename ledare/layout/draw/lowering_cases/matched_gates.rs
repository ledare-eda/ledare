//! The cases of `ledare/layout/routing/lowering/matched_gates_test.py` built
//! in Rust (proposals/layout_in_rust.md, step 17k):
//!
//! - `LoweringTest` (2 cases, both PDKs): keeping a free column off a matched
//!   group's gates, and refusing a fixed column over a gate;
//! - `MatchingTest` (1 recorded case, both PDKs): matching check's `same metal`
//!   report on the finished cell with and without `same_metal`;
//! - `BranchTest` (2 cases, gf180mcuD): keeping a track along the gates below
//!   or above them, and keeping a via pad on a side of each gate;
//! - `EqualTest` (8 cases, gf180mcuD): equal metal coverage placement,
//!   pinned-gap crossings kept off in solve and room, reported room with
//!   explicit orders and crossings, decide-pass crossings in room and failed
//!   decide-pass room, unmatchable shares conflict, and track covering all
//!   gates alike;
//! - `KeepOffTest` (3 cases, both PDKs): `no unrelated conductors` keep-off,
//!   fixed-column conflict, and `allow_unrelated_conductors` waiver reported by
//!   `matching_check::report`;
//! - `PlacedGatesTest` (1 recorded case, both PDKs): lowering and `finish`
//!   refusing the same pre-routing `m1` shape over `M1`'s first gate.
//!
//! Each case returns both its domain results for `matched_gates_tests.rs` and
//! its exact `asked` sequence of `LoweringRequest`s, as its parity gate held them.

pub mod matched_pair;

use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use draw_lowering::{Refusal, Said};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::same_metal::Coverage as GraphCoverage;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as OrderDirection;
use lowering_cases::request_testing::{pin, request_pin, segment, via};
use lowering_cases::{Given, first, needed_room};
use lowering_rust_proto::ledare::lowering;
use rows_cases::asked::Asked;
use rows_cases::single_cut_vias::state;
use rows_cases::{Placed, blank_diagram};
use statements_rust_proto::ledare::Statement;

use crate::matched_pair::{
    PDKS, WHY, allow_unrelated_conductors, gates, graph_same_metal_of, kept_statement,
    matched_fixed_graph, matched_free_graph, off_same_metal, placed_drawn_cuts, placed_two_frames,
    placed_unrelated, shape,
};

macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.matched_gates_test.",
            $class,
            ".",
            $name
        )
    };
}

/// Every ported 17k case by its Python test id, with its requests in order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            id!(
                "LoweringTest",
                "test_the_lowering_keeps_a_column_off_the_gates"
            ),
            lowering_keeps_column_off_gates().asked,
        ),
        (
            id!(
                "LoweringTest",
                "test_a_column_that_no_place_keeps_off_names_the_conflict"
            ),
            lowering_fixed_column_conflict().asked,
        ),
        (
            id!(
                "MatchingTest",
                "test_the_drawn_cell_meets_the_matching_tests_same_metal"
            ),
            matching_same_metal().asked,
        ),
        (
            id!(
                "BranchTest",
                "test_a_track_along_the_gates_stands_below_or_above_them"
            ),
            branch_track_along_gates().asked,
        ),
        (
            id!("BranchTest", "test_a_pad_stands_on_a_side_of_each_gate"),
            branch_pad_beside_gate().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_the_solve_places_a_column_for_the_same_share"
            ),
            equal_column_same_share().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_a_crossing_that_only_pinned_gaps_prove_is_kept_off"
            ),
            equal_pinned_crossing_kept_off().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_the_room_keeps_off_a_crossing_that_only_pinned_gaps_prove"
            ),
            equal_room_keeps_off_pinned_crossing().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove"
            ),
            equal_reported_room_keeps_off_pinned_crossing().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_the_room_finds_the_crossings_that_the_decide_pass_finds"
            ),
            equal_room_finds_decide_crossings().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_a_failed_decide_pass_reports_the_room_by_its_crossings"
            ),
            equal_failed_decide_reports_room_by_crossings().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_shares_that_no_place_matches_name_the_conflict"
            ),
            equal_unmatchable_shares_conflict().asked,
        ),
        (
            id!(
                "EqualTest",
                "test_a_track_along_every_members_gates_covers_them_alike"
            ),
            equal_track_covers_alike().asked,
        ),
        (
            id!(
                "KeepOffTest",
                "test_other_nets_routing_stays_off_the_gates_within_the_rule"
            ),
            keep_off_stays_within_rule().asked,
        ),
        (
            id!(
                "KeepOffTest",
                "test_a_column_that_no_place_keeps_off_names_the_conflict"
            ),
            keep_off_fixed_column_conflict().asked,
        ),
        (
            id!(
                "KeepOffTest",
                "test_the_waiver_lets_the_routing_cross_and_is_reported"
            ),
            keep_off_waiver_lets_crossing_and_reported().asked,
        ),
        (
            id!(
                "PlacedGatesTest",
                "test_the_lowering_and_finish_refuse_one_fixture"
            ),
            placed_gates_lowering_and_finish_refuse_one_fixture().asked,
        ),
    ]
}

// ---------------------------------------------------------------------------
// Shared builders matching `matched_gates_test.py`

fn column_request_on(
    mut placed: Placed,
    mut graph: graph::Graph,
    stated: &[Statement],
) -> (Placed, lowering::Request) {
    if !stated.is_empty() {
        state(&mut placed, stated.to_vec());
    }
    graph.same_metals = stated.iter().map(graph_same_metal_of).collect();
    let request = placed.request(&graph, &[], &[]);
    (placed, request)
}

fn column_request(
    pdk: &str,
    graph: graph::Graph,
    stated: &[Statement],
) -> (Placed, lowering::Request) {
    column_request_on(placed_drawn_cuts(pdk, true), graph, stated)
}

fn lowered_custom(
    pdk: &str,
    mut graph: graph::Graph,
    pins: Vec<(&str, Shape)>,
    coverage: Option<GraphCoverage>,
) -> (Placed, lowering::Request) {
    let placed = placed_drawn_cuts(pdk, true);
    graph.same_metals = coverage.into_iter().map(off_same_metal).collect();
    let req_pins = pins
        .into_iter()
        .map(|(name, s)| request_pin(name, s))
        .collect();
    let request = placed.request_of(&graph, req_pins, None, &[]);
    (placed, request)
}

fn track_graph() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("west", "west", NativeArea::OFF),
            pin("east", "east", NativeArea::OFF),
        ],
        segments: vec![segment(
            "track",
            "m2",
            "west",
            "east",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    }
}

fn track_pins(high: i64) -> Vec<(&'static str, Shape)> {
    vec![
        ("west", shape("m2", "x", -4500, 4100, -4000, high)),
        ("east", shape("m2", "x", 4000, 4100, 4500, high)),
    ]
}

fn pad_graph() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("v", "m2", "m3", Some("p"), None),
        ],
        segments: vec![segment("rise", "m3", "v", "q", Direction::UP, 0, false)],
        ..Default::default()
    }
}

fn pad_pins(right: i64) -> Vec<(&'static str, Shape)> {
    vec![
        ("p", shape("m2", "x", 0, 4300, right, 4900)),
        ("q", shape("m3", "x", 0, 7000, right, 7600)),
    ]
}

fn fixed_pad_pins() -> Vec<(&'static str, Shape)> {
    vec![
        ("p", shape("m2", "x", 0, 4300, 2000, 4580)),
        ("q", shape("m3", "x", 0, 7000, 2000, 7600)),
    ]
}

fn columns_graph() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("pa", "pa", NativeArea::OFF),
            pin("qa", "qa", NativeArea::OFF),
            pin("pb", "pb", NativeArea::OFF),
            pin("qb", "qb", NativeArea::OFF),
        ],
        segments: vec![
            segment("a", "m3", "pa", "qa", Direction::UP, 0, false),
            segment("b", "m3", "pb", "qb", Direction::UP, 0, false),
        ],
        ..Default::default()
    }
}

fn columns_pins(b0: i64, b1: i64) -> Vec<(&'static str, Shape)> {
    let placed = placed_drawn_cuts("gf180mcuD", true);
    let pair = placed
        .row("pair")
        .envelope
        .into_option()
        .expect("pair envelope");
    let (below0, below1) = (pair.y0, pair.y0 + 280);
    let (above0, above1) = (pair.y1 - 300, pair.y1);
    assert!(below0 < 4040 && 5040 <= above0, "{pair:?}");
    vec![
        ("pa", shape("m3", "x", -2500, below0, -2220, below1)),
        ("qa", shape("m3", "x", -2500, above0, -2220, above1)),
        ("pb", shape("m3", "x", b0, below0, b1, below1)),
        ("qb", shape("m3", "x", b0, above0, b1, above1)),
    ]
}

fn absolute_pins() -> Vec<(&'static str, Shape)> {
    [
        ("pa", -2500, 3000),
        ("qa", -2500, 6000),
        ("pb", 800, 3000),
        ("qb", 800, 6000),
    ]
    .into_iter()
    .map(|(name, x0, y0)| (name, shape("m3", "x", x0, y0, x0 + 2200, y0 + 600)))
    .collect()
}

/// A failed first request with the refusal produced by `draw_lowering::failed_of`
/// (which asks the room request and combines the conflict and room text via the
/// production formatter).
pub struct ConflictRun {
    pub placed: Placed,
    pub first_result: lowering::Result,
    pub refusal: Refusal,
}

fn ask_conflict(asked: &mut Asked, placed: Placed, request: lowering::Request) -> ConflictRun {
    let first_result = asked.ask(first(request.clone()));
    let diagram = blank_diagram("matched_gates");
    let said = Said {
        block: &placed.inputs.package.top,
        name: "matched_gates",
        path: diagram.as_os_str(),
        script: false,
    };
    let refusal = asked
        .sent_by(|| {
            draw_lowering::failed_of(
                &request,
                &first_result,
                None,
                &Expanded::default(),
                &said,
                &[],
            )
        })
        .unwrap_or_else(|stopped| panic!("the failure read: {}", stopped.failure.said()));
    ConflictRun {
        placed,
        first_result,
        refusal,
    }
}

// ---------------------------------------------------------------------------
// LoweringTest (2 cases)

pub struct ColumnOffGates {
    pub runs: Vec<(&'static str, Placed, Placed)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn lowering_keeps_column_off_gates() -> ColumnOffGates {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    let kept_stmt = kept_statement();
    for pdk in PDKS {
        let (mut plain, plain_req) = column_request(pdk, matched_free_graph(), &[]);
        let plain_res = asked.ask(first(plain_req));
        plain.apply(&plain_res);

        let (mut kept, kept_req) =
            column_request(pdk, matched_free_graph(), std::slice::from_ref(&kept_stmt));
        let kept_res = asked.ask(first(kept_req));
        kept.apply(&kept_res);

        runs.push((pdk, plain, kept));
    }
    ColumnOffGates {
        runs,
        asked: asked.0,
    }
}

pub struct FixedColumnConflict {
    pub runs: Vec<(&'static str, ConflictRun)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn lowering_fixed_column_conflict() -> FixedColumnConflict {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    let kept_stmt = kept_statement();
    for pdk in PDKS {
        let (placed, request) =
            column_request(pdk, matched_fixed_graph(), std::slice::from_ref(&kept_stmt));
        let run = ask_conflict(&mut asked, placed, request);
        runs.push((pdk, run));
    }
    FixedColumnConflict {
        runs,
        asked: asked.0,
    }
}

// ---------------------------------------------------------------------------
// BranchTest (2 cases)

pub struct BranchRun {
    pub unstated: Placed,
    pub stated: Placed,
    pub conflict: ConflictRun,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn branch_track_along_gates() -> BranchRun {
    let mut asked = Asked::default();
    let (mut unstated, req0) = lowered_custom("gf180mcuD", track_graph(), track_pins(6500), None);
    let res0 = asked.ask(first(req0));
    unstated.apply(&res0);

    let (mut stated, req1) = lowered_custom(
        "gf180mcuD",
        track_graph(),
        track_pins(6500),
        Some(GraphCoverage::NONE),
    );
    let res1 = asked.ask(first(req1));
    stated.apply(&res1);

    let (placed2, req2) = lowered_custom(
        "gf180mcuD",
        track_graph(),
        track_pins(5100),
        Some(GraphCoverage::NONE),
    );
    let conflict = ask_conflict(&mut asked, placed2, req2);

    BranchRun {
        unstated,
        stated,
        conflict,
        asked: asked.0,
    }
}

pub fn branch_pad_beside_gate() -> BranchRun {
    let mut asked = Asked::default();
    let (mut unstated, req0) = lowered_custom("gf180mcuD", pad_graph(), pad_pins(2000), None);
    let res0 = asked.ask(first(req0));
    unstated.apply(&res0);

    let (mut stated, req1) = lowered_custom(
        "gf180mcuD",
        pad_graph(),
        pad_pins(2000),
        Some(GraphCoverage::NONE),
    );
    let res1 = asked.ask(first(req1));
    stated.apply(&res1);

    let (placed2, req2) = lowered_custom(
        "gf180mcuD",
        pad_graph(),
        pad_pins(1300),
        Some(GraphCoverage::NONE),
    );
    let conflict = ask_conflict(&mut asked, placed2, req2);

    BranchRun {
        unstated,
        stated,
        conflict,
        asked: asked.0,
    }
}

// ---------------------------------------------------------------------------
// EqualTest (8 cases)

pub struct EqualColumnsRun {
    pub plain: Placed,
    pub equal: Placed,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_column_same_share() -> EqualColumnsRun {
    let mut asked = Asked::default();
    let pins = columns_pins(0, 3000);
    let (mut plain, req0) = lowered_custom("gf180mcuD", columns_graph(), pins.clone(), None);
    let res0 = asked.ask(first(req0));
    plain.apply(&res0);

    let (mut equal, req1) = lowered_custom(
        "gf180mcuD",
        columns_graph(),
        pins,
        Some(GraphCoverage::EQUAL),
    );
    let res1 = asked.ask(first(req1));
    equal.apply(&res1);

    EqualColumnsRun {
        plain,
        equal,
        asked: asked.0,
    }
}

pub struct SingleAppliedRun {
    pub placed: Placed,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_pinned_crossing_kept_off() -> SingleAppliedRun {
    let mut asked = Asked::default();
    let (mut placed, req) = lowered_custom(
        "gf180mcuD",
        columns_graph(),
        absolute_pins(),
        Some(GraphCoverage::EQUAL),
    );
    let res = asked.ask(first(req));
    placed.apply(&res);
    SingleAppliedRun {
        placed,
        asked: asked.0,
    }
}

pub struct NeededRoomRun {
    pub room_result: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_room_keeps_off_pinned_crossing() -> NeededRoomRun {
    let mut asked = Asked::default();
    let (_, req) = lowered_custom(
        "gf180mcuD",
        columns_graph(),
        absolute_pins(),
        Some(GraphCoverage::EQUAL),
    );
    let room_result = asked.ask(needed_room(req));
    NeededRoomRun {
        room_result,
        asked: asked.0,
    }
}

pub struct ReportedRoomRun {
    pub placed: Placed,
    pub first_result: lowering::Result,
    pub expected_order: graph::SpatialOrder,
    pub room_request: lowering::RoomRequest,
    pub room_result: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_reported_room_keeps_off_pinned_crossing() -> ReportedRoomRun {
    let mut asked = Asked::default();
    let placed = placed_two_frames("gf180mcuD");
    let pair = placed
        .row("pair")
        .envelope
        .into_option()
        .expect("pair envelope");
    let alone = placed_drawn_cuts("gf180mcuD", true);
    let was = alone
        .row("pair")
        .envelope
        .into_option()
        .expect("alone pair envelope");
    let dx = pair.x0 - was.x0;
    let dy = pair.y0 - was.y0;

    let mut pins: Vec<(&'static str, Shape)> = absolute_pins()
        .into_iter()
        .map(|(name, mut s)| {
            let r = s.rect.as_option_mut().expect("pin rect");
            r.x0 += dx;
            r.x1 += dx;
            r.y0 += dy;
            r.y1 += dy;
            (name, s)
        })
        .collect();
    let within = [
        ("pc", -1220, pair.y0, pair.y0 + 280),
        ("qc", -1220, pair.y1 - 300, pair.y1),
        ("pd", 3000, pair.y0, pair.y0 + 280),
        ("qd", 3000, pair.y1 - 300, pair.y1),
    ];
    for (name, x0, y0, y1) in within {
        pins.push((name, shape("m3", "x", x0, y0, x0 + 280, y1)));
    }

    let mut graph = columns_graph();
    for (name, _, _, _) in within {
        graph.nodes.push(pin(name, name, NativeArea::OFF));
    }
    graph
        .segments
        .push(segment("c", "m3", "pc", "qc", Direction::UP, 0, false));
    graph
        .segments
        .push(segment("d", "m3", "pd", "qd", Direction::UP, 0, false));
    graph.same_metals = vec![off_same_metal(GraphCoverage::EQUAL)];

    let req_pins = pins
        .into_iter()
        .map(|(name, s)| request_pin(name, s))
        .collect();
    let mut req = placed.request_of(&graph, req_pins, None, &[]);
    req.widen = false;

    let first_result = asked.ask(first(req.clone()));

    let expected_order = graph::SpatialOrder {
        direction: OrderDirection::LEFT_TO_RIGHT.into(),
        items: vec!["b".into(), "d".into()],
        ..Default::default()
    };
    let mut with_order = first_result.clone();
    let Some(Given::Failure(ref mut failure)) = with_order.result else {
        panic!("expected Failure from first request: {first_result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Conflict(ref mut conflict)) =
        failure.failure
    else {
        panic!("expected Conflict failure: {failure:?}");
    };
    conflict.orders = vec![expected_order.clone()];

    let room_req = draw_lowering::room_request_of(&req, &with_order)
        .unwrap_or_else(|r| panic!("room_request_of refused: {}", r.failure.said()))
        .expect("room_request_of returned None");

    let room_result = asked.ask(lowering::LoweringRequest {
        request: Some(lowering::__buffa::oneof::lowering_request::Request::Room(
            Box::new(room_req.clone()),
        )),
        ..Default::default()
    });

    ReportedRoomRun {
        placed,
        first_result,
        expected_order,
        room_request: room_req,
        room_result,
        asked: asked.0,
    }
}

pub struct RoomAndAppliedRun {
    pub room_result: lowering::Result,
    pub placed: Placed,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_room_finds_decide_crossings() -> RoomAndAppliedRun {
    let mut asked = Asked::default();
    let (mut placed, req) = lowered_custom(
        "gf180mcuD",
        pad_graph(),
        fixed_pad_pins(),
        Some(GraphCoverage::EQUAL),
    );
    let room_result = asked.ask(needed_room(req.clone()));
    let drawn_res = asked.ask(first(req));
    placed.apply(&drawn_res);
    RoomAndAppliedRun {
        room_result,
        placed,
        asked: asked.0,
    }
}

pub struct FailedDecideRoomRun {
    pub placed: Placed,
    pub first_result: lowering::Result,
    pub room_request: lowering::RoomRequest,
    pub room_result: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_failed_decide_reports_room_by_crossings() -> FailedDecideRoomRun {
    let mut asked = Asked::default();
    let placed = placed_drawn_cuts("gf180mcuD", true);
    let mut graph = pad_graph();
    graph.nodes.push(pin("w0", "w0", NativeArea::OFF));
    graph.nodes.push(pin("w1", "w1", NativeArea::OFF));
    graph
        .segments
        .push(segment("w", "m2", "w0", "w1", Direction::RIGHT, 0, false));
    graph.orders.push(graph::SpatialOrder {
        direction: OrderDirection::TOP_TO_BOTTOM.into(),
        items: vec!["row.pair".into(), "w".into(), "row.vss".into()],
        ..Default::default()
    });
    graph.widths.push(graph::Width {
        name: "wide".into(),
        nets: vec!["x".into()],
        nm: 4000,
        layers: vec!["m2".into()],
        ..Default::default()
    });
    graph.same_metals = vec![off_same_metal(GraphCoverage::EQUAL)];

    let mut pins = fixed_pad_pins();
    pins.push(("w0", shape("m2", "x", -12000, -4000, -8000, 12000)));
    pins.push(("w1", shape("m2", "x", 8000, -4000, 12000, 12000)));

    // Uses native objects (`objects_of(native)`), custom pins, and `widen = false`.
    let mut req = placed.request(&graph, &[], &[]);
    req.pins = pins
        .into_iter()
        .map(|(name, s)| request_pin(name, s))
        .collect();
    req.widen = false;

    let first_result = asked.ask(first(req.clone()));
    let room_req = draw_lowering::room_request_of(&req, &first_result)
        .unwrap_or_else(|r| panic!("room_request_of refused: {}", r.failure.said()))
        .expect("room_request_of returned None");
    let room_result = asked.ask(lowering::LoweringRequest {
        request: Some(lowering::__buffa::oneof::lowering_request::Request::Room(
            Box::new(room_req.clone()),
        )),
        ..Default::default()
    });

    FailedDecideRoomRun {
        placed,
        first_result,
        room_request: room_req,
        room_result,
        asked: asked.0,
    }
}

pub struct UnmatchableSharesRun {
    pub conflict: ConflictRun,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn equal_unmatchable_shares_conflict() -> UnmatchableSharesRun {
    let mut asked = Asked::default();
    let (placed, req) = lowered_custom(
        "gf180mcuD",
        columns_graph(),
        columns_pins(3000, 3500),
        Some(GraphCoverage::EQUAL),
    );
    let conflict = ask_conflict(&mut asked, placed, req);
    UnmatchableSharesRun {
        conflict,
        asked: asked.0,
    }
}

pub fn equal_track_covers_alike() -> SingleAppliedRun {
    let mut asked = Asked::default();
    let (mut placed, req) = lowered_custom(
        "gf180mcuD",
        track_graph(),
        track_pins(6500),
        Some(GraphCoverage::EQUAL),
    );
    let res = asked.ask(first(req));
    placed.apply(&res);
    SingleAppliedRun {
        placed,
        asked: asked.0,
    }
}

// ---------------------------------------------------------------------------
// MatchingTest (1 recorded case)

pub struct MatchingSameMetalRun {
    pub runs: Vec<(&'static str, bool, Placed)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn matching_same_metal() -> MatchingSameMetalRun {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    let kept_stmt = kept_statement();
    for pdk in PDKS {
        for (stated, held) in [(&[][..], false), (std::slice::from_ref(&kept_stmt), true)] {
            let (mut placed, req) = column_request(pdk, matched_free_graph(), stated);
            let res = asked.ask(first(req));
            placed.apply(&res);
            runs.push((pdk, held, placed));
        }
    }
    MatchingSameMetalRun {
        runs,
        asked: asked.0,
    }
}

// ---------------------------------------------------------------------------
// KeepOffTest (3 recorded cases)

pub fn keep_off_stays_within_rule() -> ColumnOffGates {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    for pdk in PDKS {
        let (mut plain, plain_req) =
            column_request_on(placed_unrelated(pdk, false), matched_free_graph(), &[]);
        let plain_res = asked.ask(first(plain_req));
        plain.apply(&plain_res);

        let (mut kept, kept_req) =
            column_request_on(placed_unrelated(pdk, true), matched_free_graph(), &[]);
        let kept_res = asked.ask(first(kept_req));
        kept.apply(&kept_res);

        runs.push((pdk, plain, kept));
    }
    ColumnOffGates {
        runs,
        asked: asked.0,
    }
}

pub fn keep_off_fixed_column_conflict() -> FixedColumnConflict {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    for pdk in PDKS {
        let (placed, request) =
            column_request_on(placed_unrelated(pdk, true), matched_fixed_graph(), &[]);
        let run = ask_conflict(&mut asked, placed, request);
        runs.push((pdk, run));
    }
    FixedColumnConflict {
        runs,
        asked: asked.0,
    }
}

pub struct WaiverRuns {
    pub runs: Vec<(&'static str, Placed)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn keep_off_waiver_lets_crossing_and_reported() -> WaiverRuns {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    for pdk in PDKS {
        let mut placed = placed_unrelated(pdk, true);
        state(
            &mut placed,
            vec![allow_unrelated_conductors(&["M2", "M1"], WHY)],
        );
        let request = placed.request(&matched_fixed_graph(), &[], &[]);
        let res = asked.ask(first(request));
        placed.apply(&res);
        runs.push((pdk, placed));
    }
    WaiverRuns {
        runs,
        asked: asked.0,
    }
}

// ---------------------------------------------------------------------------
// PlacedGatesTest (1 recorded case)

pub struct PreRoutingRefusal {
    pub pdk: &'static str,
    pub placed: Placed,
    pub first_result: lowering::Result,
}

pub struct PreRoutingRefusals {
    pub runs: Vec<PreRoutingRefusal>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn placed_gates_lowering_and_finish_refuse_one_fixture() -> PreRoutingRefusals {
    let mut asked = Asked::default();
    let mut runs = Vec::new();
    let kept_stmt = kept_statement();
    for pdk in PDKS {
        let mut placed = placed_drawn_cuts(pdk, true);
        let gate_map = gates(&placed);
        let m1_gates = &gate_map
            .iter()
            .find(|(m, _)| m == "M1")
            .expect("M1 gates")
            .1;
        let gate = m1_gates
            .iter()
            .copied()
            .min_by_key(|r| (r.x0, r.y0))
            .expect("M1 first gate");
        let cx = (gate.x0 + gate.x1).div_euclid(2);
        let cy = (gate.y0 + gate.y1).div_euclid(2);
        placed.draw(
            "m1",
            "x",
            RectMessage {
                x0: cx - 50,
                y0: cy - 50,
                x1: cx + 50,
                y1: cy + 50,
                ..Default::default()
            },
        );
        let (placed, req) = column_request_on(
            placed,
            matched_free_graph(),
            std::slice::from_ref(&kept_stmt),
        );
        let first_result = asked.ask(first(req));
        runs.push(PreRoutingRefusal {
            pdk,
            placed,
            first_result,
        });
    }
    PreRoutingRefusals {
        runs,
        asked: asked.0,
    }
}
