// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps on one wire, too near for a via each by what each
//! via's own least pad needs, a matched device's where its strap's contact
//! is marked: gates_offset.stk sampled on both PDKs, by its straps' marks
//! and the statements that clear them (`expansion_e2`'s cases of
//! `gates_block`).

use expansion_cases::expansion_e2;

#[test]
fn gate_straps_are_refused_by_what_their_own_vias_pads_need() {
    expansion_e2::run_gate_straps_are_refused_by_what_their_own_vias_pads_need();
}
