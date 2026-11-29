// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! requests_test.py's `PathsTest` (paths.rs), the program's paths through
//! its public messages alone: entries of no row in a drawing request's
//! frames' alignment and rows' lists keep the drawn column; a stated room
//! and a first request that draws where the decision's gap is pinned; the
//! frames' room for one column; a matched band's crossings through the
//! drawing request; the completion's rule reversed; a conflict of the rows'
//! offsets of a row named y, which no room cures; and the room and the
//! needed room of pinned rows, and none of no rows.

use std::collections::{BTreeMap, BTreeSet};

use geometry::Rect;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use rows_cases::paths::{
    Rule, StatedAndPinned, alignment, layerless_frames, needed, pair, pinned_rows, reversed,
    row_named_y, stated_and_pinned,
};
use rows_cases::rect_of;
use rows_cases::requests::{PDK, equal};
use tech::{LeastRows, Tech};

/// What `result` drew, or a panic naming what it gave instead.
fn drew(result: lowering::Result) -> lowering::Drawn {
    let Some(Given::Drawn(drawn)) = result.result else {
        panic!("a drawing: {result:?}");
    };
    *drawn
}

/// The conflict that `result` failed with, as its message holds it.
fn conflict(result: &lowering::Result) -> lowering::Conflict {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Conflict(failed)) = &failure.failure
    else {
        panic!("a conflict: {failure:?}");
    };
    failed.conflict.as_option().cloned().expect("its conflict")
}

/// The way of each via's cuts that `drawn` took, by via
/// (`lowering_cases::ways`, results.py's `Choices.ways`).
fn ways(drawn: &lowering::Drawn) -> Vec<(String, lowering::cut_choice::Way)> {
    lowering_cases::ways(drawn.choices.as_option().expect("its choices"))
}

/// The drawn space of m2.
fn m2_space() -> i64 {
    Tech::new(rows_cases::descriptor(PDK))
        .expect("the rules")
        .drawn_space("m2", None, LeastRows::default())
        .expect("m2's drawn space")
}

/// The envelope of the row `name` among `rows`.
fn envelope(
    rows: &placement_rust_proto::ledare::rows::Placed,
    name: &str,
) -> cell_rust_proto::ledare::Rect {
    rows.rows
        .as_option()
        .expect("the rows")
        .rows
        .iter()
        .find(|r| r.name == name)
        .and_then(|r| r.envelope.as_option().cloned())
        .unwrap_or_else(|| panic!("the row {name}"))
}

/// The column is 4000 nm wide, with a layerless bound on each side. Its two
/// clearances are exactly the drawn m2 space; frame alignment entries after
/// the frames, and non-end entries in a frame's row list, do not change
/// those physical bounds.
#[test]
fn alignment_tail_and_inner_frame_entries_preserve_the_drawn_column() {
    let run = alignment();
    let space = m2_space();
    let (left, right) = (
        envelope(&run.run.moved, "left"),
        envelope(&run.run.moved, "right"),
    );
    let names: Vec<&str> = run.edited.iter().map(|(name, ..)| *name).collect();
    assert_eq!(names, ["alignment tail", "inner entry"]);
    for (name, message, at_first, drawn) in run.edited {
        lowering_cases::drawing_read(&message)
            .unwrap_or_else(|words| panic!("{name}: the drawing read: {words}"));
        assert!(
            matches!(at_first.result, Some(Given::Decision(_) | Given::Drawn(_))),
            "{name}: {at_first:?}"
        );
        let found = drew(drawn);
        let columns: Vec<Rect> = found
            .shapes
            .iter()
            .filter(|o| o.owner == "w")
            .filter_map(|o| o.shape.as_option())
            .filter(|s| s.layer == "m2")
            .map(rect_of)
            .collect();
        let [column] = columns[..] else {
            panic!("{name}: one column: {columns:?}");
        };
        assert_eq!(column.width(), 4000, "{name}");
        assert_eq!(
            (column.x0 - left.x1, right.x0 - column.x1),
            (space, space),
            "{name}"
        );
    }
}

