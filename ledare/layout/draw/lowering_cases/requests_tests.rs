// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! requests_test.py's `RequestsTest` (requests.rs): where the solve moves
//! the native rows, the first request's decision, built again field by
//! field, draws through the drawing request, sent through its message and
//! back, what the drawing's own lowering of the same first request draws
//! (`lowered_from`), and both drawings applied leave the same cell on the
//! same rows; a drawing request's message, edited as its records could hold
//! it otherwise, is read by the lowering's messages and drawn, and one
//! whose decision's member names no via is refused in its words; and where
//! the solve leaves the rows, the first request draws what the drawing's
//! own lowering draws.

use std::collections::BTreeSet;

use buffa::Message;
use lowering_cases::{Given, decision_again, drawn, refused, rows_read};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::requests::{
    BothWays, Lowering, both_ways, equal, left_rows, messages_taken, misnamed_drawn, on_frames,
    on_rows, rows, with_stated_vias,
};
use rows_cases::{Placed, rect_of};

/// What the drawing's own lowering gave, as its result's message.
fn by_lower(lowered: &draw_lowering::Lowered) -> lowering::Result {
    lowering::Result::decode_from_slice(&lowered.result).expect("the drawing's lowering's result")
}

/// The lowering of `make`'s arguments decides, and the decision built
/// again draws what the drawing's own lowering of the same first request
/// draws (request_checks.py's `assert_drawn_by_the_decision`, whose other
/// side was lowered.py's `lower`): the decision built again equal to it,
/// field by field and byte for byte; its drawing request, through its
/// message and back, the one built, which the lowering's messages read; the
/// replay's first and drawing requests those that the drawing's lowering
/// sent; what each drew, its choices and the rows placed again the same;
/// and each applied, to a layout of its own, the same cell on those rows.
fn drawn_by_the_decision(make: fn() -> Lowering) -> BothWays {
    let run = both_ways(make);
    assert_eq!(run.rebuilt, run.decision);
    assert_eq!(run.rebuilt.encode_to_vec(), run.decision.encode_to_vec());
    assert_eq!(run.through, run.built);
    lowering_cases::drawing_read(&run.through).expect("the drawing read");
    let [replay_first, replay_drawing, first, drawing] = &run.asked[..] else {
        panic!("four requests: {}", run.asked.len());
    };
    assert_eq!((replay_first, replay_drawing), (first, drawing));
    let lowered = by_lower(&run.lowered);
    assert_eq!(drawn(&run.drawn), drawn(&lowered));
    assert_eq!(lowering_cases::choices(&run.drawn), run.lowered.choices);
    assert_eq!(run.lowered.moved.as_ref(), Some(&run.moved));
    assert_eq!(
        run.replayed.placed.drawing.cell,
        run.production.placed.drawing.cell
    );
    assert_eq!(run.replayed.rows(), run.moved);
    assert_eq!(run.production.rows(), run.moved);
    run
}

/// The rows' envelope `name`, its rectangle.
fn envelope(placed: &Placed, name: &str) -> cell_rust_proto::ledare::Rect {
    placed
        .row(name)
        .envelope
        .into_option()
        .expect("the row's envelope")
}

#[test]
fn a_decision_built_again_draws_the_rows_cell() {
    let before = rows(None);
    let (upper, lower) = (envelope(&before, "upper"), envelope(&before, "lower"));
    let run = drawn_by_the_decision(on_rows);
    assert!(
        run.decision.gaps[0] > upper.y0 - lower.y1,
        "{:?}",
        run.decision.gaps
    );
}

