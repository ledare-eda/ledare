// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! sides_test.py's `SideStatementTest`'s test that lowers
//! (side_statements.rs): a side of a via that no lowering's graph holds,
//! which the lowering leaves to another graph's, and `finish`, which knows
//! that none will hold it, refuses.

use lowering_cases::{first, result_of};
use rows_cases::side_statements::unheld;

#[test]
fn a_side_whose_via_no_lowering_held_is_refused_at_finish() {
    let (mut case, request) = unheld();
    case.placed.apply(&result_of(&first(request)));
    let words = case.placed.finish().expect_err("finish refuses the side");
    assert!(
        words.contains(
            "side('vz', 'vq', 'left of', layer='m2'): vz is no via of the layout's routing"
        ),
        "{words}"
    );
}