/// v's room is stated to be one cut's; u's tall pin makes y its line, so
/// two along y avoid line ends before wire length counts. chosen indexes the
/// decide pass's every-way list: x, y, one, even where a statement leaves a
/// single-cut choice one option. Pinning the decided gap changes no choice:
/// the first request now draws, on the same rows, with the same rooms and
/// metal.
#[test]
fn stated_vias_and_a_pinned_first_drawing() {
    let StatedAndPinned {
        run, drawn, pinned, ..
    } = stated_and_pinned();
    let chosen: BTreeMap<&str, i64> = run
        .decision
        .chosen
        .iter()
        .map(|c| (c.choice.as_str(), c.option))
        .collect();
    assert_eq!(
        (run.decision.stated.clone(), chosen),
        (vec!["v".to_string()], BTreeMap::from([("u", 1), ("v", 2)]))
    );
    let (drawn, pinned) = (drew(drawn), drew(pinned));
    assert_eq!(pinned.shapes, drawn.shapes);
    assert_eq!(ways(&pinned), ways(&drawn));
}

/// A 4 um column between layerless row bounds needs its drawn m2 space on
/// both sides. The span objective leaves exactly that gap; each frame moves
/// whole, and the draw pass keeps the column wide.
#[test]
fn frames_decide_the_room_for_one_column() {
    let both = pair(&layerless_frames());
    assert_eq!(both.run.decision.apart, [4000 + 2 * m2_space()]);
    let drawn = drew(both.drawn);
    let widths: Vec<i64> = drawn
        .shapes
        .iter()
        .filter(|o| o.owner == "w")
        .filter_map(|o| o.shape.as_option())
        .map(|s| rect_of(s).width())
        .collect();
    assert_eq!(widths, [4000]);
}

/// Both columns span the pair's gates in y. Equal coverage moves b along x;
/// neither becomes a keep-off when the rows move for w. pa's 280 nm window
/// fixes column a at its centre, which stays there after the rows move for
/// w.
#[test]
fn a_matched_bands_crossings_survive_the_drawing_request() {
    let both = pair(&equal());
    let crossings: BTreeSet<(String, String, String, String)> = both
        .run
        .decision
        .crossings
        .iter()
        .map(|c| {
            let band = c.band.as_option().expect("its band");
            (
                c.owner.clone(),
                c.layer.clone(),
                band.row.clone(),
                band.frame.clone(),
            )
        })
        .collect();
    let expected = |owner: &str| {
        (
            owner.to_string(),
            "m3".to_string(),
            "$row.pair".to_string(),
            "$zero".to_string(),
        )
    };
    assert_eq!(crossings, BTreeSet::from([expected("a"), expected("b")]));
    let drawn = drew(both.drawn);
    let pa = drawn
        .points
        .iter()
        .find(|p| p.name == "pa")
        .expect("pa's point");
    assert_eq!(pa.x, -2360);
}

/// Two horizontal m2 tracks have the same x windows: neither fits left of
/// the other. Their wire lengths tie; the first by-line relation wins.
/// Reversing the offered relations puts b above a.
#[test]
fn the_reversed_rule_reverses_a_readable_pair_of_tracks() {
    let run = reversed();
    let rules: Vec<Rule> = run.drawn.iter().map(|(rule, _)| *rule).collect();
    assert!(
        matches!(rules[..], [Rule::Rule, Rule::Reversed]),
        "{rules:?}"
    );
    for ((rule, result), (low, high)) in run.drawn.into_iter().zip([("b", "a"), ("a", "b")]) {
        let drawn = drew(result);
        let orders: Vec<(i32, Vec<String>)> = drawn
            .orders
            .iter()
            .map(|o| (o.direction.to_i32(), o.items.clone()))
            .collect();
        let bottom_to_top =
            graph_rust_proto::ledare::routing::spatial_order::Direction::BOTTOM_TO_TOP as i32;
        assert_eq!(
            orders,
            [(bottom_to_top, vec![low.to_string(), high.to_string()])],
            "{rule:?}"
        );
    }
}

