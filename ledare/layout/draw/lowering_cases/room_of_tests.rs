// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! room_of_test.py's cases (room_of.rs): the room that a failed lowering's
//! conflict, orders and crossings give the room's request, as the drawing
//! asks it, is the room that the drawing's own failure reports
//! (draw_lowering's `failed_of`); the rows pinned at its gaps hold the
//! track and a grid step nearer can't; the room holds the orders that the
//! layout states and a stated order as the draw pass holds it; and a
//! conflict of the rows' offsets alone has no room, whatever the rows are
//! named.

use std::collections::BTreeSet;

use draw_lowering::RoomRecord;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use rows_cases::room_of::{
    errors_room, held_order, layout_orders, least_of, named_y, rows_at_gaps,
};

/// The room's gaps, top to bottom.
fn gaps(room: &lowering::Room) -> Vec<lowering::RowGap> {
    room.gaps.as_option().expect("the room's gaps").gaps.clone()
}

/// The conflict that `result` failed with, as its message holds it.
fn conflict(result: &lowering::Result) -> &lowering::Conflict {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Conflict(failed)) = &failure.failure
    else {
        panic!("a conflict: {failure:?}");
    };
    failed.conflict.as_option().expect("its conflict")
}

/// The track between the rows at their least, which fails there: the room
/// that the drawing's own failure reports, as `lower`'s error reported it,
/// is the room that its request, of the failure's conflict, orders and
/// crossings, finds.
#[test]
fn the_errors_room_is_its_room_requests() {
    let run = errors_room();
    conflict(&run.failed);
    let reported = run.refusal.lowering.expect("the lowering's refusal").room;
    assert_eq!(reported, Some(RoomRecord::Found(Box::new(run.asked_room))));
}

/// The room is the least: the rows pinned at its gaps, the track holds,
/// which needs the upper row and the lower further apart and the lower and
/// the tap no further; a grid step nearer, it can't.
#[test]
fn the_rows_at_the_rooms_gaps_hold_the_track_and_no_nearer() {
    let run = rows_at_gaps();
    let [between, below] = &gaps(&run.room)[..] else {
        panic!("two gaps: {:?}", run.room);
    };
    assert!(between.least > between.placed, "{between:?}");
    assert_eq!(below.least, below.placed);
    assert!(
        matches!(run.held.result, Some(Given::Drawn(_))),
        "{:?}",
        run.held
    );
    conflict(&run.nearer);
}

/// The track held between the rows by the layout's statements, in place of
/// the graph's order, fails as the graph's order does, and its room is the
/// same: the room holds the orders that the layout states as the draw pass
/// holds them.
#[test]
fn the_room_holds_the_orders_that_the_layout_states() {
    let run = layout_orders();
    assert_eq!(gaps(&run.stated), gaps(&run.by_graph));
    let between = &gaps(&run.stated)[0];
    assert!(between.least > between.placed, "{between:?}");
}

/// The order that the layout states between w and v, which the completion
/// holds by its own relation, keeping w's own shapes below v and not n's
/// larger pad, which stands right of v: the room holds it so, and is the
/// gaps at which the rows hold the track, which draws there, the order the
/// completion's own.
#[test]
fn the_room_holds_a_stated_order_as_the_draw_pass_holds_it() {
    let run = held_order();
    let found = gaps(&run.room);
    assert!(least_of(&run.room)[0] > found[0].placed, "{found:?}");
    let Some(Given::Drawn(drawn)) = &run.drawn.result else {
        panic!("a drawing: {:?}", run.drawn);
    };
    let pair = BTreeSet::from(["v".to_string(), "w".to_string()]);
    let completed: Vec<bool> = drawn
        .orders
        .iter()
        .filter(|o| o.items.iter().cloned().collect::<BTreeSet<_>>() == pair)
        .map(|o| o.own)
        .collect();
    assert_eq!(completed, [true]);
}

/// A conflict of the rows' offsets alone relates nothing across the rows by
/// a coordinate, whatever the rows are named, so its room's request finds no
/// room: of a row named y, whose offset ($row.y) the variables' names once
/// read as a y, as of a row named otherwise. The conflicts are the same but
/// for the row's name.
#[test]
fn a_row_named_y_is_no_coordinate_to_the_room() {
    let run = named_y();
    let terms: Vec<(String, i64)> = conflict(&run.of_y)
        .rows
        .iter()
        .flat_map(|r| r.terms.iter().map(|t| (t.variable.clone(), t.coefficient)))
        .collect();
    assert!(terms.contains(&("$row.y".to_string(), 1)), "{terms:?}");
    let words = |result: &lowering::Result| failure_words::text(&lowering_cases::failure(result));
    assert_eq!(words(&run.of_y), words(&run.of_named).replace("upper", "y"));
    for room in &run.rooms {
        assert!(matches!(room.result, Some(Given::NoRoom(_))), "{room:?}");
    }
}
