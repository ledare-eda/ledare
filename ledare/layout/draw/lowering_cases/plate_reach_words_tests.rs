// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of plate_reach_test.py's two refusals that it read
//! (routing/lowering's `lowering_cases::plate_reach`), as the drawing words
//! a lowering's failure (failure_words' `text`, `str` of its Unproven):
//! each the Python's whole, read at the base, which holds what the
//! Python's test held of it. Where the plate is all that the proof lacks,
//! the plate's space and reach; and a leg that ends within the reach, the
//! stub's lack of the unit and why no order keeps them apart.

use lowering_cases::failure;
use lowering_cases::plate_reach::build;

/// The words of the plate's lack, a leg's foot within 1.2 um of it.
const WORDED: &str = "v0 (m4, bottom) and existing geometry (m4, bottom) lack a proven separation of 1.2 um from a MIM capacitor's bottom plate as the decks grow it 1.06 um from its top plate, whatever the net; add a spatial order between the relevant segments, junctions or placed objects, or change the explicit path. No detour was chosen. (7 more pairs lack one too)";

/// The words of a leg that ends within the reach, the units held.
const WITHIN: &str = "stub0 (m4, bottom) and unit0 (m4, bottom) lack a proven separation of 1.2 um from a MIM capacitor's bottom plate as the decks grow it 1.06 um from its top plate, whatever the net; no order can keep them apart: every relation contradicts the differences:\n\
                      \x20 unit0 below stub0 on m4: these 3 can't all hold, as they add up to 0 >= 9.665 um:\n\
                      \x20   order completed: unit0 below stub0: unit0 below stub0 on m4, 1.2 um apart on m4 by unit0's own space: v0.y >= 7.54 um\n\
                      \x20   v0: its end pads' room on m4 by its cuts: $room.v0.m4.y1 >= v0.y + 0.205 um\n\
                      \x20   order completed: v0 below unit0: v0 below unit0 on m4, keeping the room of v0's end pad on m4, which no_end_pads('bottom', layers='m4', at='v0', why=...) would release, 1.2 um apart on m4 by unit0's own space: $room.v0.m4.y1 <= -1.92 um\n\
                      \x20 stub0 below unit0 on m4: these 2 can't all hold, as they add up to 0 >= 1.76 um:\n\
                      \x20   order completed: stub0 below unit0: stub0 below unit0 on m4, 1.2 um apart on m4 by unit0's own space: b0.y <= -2.06 um\n\
                      \x20   b0: native m4 pin window lower y: b0.y >= -0.3 um\n\
                      \x20 stub0 left of unit0 on m4: these 2 can't all hold, as they add up to 0 >= 4.44 um:\n\
                      \x20   order completed: stub0 left of unit0: stub0 left of unit0 on m4, 1.2 um apart on m4 by unit0's own space: b0.x <= -1.34 um\n\
                      \x20   b0: native m4 pin window lower x: b0.x >= 3.1 um\n\
                      \x20 unit0 left of stub0 on m4: these 2 can't all hold, as they add up to 0 >= 4.44 um:\n\
                      \x20   order completed: unit0 left of stub0: unit0 left of stub0 on m4, 1.2 um apart on m4 by unit0's own space: b0.x >= 7.54 um\n\
                      \x20   b0: native m4 pin window upper x: b0.x <= 3.1 um\n\
                      Change what these rows state, or the explicit path. No detour was chosen. (3 more pairs lack one too)";

#[test]
fn the_plates_lack_is_worded() {
    let words = failure_words::text(&failure(&build("gf180mcuD", 1500, false).result));
    assert_eq!(words, WORDED);
}

#[test]
fn a_leg_that_ends_within_the_reach_is_refused_in_its_words() {
    let words = failure_words::text(&failure(&build("gf180mcuD", 440, true).result));
    assert_eq!(words, WITHIN);
}
