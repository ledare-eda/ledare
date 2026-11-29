// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! sides_test.py's `LoweredSideTest` (sides.rs), each request run through
//! the lowering's program and held to what the Python held of what it gave:
//! the sides that the solve chose of two shapes of one item, each reported
//! by its shape's place and stated back exactly, and a side of the item
//! without a place, or of a place past its shapes, refused; the room that a
//! side needs between native rows, which the failure's room and the room
//! needed read as the decide pass does; a side held in the decide pass,
//! which widens the rows, and not in the single-cut pass, whose one cut it
//! would refuse; and a place that names one shape however the rows move
//! it, reported by the place that the first request gives it, or stretch a
//! piece of it.

use cell_rust_proto::ledare::Rect;
use lowering_cases::request_testing::descriptor;
use lowering_cases::sides::{
    EXISTING, REPORTED_PINS, TWO_SHAPES_PINS, decision, first_and_drawing, moves, on_rows, pinned,
    pins_case, reported, room_of, room_request, single_cut, stated, stretch, stretched, two_shapes,
    unplaced,
};
use lowering_cases::{Kind, choices, drawn, failure, first, needed_room, refused, result_of, room};
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::ordered::Relation;
use tech::{LeastRows, Tech};

/// m2's space between two nets as the layout draws it, on `pdk`.
fn space(pdk: &str) -> i64 {
    Tech::new(descriptor(pdk))
        .expect("the PDK's rules")
        .drawn_space("m2", None, LeastRows::default())
        .expect("m2's space")
}

/// The one shape of `owner` on `layer` that `result` drew.
fn box_of(result: &lowering::Result, owner: &str, layer: &str) -> Rect {
    let found: Vec<Rect> = drawn(result)
        .shapes
        .iter()
        .filter(|o| o.owner == owner && o.shape.layer == layer)
        .map(|o| o.shape.rect.as_option().cloned().unwrap_or_default())
        .collect();
    assert_eq!(found.len(), 1, "{owner}'s shapes on {layer}: {found:?}");
    found[0].clone()
}

/// The side that vp's m2 pads took `relation` the existing geometry's
/// shape at `shape`, as a report holds it.
fn taken(relation: Relation, shape: i64) -> lowering::SideTaken {
    lowering::SideTaken {
        via: "vp".into(),
        layer: "m2".into(),
        other: EXISTING.into(),
        relation: relation.into(),
        shape: Some(shape),
        ..Default::default()
    }
}

/// What `result` drew: its points and its shapes.
fn points_and_shapes(
    result: &lowering::Result,
) -> (Vec<lowering::DrawnPoint>, Vec<lowering::Owned>) {
    let drawn = drawn(result);
    (drawn.points.clone(), drawn.shapes.clone())
}

/// The decision's gaps and its rows' offsets, by their names.
fn placed(decision: &lowering::Decision) -> (Vec<i64>, Vec<(String, i64)>) {
    (
        decision.gaps.clone(),
        decision
            .row_offsets
            .iter()
            .map(|o| (o.row.clone(), o.offset))
            .collect(),
    )
}

/// `_wire` with two m2 shapes of y that no object holds, over p's window,
/// where vp's m2 pad, larger at two cuts, comes near each: the solve draws
/// the pad between them, above the lower and below the upper, their x
/// spans overlapping, two choices of one item, each reported by its
/// shape's place among the item's, the lower first: above shape 0, below
/// shape 1. Stated back, the same points and shapes, no side left to
/// report; stated of the item without a place, or of a place past its two
/// shapes, refused.
#[test]
fn two_shapes_of_one_item_are_two_sides_each_stated_back() {
    let space = space("sky130A");
    let (lower, upper) = ((-900, -700, -500, -500), (-900, 500, -500, 700));
    let m = two_shapes();
    let result = result_of(&first(m.clone()));
    let pad = box_of(&result, "vp", "m2");
    assert!(pad.y0 - lower.3 >= space, "{pad:?}");
    assert!(upper.1 - pad.y1 >= space, "{pad:?}");
    assert!(pad.x0 < lower.2 && pad.x1 > lower.0, "{pad:?}");
    let reported = choices(&result);
    assert_eq!(
        reported.sides,
        [taken(Relation::ABOVE, 0), taken(Relation::BELOW, 1)]
    );
    // The recorded case's report is this one, byte for byte, so its
    // statements are `pinning`'s of it.
    assert_eq!(
        pins_case(TWO_SHAPES_PINS).choices.as_option(),
        Some(&reported)
    );
    let again = result_of(&first(stated(&m, pinned(TWO_SHAPES_PINS))));
    assert_eq!(points_and_shapes(&again), points_and_shapes(&result));
    assert!(choices(&again).sides.is_empty());
    for (statement, words) in unplaced() {
        let (_, text) = refused(&result_of(&first(stated(&m, vec![statement]))));
        assert!(text.contains(words), "{text}");
    }
}

