// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the drawing makes of native_access_test.py's `NativeAccessTest`'s
//! drawings and failures (native_access_cases, of layouts of no rows of the
//! bend's block), where the Python measured the layout that it applied
//! them to or read the words that it raised: the collector's drawing,
//! applied to a layout of no rows, its shapes drawn before the routing
//! first (rows_cases' `bare`), keeps those shapes before what it adds, in
//! their order, at both floor heights; the blocked collector's refusal,
//! handed to the drawing's own application (rows_cases'
//! `Placed::apply_refused`), leaves the cell as it was; and
//! each proof's lack said in the drawing's own words (failure_words'
//! `text`), whole.

use failure_words::text;
use lowering_cases::no_rows::segment_block;
use lowering_cases::{failure, first, result_of};
use lowering_rust_proto::ledare::lowering;
use native_access_cases::{collectors, narrow_notches, notches};
use rows_cases::{Placed, bare};

/// A layout of no rows of the bend's block on `pdk`, the shapes that
/// `request` was of drawn into it first, in their order, as the test drew
/// them; and what the lowering gave of `request`.
fn drawn_for(pdk: &str, request: &lowering::Request) -> (Placed, lowering::Result) {
    let mut placed = bare(segment_block(pdk, "bend"), pdk);
    placed.draw_all(request);
    (placed, result_of(&first(request.clone())))
}

#[test]
fn a_collectors_drawing_keeps_the_shapes_drawn_before_it_in_their_order() {
    for case in collectors() {
        let pdk = case.pdk;
        // The floor at offset 0, and 500 nm lower.
        for request in [&case.actual, &case.lowered] {
            let (mut placed, result) = drawn_for(pdk, request);
            let before = placed.drawing.cell.shapes.clone();
            placed.apply(&result);
            let after = &placed.drawing.cell.shapes;
            assert!(after.len() > before.len(), "{pdk}: something drawn");
            assert_eq!(after[..before.len()], before[..], "{pdk}");
        }
    }
}

#[test]
fn a_blocked_collectors_refusal_leaves_the_cell_as_it_was() {
    for case in collectors() {
        let (mut placed, result) = drawn_for(case.pdk, &case.blocked);
        placed.apply_refused(&result);
    }
}

/// What the words of a lack that an order would keep apart ask, after
/// what the proof lacks.
const AFTER: &str = "add a spatial order between the relevant segments, junctions or placed \
                     objects that keeps them apart, or change the explicit path. No detour was \
                     chosen.";

/// The words of the failure that `request` gives, as the drawing says
/// them.
fn said(request: &lowering::Request) -> String {
    text(&failure(&result_of(&first(request.clone()))))
}

#[test]
fn a_notch_too_narrow_to_fill_is_said_in_whole_words() {
    let found: Vec<(&str, String)> = notches()
        .into_iter()
        .filter(|notch| notch.strap.x0 != -1000)
        .map(|notch| (notch.pdk, said(&notch.request)))
        .collect();
    let words = |gap: &str, space: &str, across: &str, least: &str| {
        format!(
            "escape (m1, link) and existing geometry (m1, link), which the proof takes as one \
             conductor, face each other {gap} um apart, under m1's space of {space} um, and \
             nothing fills the gap between them: their common extent across it, {across} um, is \
             under m1's least width, {least} um, which a fill would be; {AFTER} (1 more pair \
             lacks one too)"
        )
    };
    assert_eq!(
        found,
        vec![
            ("gf180mcuD", words("0.08", "0.23", "0.21", "0.23")),
            ("sky130A", words("0.095", "0.14", "0.075", "0.14")),
        ]
    );
}

#[test]
fn a_narrow_notch_beside_a_landing_is_said_in_whole_words() {
    let found: Vec<String> = narrow_notches()
        .into_iter()
        .filter(|notch| notch.across < notch.width)
        .map(|notch| said(&notch.request))
        .collect();
    assert_eq!(
        found,
        vec![format!(
            "landing (m1, link) and existing geometry (m1, link), which the proof takes as one \
             conductor, face each other 0.225 um apart, under m1's space of 0.23 um, and nothing \
             fills the gap between them: their common extent across it, 0.225 um, is under m1's \
             least width, 0.23 um, which a fill would be; {AFTER}"
        )]
    );
}
