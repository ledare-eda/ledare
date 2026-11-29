// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program drew of the lowering's cases of pins alone, no rows,
//! that the Python applied to its layout and measured there
//! (lowering_cases' `no_rows`, site_bounds_test.py's `SolvedBoundsTest`
//! and `ManyMembersTest`): each request's drawing applied to a layout of
//! no rows of the bend's block on gf180mcuD, its shapes drawn before the
//! routing first (rows_cases' `bare`).

use lowering_cases::no_rows::{COLLECTORS, collected, junction_edges, least_area, segment_block};
use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;
use rows_cases::{Placed, bare, points};

/// `request` lowered and its drawing applied to a layout of no rows of the
/// bend's block on gf180mcuD, its shapes drawn before the routing first:
/// the layout and the result.
fn applied(request: lowering::Request) -> (Placed, lowering::Result) {
    let mut placed = bare(segment_block("gf180mcuD", "bend"), "gf180mcuD");
    placed.draw_all(&request);
    let result = result_of(&first(request));
    placed.apply(&result);
    (placed, result)
}

/// The m1 wire of another pin to the right edge, below, which the
/// junction's pads reach past, as far as the applied cell's box stands
/// past j: 260 nm at one cut; at two along y, 250, the pad that G13 would
/// draw at either cut of v2's m3 pad, a line of its own, 380 + 2 * 60 nm
/// wide, whose room the edge holds, past their 190 (decisions/routing.md,
/// "The lowering keeps the room of the end pad ...").
#[test]
fn the_junctions_pads_set_the_edge() {
    for (request, reach) in junction_edges() {
        let (placed, result) = applied(request);
        let j = points(drawn(&result))["j"].0;
        assert_eq!(placed.bbox().x1 - j, reach);
    }
}

/// A run on m2 from a via on a pin to one whose x is free, both stated at
/// one cut: 140 nm long, as minimum area needs; the drawing applied.
#[test]
fn minimum_area_sets_the_run_between_two_choices() {
    let (_, result) = applied(least_area());
    let x = points(drawn(&result));
    assert_eq!(x["vq"].0 - x["vp"].0, 140);
}

/// A collector of 3, 6 and 12 contacts on one m2 track, one group stated at
/// one cut, which splits it into a choice each: each draws, one cut at
/// each via, the drawing applied, as the decide pass's rows and joint
/// options grow by as many for each via, never as 3 to the power of the
/// vias (via_rows_choice_tests.rs).
#[test]
fn a_whole_group_stated_at_one_cut_grows_the_model_in_proportion() {
    for n in COLLECTORS {
        let case = collected(n);
        assert_eq!(case.vias.len(), n);
        let (_, result) = applied(case.request);
        let cuts = drawn(&result)
            .shapes
            .iter()
            .filter_map(|owned| owned.shape.as_option())
            .filter(|shape| shape.layer == "via1")
            .count();
        assert_eq!(cuts, n, "{n} contacts");
    }
}
