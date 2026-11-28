//! Domain tests of `ledare/layout/routing/lowering/matched_gates_test.py`'s
//! `LoweringTest`, `BranchTest`, and `EqualTest` ported to Rust (17k-1).

use std::collections::BTreeSet;

use draw_lowering::RoomRecord;
use geometry::Rect;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use matched_gates_cases::matched_pair::{
    covered_gates_problems, gates, matching_report, overlaps_any, rect_of, shares, x_m3_columns,
};
use matched_gates_cases::{
    ConflictRun, branch_pad_beside_gate, branch_track_along_gates, equal_column_same_share,
    equal_failed_decide_reports_room_by_crossings, equal_pinned_crossing_kept_off,
    equal_reported_room_keeps_off_pinned_crossing, equal_room_finds_decide_crossings,
    equal_room_keeps_off_pinned_crossing, equal_track_covers_alike,
    equal_unmatchable_shares_conflict, lowering_fixed_column_conflict,
    lowering_keeps_column_off_gates,
};

fn conflict_words(run: &mut ConflictRun) -> String {
    run.placed.apply_refused(&run.first_result);
    run.refusal.failure.said()
}

fn conflict_room(run: &ConflictRun) -> Option<&RoomRecord> {
    run.refusal.lowering.as_ref().and_then(|l| l.room.as_ref())
}

fn crossings_of(result: &lowering::Result) -> &[lowering::Crossing] {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("expected Failure, got {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Conflict(conflict)) = &failure.failure
    else {
        panic!("expected Conflict, got {failure:?}");
    };
    &conflict
        .crossings
        .as_option()
        .expect("crossings must be present")
        .crossings
}

fn assert_approx(actual: f64, expected: f64, context: &str) {
    assert!(
        (actual - expected).abs() < 1e-7,
        "{context}: expected {expected}, got {actual}"
    );
}

#[test]
fn the_lowering_keeps_a_column_off_the_gates() {
    let run = lowering_keeps_column_off_gates();
    for (pdk, plain, mut kept) in run.runs {
        assert!(
            overlaps_any(&x_m3_columns(&plain), &gates(&plain)),
            "{pdk}: plain column should overlap gates"
        );
        let gate_map = gates(&kept);
        let kept_columns = x_m3_columns(&kept);
        assert!(
            !overlaps_any(&kept_columns, &gate_map),
            "{pdk}: kept column should stay off gates"
        );
        let cell = kept.finished();
        let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) = &cell.body else {
            panic!("{pdk}: finished cell must have geometry");
        };
        assert_eq!(
            covered_gates_problems(&kept, &geometry.shapes, "none"),
            Vec::<String>::new(),
            "{pdk}: finished cell should have no covered gates"
        );
        let column = x_m3_columns(&kept)
            .into_iter()
            .max_by_key(|r| r.height())
            .expect("x m3 column");
        let mut edges: Vec<i64> = gate_map
            .iter()
            .flat_map(|(_, chs)| chs.iter().flat_map(|r| [r.x0, r.x1]))
            .collect();
        edges.sort();
        let between = edges[0] < column.x0 && column.x1 < *edges.last().expect("gate edges");
        assert_eq!(between, pdk == "gf180mcuD", "{pdk}");
    }
}

