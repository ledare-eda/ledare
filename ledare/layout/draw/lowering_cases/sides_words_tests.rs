// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of sides_test.py's rooms test's refusal (routing/lowering's
//! `lowering_cases::sides`, `on_rows` with the gap pinned), as the drawing
//! words a lowering's failure (failure_words' `text`, `str` of its
//! ConstraintError): the Python's whole, read at the base, its first row
//! the side's. The lowering's crate holds the conflict's rows, which a
//! failure's words show only so far; the words are the drawing's to give,
//! below the routing.

use lowering_cases::sides::on_rows;
use lowering_cases::{failure, first, result_of};

/// The refusal's words, as the Python's `str(failed)` gave them.
const WORDS: &str = "contradictory geometry constraints: these 5 can't all hold, as they add up to \
                     0 >= 0.11 um:\n  \
                     side('vp', 'obstacle', 'above', layer='m2'): $pad.vp.m2.y0 >= 1.14 um\n  \
                     vp: its m2 by its cuts: vp.y = $pad.vp.m2.y0 + 0.13 um\n  \
                     vp at p: p.y = vp.y\n  \
                     p: native m1 pin window upper y: $row.upper >= p.y - 0.16 um\n  \
                     upper above lower as placed (0 nm), pinned: $row.upper <= 1 um";

#[test]
fn a_rooms_refusal_names_the_stated_side_in_its_words() {
    let result = result_of(&first(on_rows(false)));
    assert_eq!(failure_words::text(&failure(&result)), WORDS);
}