/// The decision names the rows and the frames whose offsets the solve
/// decides, by the client's names: every row but the first frame's bottom
/// one, lt, which stays where it stands, as does the first frame; and frame
/// two across by as much as the gap between the frames widens, the first
/// frame standing where it stood.
#[test]
fn a_decision_built_again_draws_the_frames_cell() {
    let before = on_frames().rows();
    let framed = &before.rows.as_option().expect("the rows").frames;
    let (left, right) = (&framed[0], &framed[1]);
    let at = |f: &placed_rust_proto::ledare::rows::Frame| {
        f.envelope
            .as_option()
            .cloned()
            .expect("the frame's envelope")
    };
    let placed = at(right).x0 - at(left).x1;
    let run = drawn_by_the_decision(on_frames);
    let decision = &run.decision;
    assert!(decision.apart[0] > placed, "{:?}", decision.apart);
    let names: Vec<String> = before
        .rows
        .as_option()
        .expect("the rows")
        .rows
        .iter()
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(names, ["left", "lt", "right", "rt"]);
    let offsets: Vec<&str> = decision
        .row_offsets
        .iter()
        .map(|o| o.row.as_str())
        .collect();
    assert_eq!(offsets, ["left", "right", "rt"]);
    let frames: Vec<(&str, i64)> = decision
        .frame_offsets
        .iter()
        .map(|o| (o.frame.as_str(), o.offset))
        .collect();
    assert_eq!(frames, [("two", right.offset + decision.apart[0] - placed)]);
}

/// VIAS on the rows, v stated to keep one cut: the decision's stated vias,
/// and v's choice of one cut among its choices.
#[test]
fn a_decision_with_stated_vias_draws_the_rows_cell() {
    let run = drawn_by_the_decision(with_stated_vias);
    assert_eq!(run.decision.stated, ["v"]);
    assert!(run.decision.choices.iter().any(|c| c.name == "v"));
}

/// Equal coverage over the matched pair, both columns crossing its band:
/// the decision's crossings, which the draw pass holds.
#[test]
fn a_decision_with_crossings_draws_the_pairs_cell() {
    let run = drawn_by_the_decision(equal);
    let owners: BTreeSet<&str> = run
        .decision
        .crossings
        .iter()
        .map(|c| c.owner.as_str())
        .collect();
    assert_eq!(owners, BTreeSet::from(["a", "b"]));
}

/// The rows pinned where the track fits: no decision, and the first request
/// draws what the drawing's own lowering of it draws (lowered.py's
/// `lower`), the same request, choices and cell, the rows unmoved; and x's
/// track w, 4 um wide, between the rows.
#[test]
fn rows_that_the_solve_leaves_are_drawn_by_the_first_request() {
    let run = left_rows();
    assert!(
        matches!(run.decided.result, Some(Given::Decision(_))),
        "{:?}",
        run.decided
    );
    let [_, replayed, by_lowered] = &run.asked[..] else {
        panic!("three requests: {}", run.asked.len());
    };
    assert_eq!(replayed, by_lowered);
    assert!(run.lowered.moved.is_none());
    let lowered = by_lower(&run.lowered);
    assert_eq!(drawn(&run.drawn), drawn(&lowered));
    assert_eq!(lowering_cases::choices(&run.drawn), run.lowered.choices);
    assert_eq!(
        run.replayed.placed.drawing.cell,
        run.production.placed.drawing.cell
    );
    let w: Vec<(&str, i64, i64, i64, i64)> = drawn(&run.drawn)
        .shapes
        .iter()
        .filter(|o| o.owner == "w")
        .map(|o| {
            let shape = o.shape.as_option().expect("its shape");
            let r = rect_of(shape);
            (shape.layer.as_str(), r.x0, r.y0, r.x1, r.y1)
        })
        .collect();
    // x's m2 track, 4 um wide by the width wide, from w0's pin to w1's.
    assert_eq!(w, [("m2", -12000, 2050, 12000, 6050)]);
}