#[test]
fn a_column_that_no_place_keeps_off_names_the_conflict() {
    let run = lowering_fixed_column_conflict();
    for (pdk, mut case) in run.runs {
        assert!(
            matches!(conflict_room(&case), Some(RoomRecord::None)),
            "{pdk}: expected RoomRecord::None, got {:?}",
            conflict_room(&case)
        );
        let words = conflict_words(&mut case);
        let expected = match pdk {
            "gf180mcuD" => "\
contradictory geometry constraints: these 13 can't all hold, whichever of its options each choice among them takes:
  wire.T.top-vss+1 (m3, x) left of M1's gate at x = -2.78 to -1.78 um: lower.x.sd.access.via.x <= -2.92 um (option 1)
  lower.x.sd.2: native m1 pin window lower x: lower.x.sd.2.x >= 0.76 um
  lower.x.sd.access.escape: up alignment: lower.x.sd.access.via.x >= lower.x.sd.2.x
  wire.T.top-vss+1 (m3, x) right of M1's gate at x = -2.78 to -1.78 um: lower.x.sd.access.via.x >= -1.64 um (option 2)
  wire.T.top-vss+1 (m3, x) left of M1's gate at x = -1.26 to -0.26 um: lower.x.sd.access.via.x <= -1.4 um (option 2)
  wire.T.top-vss+1 (m3, x) right of M1's gate at x = -1.26 to -0.26 um: lower.x.sd.access.via.x >= -0.12 um (option 3)
  wire.T.top-vss+1 (m3, x) left of M2's gate at x = 0.26 to 1.26 um: lower.x.sd.access.via.x <= 0.12 um (option 3)
  wire.T.top-vss+1 (m3, x) right of M2's gate at x = 0.26 to 1.26 um: lower.x.sd.access.via.x >= 1.4 um (option 4)
  wire.T.top-vss+1 (m3, x) left of M2's gate at x = 1.78 to 2.78 um: lower.x.sd.access.via.x <= 1.64 um (option 4)
  lower.x.sd.access.escape: up alignment: lower.x.sd.2.x >= lower.x.sd.access.via.x
  lower.x.sd.2: native m1 pin window upper x: lower.x.sd.2.x <= 0.76 um
  wire.T.top-vss+1 (m3, x) right of M2's gate at x = 1.78 to 2.78 um: lower.x.sd.access.via.x >= 2.92 um (option 5)
  same_metal(\"M1\", \"M2\", coverage=\"none\"): wire.T.top-vss+1 (m3, x), across the gates of M1 and M2 from y = 4.04 to 5.04 um, beside them or between two where it fits: one of its options 1 to 5 holds",
            "sky130A" => "\
contradictory geometry constraints: these 7 can't all hold, whichever of its options each choice among them takes:
  wire.T.top-vss+1 (m3, x) left of M1's gate at x = -2.42 to -1.42 um: lower.x.sd.access.via.x <= -2.57 um (option 1)
  lower.x.sd.2: native m1 pin window lower x: lower.x.sd.2.x >= 0.64 um
  lower.x.sd.access.escape: up alignment: lower.x.sd.access.via.x >= lower.x.sd.2.x
  wire.T.top-vss+1 (m3, x) right of M2's gate at x = 1.42 to 2.42 um: lower.x.sd.access.via.x >= 2.57 um (option 2)
  lower.x.sd.access.escape: up alignment: lower.x.sd.2.x >= lower.x.sd.access.via.x
  lower.x.sd.2: native m1 pin window upper x: lower.x.sd.2.x <= 0.64 um
  same_metal(\"M1\", \"M2\", coverage=\"none\"): wire.T.top-vss+1 (m3, x), across the gates of M1 and M2 from y = 3.645 to 4.645 um, beside them or between two where it fits, 3 of the gaps between them narrower than it: one of its options 1 to 2 holds",
            other => panic!("unexpected PDK {other}"),
        };
        assert_eq!(words, expected, "{pdk}");
    }
}

#[test]
fn a_track_along_the_gates_stands_below_or_above_them() {
    let mut run = branch_track_along_gates();
    for (placed, over, check_y0) in [(&run.unstated, true, false), (&run.stated, false, true)] {
        let m2: Vec<Rect> = placed
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == "m2")
            .map(|s| rect_of(s.rect.as_option().expect("shape rect")))
            .collect();
        assert_eq!(m2.len(), 1, "one m2 track");
        assert_eq!(overlaps_any(&m2, &gates(placed)), over);
        if check_y0 {
            assert_eq!(m2[0].y0, 5040);
        }
    }
    assert!(
        matches!(conflict_room(&run.conflict), Some(RoomRecord::Found(_))),
        "expected RoomRecord::Found, got {:?}",
        conflict_room(&run.conflict)
    );
    let words = conflict_words(&mut run.conflict);
    assert_eq!(
        words,
        "\
contradictory geometry constraints: these 5 can't all hold, whichever of its options each choice among them takes:
  track (m2, x) below M1 and M2's gates: $row.pair >= west.y + 1.14 um (option 1)
  west: native m2 pin window lower y: west.y >= $row.pair - 0.8 um
  track (m2, x) above M1 and M2's gates: west.y >= $row.pair + 0.14 um (option 2)
  west: native m2 pin window upper y: $row.pair >= west.y + 0.08 um
  off: track (m2, x), along the gates of M1 and M2 from x = -2.78 to 2.78 um, below or above them: one of its options 1 to 2 holds
More room between the rows wouldn't let them all hold: whatever the gaps, every row's order and x kept: these 5 can't all hold, whichever of its options each choice among them takes:
  west: native m2 pin window lower y: west.y >= $row.pair - 0.8 um
  west: native m2 pin window upper y: $row.pair >= west.y + 0.08 um
  track (m2, x) below M1 and M2's gates: $row.pair >= west.y + 1.14 um (option 1)
  track (m2, x) above M1 and M2's gates: west.y >= $row.pair + 0.14 um (option 2)
  off: track (m2, x), along the gates of M1 and M2 from x = -2.78 to 2.78 um, below or above them: one of its options 1 to 2 holds"
    );
}

#[test]
fn a_pad_stands_on_a_side_of_each_gate() {
    let mut run = branch_pad_beside_gate();
    for (placed, over) in [(&run.unstated, true), (&run.stated, false)] {
        let pads: Vec<Rect> = placed
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.net == "x")
            .map(|s| rect_of(s.rect.as_option().expect("shape rect")))
            .collect();
        assert_eq!(overlaps_any(&pads, &gates(placed)), over);
    }
    assert!(
        matches!(conflict_room(&run.conflict), Some(RoomRecord::Found(_))),
        "expected RoomRecord::Found, got {:?}",
        conflict_room(&run.conflict)
    );
    let words = conflict_words(&mut run.conflict);
    assert_eq!(
        words,
        "\
contradictory geometry constraints: these 13 can't all hold, whichever of its options each choice among them takes:
  v (m2, x) left of M2's gate at x = 0.26 to 1.26 um: v.x <= 0.07 um (option 1)
  p: native m2 pin window lower x: p.x >= 0.19 um
  v at p: v.x >= p.x
  v (m2, x) right of M2's gate at x = 0.26 to 1.26 um: v.x >= 1.45 um (option 2)
  v at p: p.x >= v.x
  p: native m2 pin window upper x: p.x <= 1.11 um
  v (m2, x) below M2's gate at x = 0.26 to 1.26 um: $row.pair >= v.y + 1.14 um (option 3)
  p: native m2 pin window lower y: p.y >= $row.pair - 0.6 um
  v at p: v.y >= p.y
  v (m2, x) above M2's gate at x = 0.26 to 1.26 um: v.y >= $row.pair + 0.14 um (option 4)
  v at p: p.y >= v.y
  p: native m2 pin window upper y: $row.pair >= p.y + 0.28 um
  off: v (m2, x) off M2's gate at x = 0.26 to 1.26 um, on one of its sides: one of its options 1 to 4 holds
More room between the rows wouldn't let them all hold: whatever the gaps, every row's order and x kept: these 12 can't all hold, whichever of its options each choice among them takes:
  p: native m2 pin window lower x: p.x >= 0.19 um
  v at p: p.x = v.x
  p: native m2 pin window upper x: p.x <= 1.11 um
  rise (m3, x) left of M2's gate at x = 0.26 to 1.26 um: v.x <= 0.12 um (option 1)
  rise (m3, x) right of M2's gate at x = 0.26 to 1.26 um: v.x >= 1.4 um (option 2)
  off: rise (m3, x) off M2's gate at x = 0.26 to 1.26 um, on one of its sides: one of its options 1 to 4 holds
  rise (m3, x) below M2's gate at x = 0.26 to 1.26 um: $row.pair >= q.y + 1.14 um (option 3)
  run of rise: minimum area: q.y >= v.y + 0.19 um
  v at p: p.y = v.y
  p: native m2 pin window lower y: p.y >= $row.pair - 0.6 um
  p: native m2 pin window upper y: $row.pair >= p.y + 0.28 um
  rise (m3, x) above M2's gate at x = 0.26 to 1.26 um: v.y >= $row.pair + 0.14 um (option 4)"
    );
}

