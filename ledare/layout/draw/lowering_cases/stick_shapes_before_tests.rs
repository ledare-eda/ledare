// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the lowering program drew of `shapes_before_test.py`'s five cases
//! (`stick_cases::stick_shapes_before`): reversing `placed.shapes` draws the
//! exact same finished `Library` bytes, and where any gap is free, drawing
//! again in reverse at the derived gaps pinned draws the same finished
//! `Library` bytes from different initial row/frame gaps.

use stick_cases::stick_shapes_before::{all_cases, run_case};

fn check_case(index: usize) {
    let cases = all_cases();
    let case = &cases[index];
    let run = run_case(case);
    assert_eq!(
        run.reversed_cells, run.derived_cells,
        "{}: reversed shapes drew a different cell",
        case.id
    );
    if let Some(pinned) = run.pinned {
        assert_eq!(
            pinned.cells, run.derived_cells,
            "{}: pinned derived gaps in reverse drew a different cell",
            case.id
        );
        assert_ne!(
            pinned.pinned_gaps, pinned.first_gaps,
            "{}: rows did not move at derived gaps",
            case.id
        );
    }
}

#[test]
fn crossings_latch_below_resets_gf180mcud() {
    check_case(0);
}

#[test]
fn crossings_latch_below_resets_sky130a() {
    check_case(1);
}

#[test]
fn crossings_quad_sky130a() {
    check_case(2);
}

#[test]
fn frames_top_gaps_auto_gf180mcud() {
    check_case(3);
}

#[test]
fn frames_bottom_gaps_at_least_2500_1000_sky130a() {
    check_case(4);
}
