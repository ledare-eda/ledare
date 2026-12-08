// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps on one wire, judged by what each via's own least
//! pad needs, a matched device's where its strap's contact is marked:
//! gates_offset.stk sampled on both PDKs, by its straps' marks and the
//! statements that clear them (`expansion_e2`'s cases of `gates_block`),
//! refused under the figure where the rule doesn't take the pair
//! (gates_offset_untaken.stk), and else joined on one via by a reach to the
//! hand-off and on a via each past it.

use expansion_cases::expansion_e2;

#[test]
fn gate_straps_are_judged_by_what_their_own_vias_pads_need() {
    expansion_e2::run_gate_straps_are_judged_by_what_their_own_vias_pads_need();
}