#[test]
fn the_solve_places_a_column_for_the_same_share() {
    let run = equal_column_same_share();
    let plain_shares = shares(&run.plain, "m3");
    assert_approx(plain_shares["M1"], 0.14, "plain M1");
    assert_approx(plain_shares["M2"], 0.01, "plain M2");

    let equal_shares = shares(&run.equal, "m3");
    assert_approx(equal_shares["M1"], 0.14, "equal M1");
    assert!(
        (equal_shares["M2"] - equal_shares["M1"]).abs() <= 0.01 + 1e-12,
        "equal shares: {equal_shares:?}"
    );
    assert_eq!(
        covered_gates_problems(&run.equal, &run.equal.drawing.cell.shapes, "equal"),
        Vec::<String>::new()
    );

    for (placed, held, expected_detail) in [
        (
            &run.plain,
            false,
            "m3 over 14 % of M1's gate area and 1 % of M2's",
        ),
        (
            &run.equal,
            true,
            "m3 over 14 % of M1's gate area and 13 % of M2's",
        ),
    ] {
        let report = matching_report(placed, "gf180mcuD");
        assert_eq!(report.groups.len(), 1);
        let rules: Vec<_> = report.groups[0]
            .rules
            .iter()
            .filter(|r| r.rule == "same metal")
            .collect();
        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].passed, held,
            "matching report same metal: {rules:?}"
        );
        assert_eq!(rules[0].detail, expected_detail);
    }
}

