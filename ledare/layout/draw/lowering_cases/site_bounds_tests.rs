// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program drew of site_bounds_test.py's `SiteBoundsTest`
//! request (rows_cases' `site_bounds`).

use std::collections::BTreeSet;

use lowering_cases::{drawn, first, result_of};
use rows_cases::rect_of;
use rows_cases::site_bounds::junction_case;

/// Both vias at two cuts along y, their m2 pads 380 nm wide, as the drawing
/// draws them, applied to the layout; the edge that they set past the
/// junction is the lowering's cases' `the_junctions_pads_set_the_edge`, on
/// pins alone.
#[test]
fn an_edge_holds_the_pads_that_the_ways_taken_draw() {
    let (mut case, request) = junction_case();
    let result = result_of(&first(request));
    case.placed.apply(&result);
    let widths: BTreeSet<i64> = drawn(&result)
        .shapes
        .iter()
        .filter_map(|owned| owned.shape.as_option())
        .filter(|shape| shape.layer == "m2")
        .map(|shape| rect_of(shape).width())
        .collect();
    assert_eq!(widths, BTreeSet::from([380]));
}