/// `_on_rows` with the gap pinned at 0: vp's one-cut m2 pad, stated above
/// the obstacle, whose top is the lower row's, needs m2's space above it,
/// so the upper row 110 nm above the lower: the request fails, its
/// conflict's rows naming the side (its words, the Python's whole, are the
/// drawing's to give: draw/lowering_cases/sides_words_tests.rs), and the
/// room that the failure needs reads the side and gives 110.
/// The room needed, of the gaps free, gives 110 too; of the gaps as the
/// layout pins them, it holds the pin with the side, which can't both hold,
/// and says so.
#[test]
fn a_rooms_builds_hold_the_stated_side() {
    let side_text = "side('vp', 'obstacle', 'above', layer='m2')";
    let m = on_rows(false);
    let result = result_of(&first(m.clone()));
    let failures::Failure::Constraint(failed) = failure(&result) else {
        panic!("a conflict: {result:?}");
    };
    let conflict = failed.conflict.as_ref().expect("its conflict");
    assert!(failed.crossings.is_some(), "its crossings");
    assert!(
        conflict
            .rows
            .iter()
            .any(|row| row.reason.contains(side_text)),
        "{conflict:?}"
    );
    let gaps = |room: &results::Room| -> Vec<i64> {
        room.gaps
            .as_ref()
            .expect("the room's gaps")
            .iter()
            .map(|gap| gap.least)
            .collect()
    };
    let asked = room(&result_of(&room_request(room_of(&m, &result))));
    assert_eq!(gaps(&asked), [110]);
    let needed = room(&result_of(&needed_room(on_rows(true))));
    assert_eq!(gaps(&needed), [110]);
    let pinned = room(&result_of(&needed_room(m)));
    assert!(pinned.gaps.is_none(), "{pinned:?}");
    let conflict = pinned
        .conflict
        .as_ref()
        .expect("the pinned room's conflict");
    assert!(
        conflict.rows.iter().any(|row| row.reason == side_text),
        "{conflict:?}"
    );
}

/// `_on_rows` with the gap free: the decide pass holds the side and so
/// places the upper row 110 nm above the lower, at offset 1110.
#[test]
fn the_decide_pass_holds_a_side_and_widens_the_rows_for_it() {
    let decided = decision(&result_of(&first(on_rows(true))));
    assert_eq!(placed(&decided), (vec![110], vec![("upper".into(), 1110)]));
}

/// gf180mcuD: vp alone and an m2 shape of y from x = -735, far above, vp's
/// pads stated left of it, whose right edge m2's space as the layout draws
/// it puts at -1045 at most; its one cut's m2 pad reaches past it, its
/// room of two cuts along y, 380 nm wide, doesn't: the lowering draws that,
/// which a single-cut pass that held the side would refuse.
#[test]
fn the_single_cut_pass_holds_no_side_where_one_cut_cant() {
    let space = space("gf180mcuD");
    let result = result_of(&first(single_cut()));
    let pad = box_of(&result, "vp", "m2");
    let far = -735;
    assert!(pad.x1 <= far - space, "{pad:?}");
    assert_eq!(far - space, -1045);
    assert_eq!(pad.x1 - pad.x0, 380);
    let rooms: Vec<(String, Option<lowering::cut_choice::Way>)> = choices(&result)
        .rooms
        .iter()
        .map(|r| (r.choice.clone(), r.way.as_known()))
        .collect();
    assert_eq!(
        rooms,
        [("vp".to_string(), Some(lowering::cut_choice::Way::Y))]
    );
}