#[test]
fn a_crossing_that_only_pinned_gaps_prove_is_kept_off() {
    let run = equal_pinned_crossing_kept_off();
    let found = shares(&run.placed, "m3");
    assert_eq!((found["M1"], found["M2"]), (0.0, 0.0));
}

#[test]
fn the_room_keeps_off_a_crossing_that_only_pinned_gaps_prove() {
    let run = equal_room_keeps_off_pinned_crossing();
    assert!(
        matches!(run.room_result.result, Some(Given::Room(_))),
        "expected Room, got {:?}",
        run.room_result
    );
}

#[test]
fn a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove() {
    let mut run = equal_reported_room_keeps_off_pinned_crossing();
    run.placed.apply_refused(&run.first_result);
    let crossings = crossings_of(&run.first_result);
    let owners: BTreeSet<&str> = crossings.iter().map(|c| c.owner.as_str()).collect();
    assert_eq!(owners, BTreeSet::from(["c"]));
    assert_eq!(run.room_request.orders, vec![run.expected_order]);
    assert_eq!(run.room_request.crossings, crossings);
    assert!(
        matches!(run.room_result.result, Some(Given::NoRoom(true))),
        "expected NoRoom, got {:?}",
        run.room_result
    );
}

#[test]
fn the_room_finds_the_crossings_that_the_decide_pass_finds() {
    let run = equal_room_finds_decide_crossings();
    assert!(
        matches!(run.room_result.result, Some(Given::Room(_))),
        "expected Room, got {:?}",
        run.room_result
    );
    let found = shares(&run.placed, "m2");
    assert_approx(found["M1"], found["M2"], "M1 vs M2 m2 share");
}

#[test]
fn a_failed_decide_pass_reports_the_room_by_its_crossings() {
    let mut run = equal_failed_decide_reports_room_by_crossings();
    run.placed.apply_refused(&run.first_result);
    assert!(
        crossings_of(&run.first_result).is_empty(),
        "decide pass should report empty crossings"
    );
    assert!(
        run.room_request.crossings.is_empty(),
        "room request should carry empty crossings"
    );
    assert!(
        matches!(run.room_result.result, Some(Given::Room(_))),
        "expected Room, got {:?}",
        run.room_result
    );
}

#[test]
fn shares_that_no_place_matches_name_the_conflict() {
    let mut run = equal_unmatchable_shares_conflict();
    assert!(
        matches!(conflict_room(&run.conflict), Some(RoomRecord::None)),
        "expected RoomRecord::None, got {:?}",
        conflict_room(&run.conflict)
    );
    let words = conflict_words(&mut run.conflict);
    assert_eq!(
        words,
        "\
contradictory geometry constraints: this one can't hold, as it needs 0 >= 0.005 um:
  off: m3 over M1's and M2's gates, their shares of their gate area within 1 % of each other, wherever the routing stands: M1's 14 %, M2's 0 %: 0 >= 0.005 um"
    );
}

#[test]
fn a_track_along_every_members_gates_covers_them_alike() {
    let run = equal_track_covers_alike();
    let m2: Vec<Rect> = run
        .placed
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m2")
        .map(|s| rect_of(s.rect.as_option().expect("shape rect")))
        .collect();
    assert_eq!(m2.len(), 1, "one m2 track");
    assert!(overlaps_any(&m2, &gates(&run.placed)));
    let found = shares(&run.placed, "m2");
    assert!(found["M1"] > 0.0, "M1 share: {found:?}");
    assert_approx(found["M1"], found["M2"], "M1 vs M2 m2 share");
}