/// The rows' order holds y above lower, but the authored order demands
/// lower above y. Only row offsets conflict, no coordinate across rows:
/// there is no room to recommend, whatever their name. Adding the two rows
/// cancels both offsets and asks for a positive separation: widening cannot
/// turn the rows round.
#[test]
fn a_row_offset_named_y_is_no_y_coordinate_to_the_room() {
    let run = row_named_y();
    let conflict = conflict(&run.result);
    let rows: BTreeSet<BTreeSet<(String, i64)>> = conflict
        .rows
        .iter()
        .map(|r| {
            r.terms
                .iter()
                .map(|t| (t.variable.clone(), t.coefficient))
                .collect()
        })
        .collect();
    let row =
        |a: i64, b: i64| BTreeSet::from([("$row.y".to_string(), a), ("$row.lower".to_string(), b)]);
    assert_eq!(rows, BTreeSet::from([row(1, -1), row(-1, 1)]));
    assert!(conflict.rows.iter().map(|r| r.lower).sum::<i64>() > 0);
    let axes: BTreeSet<i32> = conflict
        .rows
        .iter()
        .flat_map(|r| r.axes.iter().map(|a| a.to_i32()))
        .collect();
    assert_eq!(
        axes,
        BTreeSet::from([lowering::conflict_row::Axis::AXIS_NONE as i32])
    );
    assert!(
        matches!(run.room.result, Some(Given::NoRoom(_))),
        "{:?}",
        run.room
    );
}

/// A 4 um track between layerless row bounds needs its m2 space on either
/// side. The envelopes extend beyond those bounds, already leaving part of
/// that space. The failed request's room frees the pinned gap; needed_room
/// keeps it pinned, so returns a conflict instead, the track's y between the
/// two pinned offsets, not a failure of an unrelated coordinate or of the
/// bottom gap; and of no rows, none.
#[test]
fn the_needed_room_keeps_pinned_gaps_and_none_without_rows() {
    let run = needed();
    let request = &run.request;
    conflict(&run.result);
    let Some(Given::Room(room)) = &run.room.result else {
        panic!("a room: {:?}", run.room);
    };
    let gaps: Vec<(String, String, i64)> = room
        .gaps
        .as_option()
        .expect("the room's gaps")
        .gaps
        .iter()
        .map(|g| (g.upper.clone(), g.lower.clone(), g.least))
        .collect();
    let rows = pinned_rows();
    let (upper, lower, bottom) = (
        envelope(&rows, "upper"),
        envelope(&rows, "lower"),
        envelope(&rows, "vss"),
    );
    let object = |name: &str| {
        request
            .objects
            .as_option()
            .expect("the objects")
            .objects
            .iter()
            .find(|o| o.name == name)
            .and_then(|o| o.rect.as_option().cloned())
            .unwrap_or_else(|| panic!("the object {name}"))
    };
    let extra = object("row.upper").y0 - upper.y0 + lower.y1 - object("row.lower").y1;
    assert_eq!(
        gaps,
        [
            (
                "upper".to_string(),
                "lower".to_string(),
                4000 + 2 * m2_space() - extra
            ),
            ("lower".to_string(), "vss".to_string(), lower.y0 - bottom.y1),
        ]
    );
    let Some(Given::Room(needed)) = &run.needed.result else {
        panic!("a room: {:?}", run.needed);
    };
    assert!(needed.gaps.as_option().is_none(), "{needed:?}");
    let names: BTreeSet<String> = needed
        .conflict
        .as_option()
        .expect("its conflict")
        .rows
        .iter()
        .flat_map(|r| r.terms.iter().map(|t| t.variable.clone()))
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "w0.y".to_string(),
            "$row.upper".to_string(),
            "$row.lower".to_string()
        ])
    );
    assert!(
        matches!(run.unrowed.result, Some(Given::NoRoom(_))),
        "{:?}",
        run.unrowed
    );
}
