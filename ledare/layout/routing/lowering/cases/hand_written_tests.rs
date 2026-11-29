// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program's refusals of the requests written by hand
//! (lowering_cases' `hand_written`), each in its whole words.

use lowering_cases::hand_written::{
    LEAST, MOST, WAIVERS, assembled, extents, frames_across, frames_edge, frames_request, orders,
    reading, repeated_accesses, tall_request, waiver,
};
use lowering_cases::{Given, first, needed_room, refused, result_of};
use lowering_rust_proto::ledare::lowering::refused::Kind;

/// An access whose landing names no node, from pin pa on both PDKs and
/// from no pin of the routing, refused in the accesses' bounds' words
/// (assembled_test.py).
#[test]
fn an_access_that_lands_on_no_node_is_refused() {
    for m in assembled() {
        assert_eq!(
            refused(&result_of(&first(m))),
            (
                Kind::REQUEST,
                "acc: access needs a native pin, via and vertical side".to_string()
            )
        );
    }
}

/// A spacing whose distance, 2^62 times m2's least spacing, passes the 64
/// bits of a layout's lengths (reading_test.py).
#[test]
fn a_first_request_of_a_spacing_past_64_bits_is_refused() {
    assert_eq!(
        refused(&result_of(&first(reading()))),
        (
            Kind::REQUEST,
            format!(
                "spacing apart: times={} times m2's least spacing, 0.14 um, is past the 64 bits of \
                 a layout's lengths",
                1u64 << 62
            )
        )
    );
}

/// A difference that the solve can't hold in 64 bits, as its words give it.
fn difference(reason: &str, value: i128) -> String {
    format!(
        "{reason}: $zero - $zero >= {value} nm, past the 64 bits in which the solve holds a \
         difference"
    )
}

/// `distance` rounded up to the grid's 5 nm, as Python's `-(-d // 5) * 5`.
fn up_to_grid(distance: i128) -> i128 {
    -(-distance).div_euclid(5) * 5
}

/// An order of fixed objects whose distance, 4005 nm past -2^64, holds
/// whatever the coordinates, refused all the same; and one that can't
/// hold (past_64_bits_test.py's `ReviewTest`).
#[test]
fn orders_past_64_bits_are_refused() {
    let (most, least) = (i128::from(MOST), i128::from(LEAST));
    // A's right edge and the grid's space less B's left edge.
    let held = (least + 2000) + 5 - (most - 1999);
    assert_eq!(
        refused(&result_of(&first(orders("A", "B")))),
        (
            Kind::REQUEST,
            difference("orders[0]: A left of B", up_to_grid(held))
        )
    );
    let cant = (most - 999) + 5 - (least + 1000);
    assert_eq!(
        refused(&result_of(&first(orders("B", "A")))),
        (
            Kind::REQUEST,
            difference("orders[0]: B left of A", up_to_grid(cant))
        )
    );
}

/// Frames side by side whose shapes the rows' `facing` would compute past
/// 64 bits, refused before it takes them: the review's two requests
/// (past_64_bits_test.py's `FramesTest`).
#[test]
fn the_reviews_frames_are_refused() {
    let why = "frames left and right: their shapes apart by the rules between them";
    let most = i128::from(MOST);
    for (rows, said) in [
        (
            frames_across(),
            format!(
                "{why}: {} nm across, as far as the rules between their shapes reach, past the \
                 64 bits in which the rules take a distance",
                most + 40
            ),
        ),
        (
            frames_edge(),
            format!(
                "{why}: frame right's shape 0, on m1, has an edge at {} nm where the rows stand, \
                 past the 64 bits in which the rules take a coordinate",
                most - 1002 + 2000
            ),
        ),
    ] {
        assert_eq!(
            refused(&result_of(&first(frames_request(rows)))),
            (Kind::REQUEST, said)
        );
    }
}

/// A wire and the metal of its net beside it, along y and along x, their
/// common extent within 64 bits and past them, which a first request
/// refuses as far as the decks' 32 bits; the room that it needs proves
/// nothing, so meets no such bound, and the request, of no native rows,
/// needs none (past_64_bits_test.py's `FillsAndProofTest`).
#[test]
fn a_gap_whose_extent_passes_64_bits() {
    for (height, transposed) in extents() {
        let wire = if transposed {
            geometry::Rect::new(-height, 0, height, 140)
        } else {
            geometry::Rect::new(0, -height, 140, height)
        };
        let m = tall_request(height, transposed);
        assert_eq!(
            refused(&result_of(&first(m.clone()))),
            (
                Kind::REQUEST,
                format!(
                    "m1 (x): {wire}, with the rules' 140 nm around it, past the 32 bits in which \
                     the decks take a coordinate"
                )
            ),
            "{height} {transposed}"
        );
        let room = result_of(&needed_room(m));
        assert!(
            matches!(room.result, Some(Given::NoRoom(true))),
            "{height} {transposed}: {room:?}"
        );
    }
}

/// A waiver by its members' paths that names part of the group that the
/// rows record, or that names devices both ways, refused by the shared
/// check (statements.rs's `matched_statement_problem`), in the program's
/// result (matched_gates_test.py's `PlacedGatesTest`).
#[test]
fn a_waiver_by_paths_of_no_recorded_group_is_refused() {
    for (members, words) in WAIVERS {
        assert_eq!(
            refused(&result_of(&first(waiver(members)))),
            (Kind::REQUEST, words.to_string()),
            "{members:?}"
        );
    }
}

/// Two accesses of one name are refused as the graph's other repeated
/// names are, the request malformed, in the reading's words
/// (graph_messages.rs's `check_graph`), which lowered.py raised as a
/// LayoutError (lowered_test.py's
/// `test_a_graph_that_repeats_a_name_is_refused_in_the_conversions_words`).
#[test]
fn repeated_accesses_are_refused() {
    assert_eq!(
        lowering_cases::malformed(&first(repeated_accesses())),
        "lower: - is malformed: request.graph: graph.accesses: the name 'acc' repeats, where the \
         lowering asks for unique names"
    );
}