/// `_wire` on the rows, one cut at its vias, with shape 0, the upper
/// row's, and shape 1, which no row owns, above it; vp's pads stated below
/// shape 0 and above shape 1. The first request moves the upper row up
/// past shape 1, so that vp's pad clears it, shape 0 with it: row by row,
/// the drawing holds the pad above shape 1 and below shape 0 where the row
/// stands it, each by m2's space.
#[test]
fn a_place_names_one_shape_however_the_rows_move_it() {
    let space = space("sky130A");
    let (_, [decided, drawn]) = first_and_drawing(&moves(), None);
    let decided = decision(&decided);
    let [dy] = decided.gaps[..] else {
        panic!("one gap: {decided:?}");
    };
    assert_eq!(placed(&decided).1, [("upper".to_string(), 1000 + dy)]);
    let (moving, staying) = ((1500, 1600), (2200, 2300));
    assert!(moving.0 + dy > staying.0);
    let pad = box_of(&drawn, "vp", "m2");
    assert!(pad.y0 - staying.1 >= space, "{pad:?}");
    assert!(moving.0 + dy - pad.y1 >= space, "{pad:?}");
    assert!(choices(&drawn).sides.is_empty());
}

/// vp alone, with shape 0, the upper row's, beside its window's lower
/// right corner, and shape 1, which no row owns, above; vp's pads stated
/// above shape 1, which moves the upper row up past it. The decide pass
/// takes vp's pad left of shape 0, which the drawing request holds and
/// reports by shape 0's place, which shape 0 holds in the first request
/// too. Stated back, the first request decides the same and the drawing
/// request draws the same, no side left to report.
#[test]
fn a_reported_place_names_the_shape_in_the_first_request_too() {
    let space = space("sky130A");
    let m = reported();
    let (_, [decided, drawn]) = first_and_drawing(&m, None);
    let decided = decision(&decided);
    let [dy] = decided.gaps[..] else {
        panic!("one gap: {decided:?}");
    };
    // Shape 0 from (-560, 1100), shape 1 from y = 2000 to 2500.
    let (moving_x0, moving_y0) = (-560, 1100);
    let (staying_y0, staying_y1) = (2000, 2500);
    assert!(moving_y0 + dy > staying_y0);
    let pad = box_of(&drawn, "vp", "m2");
    assert!(pad.y0 - staying_y1 >= space, "{pad:?}");
    assert!(moving_x0 - pad.x1 >= space, "{pad:?}");
    let reported = choices(&drawn);
    assert_eq!(reported.sides, [taken(Relation::LEFT_OF, 0)]);
    assert_eq!(
        pins_case(REPORTED_PINS).choices.as_option(),
        Some(&reported)
    );
    let mut statements = m.stated.clone();
    statements.extend(pinned(REPORTED_PINS));
    let (_, [decided_again, drawn_again]) = first_and_drawing(&stated(&m, statements), None);
    assert_eq!(placed(&decision(&decided_again)), placed(&decided));
    assert_eq!(points_and_shapes(&drawn_again), points_and_shapes(&drawn));
    assert!(choices(&drawn_again).sides.is_empty());
}

/// vp alone, with shapes 0 and 1, the upper row's, from its bottom, and
/// shape 2, which no row owns, above; vp's pads stated above shape 2,
/// which moves the upper row up, and above shape 1. Where the rows'
/// placement draws shape 0 600 nm taller as the row moved it, past shape
/// 1's top, as a guard ring's column's piece in a row, the drawing holds
/// the pad above shape 1 and above shape 2, each by m2's space, and not
/// shape 0's new top.
#[test]
fn a_place_holds_where_the_placement_stretches_a_rows_piece() {
    let space = space("sky130A");
    let (asked, [decided, drawn]) = first_and_drawing(&stretched(), Some(stretch));
    let decided = decision(&decided);
    let [dy] = decided.gaps[..] else {
        panic!("one gap: {decided:?}");
    };
    // The piece that the drawing request sent: shape 0 moved with its row
    // and 600 nm taller, from (3000, 1000 + dy) to (3200, 1700 + dy), in the
    // rows' shapes and the request's alike (the Python's `taller`).
    let Some(Kind::Drawing(sent)) = &asked[1].request else {
        panic!("a drawing request: {:?}", asked[1]);
    };
    let piece = sent.native_rows.shapes[0]
        .rect
        .as_option()
        .expect("the stretched piece");
    assert_eq!(
        (piece.x0, piece.y0, piece.x1, piece.y1),
        (3000, 1000 + dy, 3200, 1700 + dy)
    );
    assert_eq!(sent.shapes[0].rect.as_option(), Some(piece));
    let (rigid, taller, staying) = (1150 + dy, piece.y1, 2500);
    assert!(taller > rigid);
    let pad = box_of(&drawn, "vp", "m2");
    assert!(pad.y0 - rigid >= space, "{pad:?}");
    assert!(pad.y0 - staying >= space, "{pad:?}");
    assert!(pad.y0 - taller < space, "{pad:?}");
    assert!(choices(&drawn).sides.is_empty());
}