/// The edits of a drawing request's message that its records could hold
/// otherwise and that the lowering reads as they are, on STACKED's on the
/// rows: each read by the lowering's messages, its decision written again
/// equal to its own and its rows read with the edit, and drawn by the
/// drawing request. The drawing request pins the rows, so that it reads
/// neither the steps nor the stated gaps: those two edits through the first
/// request too, which reads each. A step whose row names none limits
/// nothing, so the first request decides or draws; with no gap stated,
/// every gap is pinned as placed, where the track doesn't fit, a conflict.
#[test]
fn what_the_messages_take_is_drawn() {
    let run = messages_taken();
    let message = &run.written.drawing;
    let decision = message.decision.as_option().expect("the decision");
    assert!(
        decision
            .choices
            .iter()
            .any(|c| c.options[0].ways.len() == 2),
        "a choice whose options take two cuts"
    );
    let members: Vec<Vec<&str>> = decision
        .choices
        .iter()
        .map(|c| c.members.iter().map(|m| m.via.as_str()).collect())
        .collect();
    assert_eq!(members, [vec!["v"], vec!["u"]]);
    let rows = message
        .first
        .as_option()
        .and_then(|f| f.placed.as_option())
        .and_then(|p| p.native_rows.as_option())
        .expect("the first request's rows");
    assert!(!rows.objects.is_empty() && !rows.reaches.is_empty() && rows.stated.len() == 2);
    let read = rows_read(message).expect("the rows read");
    for (name, edited, result, carried) in &run.drawn {
        // The round trip through the lowering's own messages covers the
        // decision alone: they write a drawing request's decision again
        // (`encoding::decision_message`), but the lowering only reads
        // requests and the drawing builds them as messages of its own, so
        // that no encoder of their rows or first request is the lowering's.
        // What the messages read of the rows carries each edit of them.
        let again = decision_again(edited)
            .unwrap_or_else(|words| panic!("{name}: the drawing read: {words}"));
        assert_eq!(
            again.encode_to_vec(),
            edited
                .decision
                .as_option()
                .expect("its decision")
                .encode_to_vec(),
            "{name}"
        );
        let mut expected = read.clone();
        for rows in &mut expected {
            carried(rows);
        }
        assert_eq!(
            rows_read(edited).expect("the rows read"),
            expected,
            "{name}"
        );
        assert!(
            matches!(result.result, Some(Given::Drawn(_))),
            "{name}: {result:?}"
        );
    }
    let [(stepped, decided), (unstated, pinned)] = &run.through_first[..] else {
        panic!("two edits through the first request");
    };
    assert!(
        matches!(decided.result, Some(Given::Decision(_) | Given::Drawn(_))),
        "{stepped}: {decided:?}"
    );
    let Some(Given::Failure(failure)) = &pinned.result else {
        panic!("{unstated}: a failure: {pinned:?}");
    };
    assert!(
        matches!(
            failure.failure,
            Some(lowering::__buffa::oneof::failure::Failure::Conflict(_))
        ),
        "{unstated}: a conflict: {failure:?}"
    );
    assert_eq!(
        failure_words::text(&lowering_cases::failure(pinned)),
        "contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 3.33 \
        um:\n  orders[0]: w above row.lower, w 4 um wide by width wide: v.y >= $row.lower + 3.005 \
        um\n  orders[0]: row.upper above w, w 4 um wide by width wide: $row.upper >= v.y + 3.005 \
        um\n  upper above lower as placed (240 nm), pinned: $row.lower >= $row.upper - 2.68 um",
        "{unstated}"
    );
}

/// A decision's choice whose member names no via of the graph, but no node,
/// a pin or a segment, which the draw pass read as a via's, is refused, on
/// STACKED's on the rows.
#[test]
fn a_member_that_names_no_via_is_refused() {
    let run = misnamed_drawn();
    let circuit = &run
        .written
        .request
        .circuit
        .as_option()
        .expect("the circuit")
        .name;
    let choice = &run
        .written
        .drawing
        .decision
        .as_option()
        .expect("the decision")
        .choices[0]
        .name;
    let members: Vec<&str> = run.refused.iter().map(|(member, _)| *member).collect();
    assert_eq!(members, ["absent", "w0", "w"]);
    for (member, result) in &run.refused {
        assert_eq!(
            refused(result),
            (
                Kind::REQUEST,
                format!(
                    "{circuit}: the decision's choice '{choice}' has member '{member}', which \
                    names no via of the graph"
                )
            )
        );
    }
}
