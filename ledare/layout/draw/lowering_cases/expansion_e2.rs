//! First 36 lowering tests ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (lines 765–1347, MR E2;
//! `proposals/layout_in_rust.md`, step 17).
//!
//! Each `run_*` function both runs the lowering (appending its
//! `LoweringRequest`s to `recorded`) and holds every assertion of the
//! corresponding Python test, so `expansion_e2_test` and `expansion_e2_parity`
//! execute the exact same sequence.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::{Rect, Side};
use graph_rust_proto::ledare::routing::{node, within};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows::object;

use crate::{LoweredFixture, PDKS};

const PREFIX: &str = "ledare.layout.stick.expansion.lowered_test.LoweredTest.";

type CaseEntry = (&'static str, fn(&mut Vec<lowering::LoweringRequest>));

const ALL: &[CaseEntry] = &[
    (
        "test_facing_contacts_lower_on_their_shared_vias",
        run_facing_contacts_lower_on_their_shared_vias,
    ),
    (
        "test_contacts_too_near_for_a_via_each_on_one_track_are_refused",
        run_contacts_too_near_for_a_via_each_on_one_track_are_refused,
    ),
    (
        "test_a_shared_track_lowers_between_its_rows",
        run_a_shared_track_lowers_between_its_rows,
    ),
    (
        "test_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror",
        run_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror,
    ),
    (
        "test_facing_gate_straps_lower_on_their_shared_via",
        run_facing_gate_straps_lower_on_their_shared_via,
    ),
    (
        "test_facing_gate_straps_lower_on_one_via_that_is_its_own_image",
        run_facing_gate_straps_lower_on_one_via_that_is_its_own_image,
    ),
    (
        "test_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on",
        run_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on,
    ),
    (
        "test_a_resistors_terminal_lowers_landed_on",
        run_a_resistors_terminal_lowers_landed_on,
    ),
    (
        "test_columns_lower_through_their_joins_to_the_edges",
        run_columns_lower_through_their_joins_to_the_edges,
    ),
    (
        "test_a_wire_to_an_edge_lowers_with_its_pin_there",
        run_a_wire_to_an_edge_lowers_with_its_pin_there,
    ),
    (
        "test_pins_reach_their_edges_with_and_without_a_mirror",
        run_pins_reach_their_edges_with_and_without_a_mirror,
    ),
    (
        "test_only_a_pins_own_metal_reaches_past_the_rest",
        run_only_a_pins_own_metal_reaches_past_the_rest,
    ),
    (
        "test_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn",
        run_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn,
    ),
    (
        "test_a_column_lowers_landed_between_two_contacts",
        run_a_column_lowers_landed_between_two_contacts,
    ),
    (
        "test_a_column_over_contacts_lowers_on_the_middle_or_between_two",
        run_a_column_over_contacts_lowers_on_the_middle_or_between_two,
    ),
    (
        "test_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact",
        run_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact,
    ),
    (
        "test_a_left_of_against_a_part_lowers_beside_its_contacts_supports",
        run_a_left_of_against_a_part_lowers_beside_its_contacts_supports,
    ),
    (
        "test_a_rails_contacts_landings_and_metal_beyond_its_ends_lower",
        run_a_rails_contacts_landings_and_metal_beyond_its_ends_lower,
    ),
    (
        "test_a_rails_gate_straps_lower_strapped_to_it",
        run_a_rails_gate_straps_lower_strapped_to_it,
    ),
    (
        "test_straps_between_rows_a_diode_and_beside_a_rail_lower",
        run_straps_between_rows_a_diode_and_beside_a_rail_lower,
    ),
    (
        "test_straps_land_at_their_rails_ends",
        run_straps_land_at_their_rails_ends,
    ),
    (
        "test_a_strap_after_empty_brackets_lands_on_its_rails_right_end",
        run_a_strap_after_empty_brackets_lands_on_its_rails_right_end,
    ),
    (
        "test_passive_terminals_joined_by_straps_lower",
        run_passive_terminals_joined_by_straps_lower,
    ),
    (
        "test_a_column_over_a_contact_that_shares_a_via_rises_from_it",
        run_a_column_over_a_contact_that_shares_a_via_rises_from_it,
    ),
    (
        "test_a_pin_between_two_landings_and_a_rails_own_pin_lower",
        run_a_pin_between_two_landings_and_a_rails_own_pin_lower,
    ),
    (
        "test_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well",
        run_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well,
    ),
    (
        "test_a_column_across_frames_lowers_in_the_order_stated",
        run_a_column_across_frames_lowers_in_the_order_stated,
    ),
    (
        "test_a_frame_that_doesnt_exist_stands_nowhere",
        run_a_frame_that_doesnt_exist_stands_nowhere,
    ),
    (
        "test_two_columns_that_overlap_in_height_lower_in_their_order",
        run_two_columns_that_overlap_in_height_lower_in_their_order,
    ),
    (
        "test_columns_beside_the_bands_lower_beyond_their_ends",
        run_columns_beside_the_bands_lower_beyond_their_ends,
    ),
    (
        "test_a_column_lowers_within_its_bands_ends_by_its_centre_line",
        run_a_column_lowers_within_its_bands_ends_by_its_centre_line,
    ),
    (
        "test_a_column_of_no_run_lowers_held_by_its_junctions_point",
        run_a_column_of_no_run_lowers_held_by_its_junctions_point,
    ),
    (
        "test_two_tracks_whose_wires_pass_lower_in_their_order",
        run_two_tracks_whose_wires_pass_lower_in_their_order,
    ),
    (
        "test_tracks_whose_wires_dont_pass_lower_in_their_written_order",
        run_tracks_whose_wires_dont_pass_lower_in_their_written_order,
    ),
    (
        "test_a_rows_own_tracks_lower_within_the_bands_beyond_their_row",
        run_a_rows_own_tracks_lower_within_the_bands_beyond_their_row,
    ),
    (
        "test_a_rows_own_track_lowers_above_the_band_beyond_its_row",
        run_a_rows_own_track_lowers_above_the_band_beyond_its_row,
    ),
];

/// Every E2 case's full Python test ID and recorded `LoweringRequest`s.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    ALL.iter()
        .map(|&(name, run)| {
            let mut reqs = Vec::new();
            run(&mut reqs);
            let id: &'static str = Box::leak(format!("{PREFIX}{name}").into_boxed_str());
            (id, reqs)
        })
        .collect()
}

fn ok_lower(
    fixture: &str,
    pdk: &str,
    mirrored: bool,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, mirrored, recorded).unwrap_or_else(|err| {
        panic!(
            "{fixture} ({pdk}) unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    })
}

fn unlocated_words(refusal: &draw_lowering::LoweringRefusal) -> String {
    let failure = refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let result = lowering::Result {
        result: Some(lowering_cases::Given::Failure(Box::new(failure.clone()))),
        limits: refusal
            .limits
            .as_ref()
            .map_or_else(MessageField::none, |l| MessageField::some(l.clone())),
        ..Default::default()
    };
    failure_words::text(&lowering_cases::failure(&result))
}

fn end_name(end: Option<within::End>) -> &'static str {
    match end {
        Some(within::End::LEFT) => "left",
        Some(within::End::RIGHT) => "right",
        _ => "neither",
    }
}

pub fn run_facing_contacts_lower_on_their_shared_vias(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("contacts", pdk, false, recorded);
        let landings: Vec<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        let unique: BTreeSet<&str> = landings.iter().copied().collect();
        assert!(
            unique.len() < landings.len(),
            "{pdk}: expected shared via among {landings:?}"
        );
    }
}

pub fn run_contacts_too_near_for_a_via_each_on_one_track_are_refused(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let expected = [
        (
            "gf180mcuD",
            "via1",
            "\
t_tail.tail/pair.tail.sd.5.via (via1, tail) and t_tail.tail/tail.tail.sd.1.via (via1, tail) lack a proven separation, as shapes of one net that the routing doesn't join on via1; no relation keeps them apart on all the layers that it names together: each contradicts the differences there:
  t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via on via1, m1: these 4 can't all hold, as they add up to 0 >= 0.52 um:
    order completed: t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via: t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via on via1, m1: $pad.t_tail.tail/pair.tail.sd.5.via.via1.y0 >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.y1 + 0.26 um
    t_tail.tail/pair.tail.sd.5.via: its via1 by its cuts: t_tail.tail/pair.tail.sd.5.via.y >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.y0 + 0.13 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: right alignment: t_tail.tail/tail.tail.sd.1.via.y >= t_tail.tail/pair.tail.sd.5.via.y
    t_tail.tail/tail.tail.sd.1.via: its via1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.via1.y1 >= t_tail.tail/tail.tail.sd.1.via.y + 0.13 um
  t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via on via1, m1: these 4 can't all hold, as they add up to 0 >= 0.52 um:
    order completed: t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via: t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via on via1, m1: $pad.t_tail.tail/tail.tail.sd.1.via.via1.y0 >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.y1 + 0.26 um
    t_tail.tail/tail.tail.sd.1.via: its via1 by its cuts: t_tail.tail/tail.tail.sd.1.via.y >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.y0 + 0.13 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: right alignment: t_tail.tail/pair.tail.sd.5.via.y >= t_tail.tail/tail.tail.sd.1.via.y
    t_tail.tail/pair.tail.sd.5.via: its via1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.via1.y1 >= t_tail.tail/pair.tail.sd.5.via.y + 0.13 um
  t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via on via1, m1: these 7 can't all hold, as they add up to 0 >= 0.01 um:
    order completed: t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via: t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via on via1, m1: $pad.t_tail.tail/tail.tail.sd.1.via.via1.x0 >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.x1 + 0.26 um
    t_tail.tail/tail.tail.sd.1.via: its via1 by its cuts: t_tail.tail/tail.tail.sd.1.via.x >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.x0 + 0.13 um
    t_tail.tail/tail.tail.sd.1.escape: up alignment: tail.tail.sd.1.x >= t_tail.tail/tail.tail.sd.1.via.x
    tail.tail.sd.1: native m1 pin window upper x: tail.tail.sd.1.x <= 0.51 um
    pair.tail.sd.5: native m1 pin window lower x: pair.tail.sd.5.x >= 0 um
    t_tail.tail/pair.tail.sd.5.escape: down alignment: t_tail.tail/pair.tail.sd.5.via.x >= pair.tail.sd.5.x
    t_tail.tail/pair.tail.sd.5.via: its via1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.via1.x1 >= t_tail.tail/pair.tail.sd.5.via.x + 0.13 um
  t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via on via1, m1: these 7 can't all hold, as they add up to 0 >= 1.03 um:
    order completed: t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via: t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via on via1, m1: $pad.t_tail.tail/pair.tail.sd.5.via.via1.x0 >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.x1 + 0.26 um
    t_tail.tail/pair.tail.sd.5.via: its via1 by its cuts: t_tail.tail/pair.tail.sd.5.via.x >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.x0 + 0.13 um
    t_tail.tail/pair.tail.sd.5.escape: down alignment: pair.tail.sd.5.x >= t_tail.tail/pair.tail.sd.5.via.x
    pair.tail.sd.5: native m1 pin window upper x: pair.tail.sd.5.x <= 0 um
    tail.tail.sd.1: native m1 pin window lower x: tail.tail.sd.1.x >= 0.51 um
    t_tail.tail/tail.tail.sd.1.escape: up alignment: t_tail.tail/tail.tail.sd.1.via.x >= tail.tail.sd.1.x
    t_tail.tail/tail.tail.sd.1.via: its via1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.via1.x1 >= t_tail.tail/tail.tail.sd.1.via.x + 0.13 um
An order of them on via1 alone isn't ruled out: state one, or change what these rows state, or the explicit path. No detour was chosen.",
            "\
t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) (via1, tail) and t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) (via1, tail) lack a proven separation, as shapes of one net that the routing doesn't join on via1; no relation keeps them apart on all the layers that it names together: each contradicts the differences there:
  t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on via1, m1: these 4 can't all hold, as they add up to 0 >= 0.52 um:
    order completed: t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on via1, m1: $pad.t_tail.tail/pair.tail.sd.5.via.via1.y0 >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.y1 + 0.26 um
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its via1 by its cuts: t_tail.tail/pair.tail.sd.5.via.y >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.y0 + 0.13 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1 (shared_too_near.stk:12:33): right alignment: t_tail.tail/tail.tail.sd.1.via.y >= t_tail.tail/pair.tail.sd.5.via.y
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its via1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.via1.y1 >= t_tail.tail/tail.tail.sd.1.via.y + 0.13 um
  t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on via1, m1: these 4 can't all hold, as they add up to 0 >= 0.52 um:
    order completed: t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on via1, m1: $pad.t_tail.tail/tail.tail.sd.1.via.via1.y0 >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.y1 + 0.26 um
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its via1 by its cuts: t_tail.tail/tail.tail.sd.1.via.y >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.y0 + 0.13 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1 (shared_too_near.stk:12:33): right alignment: t_tail.tail/pair.tail.sd.5.via.y >= t_tail.tail/tail.tail.sd.1.via.y
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its via1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.via1.y1 >= t_tail.tail/pair.tail.sd.5.via.y + 0.13 um
  t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on via1, m1: these 7 can't all hold, as they add up to 0 >= 0.01 um:
    order completed: t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on via1, m1: $pad.t_tail.tail/tail.tail.sd.1.via.via1.x0 >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.x1 + 0.26 um
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its via1 by its cuts: t_tail.tail/tail.tail.sd.1.via.x >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.x0 + 0.13 um
    t_tail.tail/tail.tail.sd.1.escape (shared_too_near.stk:12:70): up alignment: tail.tail.sd.1.x >= t_tail.tail/tail.tail.sd.1.via.x
    tail.tail.sd.1 (shared_too_near.stk:12:70): native m1 pin window upper x: tail.tail.sd.1.x <= 0.51 um
    pair.tail.sd.5 (shared_too_near.stk:12:46): native m1 pin window lower x: pair.tail.sd.5.x >= 0 um
    t_tail.tail/pair.tail.sd.5.escape (shared_too_near.stk:12:46): down alignment: t_tail.tail/pair.tail.sd.5.via.x >= pair.tail.sd.5.x
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its via1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.via1.x1 >= t_tail.tail/pair.tail.sd.5.via.x + 0.13 um
  t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on via1, m1: these 7 can't all hold, as they add up to 0 >= 1.03 um:
    order completed: t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on via1, m1: $pad.t_tail.tail/pair.tail.sd.5.via.via1.x0 >= $pad.t_tail.tail/tail.tail.sd.1.via.via1.x1 + 0.26 um
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its via1 by its cuts: t_tail.tail/pair.tail.sd.5.via.x >= $pad.t_tail.tail/pair.tail.sd.5.via.via1.x0 + 0.13 um
    t_tail.tail/pair.tail.sd.5.escape (shared_too_near.stk:12:46): down alignment: pair.tail.sd.5.x >= t_tail.tail/pair.tail.sd.5.via.x
    pair.tail.sd.5 (shared_too_near.stk:12:46): native m1 pin window upper x: pair.tail.sd.5.x <= 0 um
    tail.tail.sd.1 (shared_too_near.stk:12:70): native m1 pin window lower x: tail.tail.sd.1.x >= 0.51 um
    t_tail.tail/tail.tail.sd.1.escape (shared_too_near.stk:12:70): up alignment: t_tail.tail/tail.tail.sd.1.via.x >= tail.tail.sd.1.x
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its via1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.via1.x1 >= t_tail.tail/tail.tail.sd.1.via.x + 0.13 um
An order of them on via1 alone isn't ruled out: state one, or change what these rows state, or the explicit path. No detour was chosen.
Where the diagram writes them:
shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.via: the via of the wire of \"tail\" on `t_tail` over one of `pair`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.via: the via of the wire of \"tail\" on `t_tail` over one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:33: t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: a piece of the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.escape: the escape from one of `tail`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: tail.tail.sd.1: one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:46: pair.tail.sd.5: one of `pair`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.escape: the escape from one of `pair`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^",
        ),
        (
            "sky130A",
            "m1",
            "\
t_tail.tail/pair.tail.sd.5.via (m1, tail) and t_tail.tail/tail.tail.sd.1.via (m1, tail) lack a proven separation, as shapes of one net that the routing doesn't join on m1; no order can keep them apart: every relation contradicts the differences:
  t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via on m1: these 4 can't all hold, as they add up to 0 >= 0.46 um:
    order completed: t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via: t_tail.tail/tail.tail.sd.1.via below t_tail.tail/pair.tail.sd.5.via on m1: $pad.t_tail.tail/pair.tail.sd.5.via.m1.y0 >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.y1 + 0.14 um
    t_tail.tail/pair.tail.sd.5.via: its m1 by its cuts: t_tail.tail/pair.tail.sd.5.via.y >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.y0 + 0.16 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: right alignment: t_tail.tail/tail.tail.sd.1.via.y >= t_tail.tail/pair.tail.sd.5.via.y
    t_tail.tail/tail.tail.sd.1.via: its m1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.m1.y1 >= t_tail.tail/tail.tail.sd.1.via.y + 0.16 um
  t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via on m1: these 4 can't all hold, as they add up to 0 >= 0.46 um:
    order completed: t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via: t_tail.tail/pair.tail.sd.5.via below t_tail.tail/tail.tail.sd.1.via on m1: $pad.t_tail.tail/tail.tail.sd.1.via.m1.y0 >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.y1 + 0.14 um
    t_tail.tail/tail.tail.sd.1.via: its m1 by its cuts: t_tail.tail/tail.tail.sd.1.via.y >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.y0 + 0.16 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: right alignment: t_tail.tail/pair.tail.sd.5.via.y >= t_tail.tail/tail.tail.sd.1.via.y
    t_tail.tail/pair.tail.sd.5.via: its m1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.m1.y1 >= t_tail.tail/pair.tail.sd.5.via.y + 0.16 um
  t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via on m1: these 7 can't all hold, as they add up to 0 >= 0.01 um:
    order completed: t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via: t_tail.tail/pair.tail.sd.5.via left of t_tail.tail/tail.tail.sd.1.via on m1: $pad.t_tail.tail/tail.tail.sd.1.via.m1.x0 >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.x1 + 0.14 um
    t_tail.tail/tail.tail.sd.1.via: its m1 by its cuts: t_tail.tail/tail.tail.sd.1.via.x >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.x0 + 0.13 um
    t_tail.tail/tail.tail.sd.1.escape: up alignment: tail.tail.sd.1.x >= t_tail.tail/tail.tail.sd.1.via.x
    tail.tail.sd.1: native m1 pin window upper x: tail.tail.sd.1.x <= 0.39 um
    pair.tail.sd.5: native m1 pin window lower x: pair.tail.sd.5.x >= 0 um
    t_tail.tail/pair.tail.sd.5.escape: down alignment: t_tail.tail/pair.tail.sd.5.via.x >= pair.tail.sd.5.x
    t_tail.tail/pair.tail.sd.5.via: its m1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.m1.x1 >= t_tail.tail/pair.tail.sd.5.via.x + 0.13 um
  t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via on m1: these 7 can't all hold, as they add up to 0 >= 0.79 um:
    order completed: t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via: t_tail.tail/tail.tail.sd.1.via left of t_tail.tail/pair.tail.sd.5.via on m1: $pad.t_tail.tail/pair.tail.sd.5.via.m1.x0 >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.x1 + 0.14 um
    t_tail.tail/pair.tail.sd.5.via: its m1 by its cuts: t_tail.tail/pair.tail.sd.5.via.x >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.x0 + 0.13 um
    t_tail.tail/pair.tail.sd.5.escape: down alignment: pair.tail.sd.5.x >= t_tail.tail/pair.tail.sd.5.via.x
    pair.tail.sd.5: native m1 pin window upper x: pair.tail.sd.5.x <= 0 um
    tail.tail.sd.1: native m1 pin window lower x: tail.tail.sd.1.x >= 0.39 um
    t_tail.tail/tail.tail.sd.1.escape: up alignment: t_tail.tail/tail.tail.sd.1.via.x >= tail.tail.sd.1.x
    t_tail.tail/tail.tail.sd.1.via: its m1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.m1.x1 >= t_tail.tail/tail.tail.sd.1.via.x + 0.13 um
Change what these rows state, or the explicit path. No detour was chosen.",
            "\
t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) (m1, tail) and t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) (m1, tail) lack a proven separation, as shapes of one net that the routing doesn't join on m1; no order can keep them apart: every relation contradicts the differences:
  t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on m1: these 4 can't all hold, as they add up to 0 >= 0.46 um:
    order completed: t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) below t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on m1: $pad.t_tail.tail/pair.tail.sd.5.via.m1.y0 >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.y1 + 0.14 um
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its m1 by its cuts: t_tail.tail/pair.tail.sd.5.via.y >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.y0 + 0.16 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1 (shared_too_near.stk:12:33): right alignment: t_tail.tail/tail.tail.sd.1.via.y >= t_tail.tail/pair.tail.sd.5.via.y
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its m1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.m1.y1 >= t_tail.tail/tail.tail.sd.1.via.y + 0.16 um
  t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on m1: these 4 can't all hold, as they add up to 0 >= 0.46 um:
    order completed: t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) below t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on m1: $pad.t_tail.tail/tail.tail.sd.1.via.m1.y0 >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.y1 + 0.14 um
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its m1 by its cuts: t_tail.tail/tail.tail.sd.1.via.y >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.y0 + 0.16 um
    t_tail.tail/pair.tail.sd.5-tail.tail.sd.1 (shared_too_near.stk:12:33): right alignment: t_tail.tail/pair.tail.sd.5.via.y >= t_tail.tail/tail.tail.sd.1.via.y
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its m1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.m1.y1 >= t_tail.tail/pair.tail.sd.5.via.y + 0.16 um
  t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on m1: these 7 can't all hold, as they add up to 0 >= 0.01 um:
    order completed: t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) left of t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) on m1: $pad.t_tail.tail/tail.tail.sd.1.via.m1.x0 >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.x1 + 0.14 um
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its m1 by its cuts: t_tail.tail/tail.tail.sd.1.via.x >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.x0 + 0.13 um
    t_tail.tail/tail.tail.sd.1.escape (shared_too_near.stk:12:70): up alignment: tail.tail.sd.1.x >= t_tail.tail/tail.tail.sd.1.via.x
    tail.tail.sd.1 (shared_too_near.stk:12:70): native m1 pin window upper x: tail.tail.sd.1.x <= 0.39 um
    pair.tail.sd.5 (shared_too_near.stk:12:46): native m1 pin window lower x: pair.tail.sd.5.x >= 0 um
    t_tail.tail/pair.tail.sd.5.escape (shared_too_near.stk:12:46): down alignment: t_tail.tail/pair.tail.sd.5.via.x >= pair.tail.sd.5.x
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its m1 by its cuts: $pad.t_tail.tail/pair.tail.sd.5.via.m1.x1 >= t_tail.tail/pair.tail.sd.5.via.x + 0.13 um
  t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on m1: these 7 can't all hold, as they add up to 0 >= 0.79 um:
    order completed: t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70) left of t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46) on m1: $pad.t_tail.tail/pair.tail.sd.5.via.m1.x0 >= $pad.t_tail.tail/tail.tail.sd.1.via.m1.x1 + 0.14 um
    t_tail.tail/pair.tail.sd.5.via (shared_too_near.stk:12:46): its m1 by its cuts: t_tail.tail/pair.tail.sd.5.via.x >= $pad.t_tail.tail/pair.tail.sd.5.via.m1.x0 + 0.13 um
    t_tail.tail/pair.tail.sd.5.escape (shared_too_near.stk:12:46): down alignment: pair.tail.sd.5.x >= t_tail.tail/pair.tail.sd.5.via.x
    pair.tail.sd.5 (shared_too_near.stk:12:46): native m1 pin window upper x: pair.tail.sd.5.x <= 0 um
    tail.tail.sd.1 (shared_too_near.stk:12:70): native m1 pin window lower x: tail.tail.sd.1.x >= 0.39 um
    t_tail.tail/tail.tail.sd.1.escape (shared_too_near.stk:12:70): up alignment: t_tail.tail/tail.tail.sd.1.via.x >= tail.tail.sd.1.x
    t_tail.tail/tail.tail.sd.1.via (shared_too_near.stk:12:70): its m1 by its cuts: $pad.t_tail.tail/tail.tail.sd.1.via.m1.x1 >= t_tail.tail/tail.tail.sd.1.via.x + 0.13 um
Change what these rows state, or the explicit path. No detour was chosen.
Where the diagram writes them:
shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.via: the via of the wire of \"tail\" on `t_tail` over one of `pair`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.via: the via of the wire of \"tail\" on `t_tail` over one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:33: t_tail.tail/pair.tail.sd.5-tail.tail.sd.1: a piece of the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: t_tail.tail/tail.tail.sd.1.escape: the escape from one of `tail`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:70: tail.tail.sd.1: one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                                                     ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:46: pair.tail.sd.5: one of `pair`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near.stk:12:46: t_tail.tail/pair.tail.sd.5.escape: the escape from one of `pair`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^",
        ),
    ];
    for (pdk, layer, want_unlocated, want_located) in expected {
        let err = LoweredFixture::lower("shared_too_near", pdk, false, recorded)
            .err()
            .unwrap_or_else(|| panic!("shared_too_near ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!(
                "{pdk}: expected Failure::Refused, got {:?}",
                err.refusal.failure
            );
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering failure"));
        let Some(lowering::failure::Failure::Unproven(unproven)) = &failure.failure else {
            panic!("{pdk}: expected Unproven, got {failure:?}");
        };
        let Some(lowering::unproven::Lacking::Unseparated(unsep)) = &unproven.lacking else {
            panic!("{pdk}: expected Unseparated, got {:?}", unproven.lacking);
        };
        assert_eq!(unsep.first, "t_tail.tail/pair.tail.sd.5.via");
        assert_eq!(unsep.second, "t_tail.tail/tail.tail.sd.1.via");
        assert_eq!(unsep.first_net, "tail");
        assert_eq!(unsep.second_net, "tail");
        assert_eq!(unsep.first_layer, layer);
        assert_eq!(unsep.second_layer, layer);
        let lack = unproven.lacks.first().expect("at least one lack");
        assert_eq!(lack.first, "t_tail.tail/pair.tail.sd.5.via");
        assert_eq!(lack.second, "t_tail.tail/tail.tail.sd.1.via");
        assert_eq!(lack.first_layer, layer);
        assert_eq!(lack.second_layer, layer);
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, want_located, "{pdk}");
    }
}

pub fn run_a_shared_track_lowers_between_its_rows(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("contacts", pdk, false, recorded);
        let points = f.points();
        let vias: Vec<i64> = points
            .iter()
            .filter(|(name, _)| name.starts_with("t_tail.tail/") && name.ends_with(".via"))
            .map(|(_, &(_, y))| y)
            .collect();
        let unique_y: BTreeSet<i64> = vias.iter().copied().collect();
        assert_eq!(unique_y.len(), 1, "{pdk}: vias y = {vias:?}");
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail = cell_tree::rect(objects["row.tail"].rect.as_option());
        assert!(tail.y1 < vias[0], "{pdk}: {} >= {}", tail.y1, vias[0]);
        assert!(vias[0] < pair.y0, "{pdk}: {} >= {}", vias[0], pair.y0);
        let escapes: Vec<Rect> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|owned| {
                let s = owned.shape.as_option()?;
                (owned.owner.starts_with("t_tail.tail/")
                    && owned.owner.ends_with(".escape")
                    && s.layer == "m1")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert!(
            escapes.iter().any(|r| r.y1 > pair.y0),
            "{pdk}: no escape above pair.y0 in {escapes:?}"
        );
        assert!(
            escapes.iter().any(|r| r.y0 < tail.y1),
            "{pdk}: no escape below tail.y1 in {escapes:?}"
        );
    }
}

pub fn run_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for (pdk, sum_um, min_um) in [("gf180mcuD", "1.02", "0.51"), ("sky130A", "0.78", "0.39")] {
        let err = LoweredFixture::lower("shared_too_near_mirrored", pdk, true, recorded)
            .err()
            .unwrap_or_else(|| panic!("shared_too_near_mirrored ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!(
                "{pdk}: expected Failure::Refused, got {:?}",
                err.refusal.failure
            );
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering failure"));
        let Some(lowering::failure::Failure::Conflict(conflict)) = &failure.failure else {
            panic!("{pdk}: expected Conflict, got {failure:?}");
        };
        assert!(
            conflict.conflict.as_option().is_some(),
            "{pdk}: expected a concrete conflict, got {conflict:?}"
        );
        let want_unlocated = format!(
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= {sum_um} um, each taken as many times as its number:
  2 x tail.tail.sd.1: native m1 pin window lower x: tail.tail.sd.1.x >= {min_um} um
  2 x t_tail.tail/tail.tail.sd.1.escape: up alignment: c@t_tail.x = tail.tail.sd.1.x
  1 x mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): mirror_x c@t_tail, its own image, about pair.outn.sd.2, pair.outp.sd.3 (x): 2 c@t_tail.x = 0 um"
        );
        let want_located = format!(
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= {sum_um} um, each taken as many times as its number:
  2 x tail.tail.sd.1 (shared_too_near_mirrored.stk:13:71): native m1 pin window lower x: tail.tail.sd.1.x >= {min_um} um
  2 x t_tail.tail/tail.tail.sd.1.escape (shared_too_near_mirrored.stk:13:71): up alignment: c@t_tail.x = tail.tail.sd.1.x
  1 x mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): mirror_x c@t_tail (shared_too_near_mirrored.stk:13:71), its own image, about pair.outn.sd.2 (shared_too_near_mirrored.stk:11:46), pair.outp.sd.3 (shared_too_near_mirrored.stk:12:46) (x): 2 c@t_tail.x = 0 um
Where the diagram writes them:
shared_too_near_mirrored.stk:13:71: tail.tail.sd.1: one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", [contacts(pair, \"tail\"), contacts(tail, \"tail\"), c])),
                                                                      ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:13:71: t_tail.tail/tail.tail.sd.1.escape: the escape from one of `tail`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", [contacts(pair, \"tail\"), contacts(tail, \"tail\"), c])),
                                                                      ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:13:71: c@t_tail: the via of the wire of \"tail\" on `t_tail` over the middle one of `tail`'s contacts of \"tail\", which `c` rises from
                t_tail := track(wire(\"tail\", [contacts(pair, \"tail\"), contacts(tail, \"tail\"), c])),
                                                                      ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:11:46: pair.outn.sd.2: one of `pair`'s contacts of \"outn\"
                t_outn := track(wire(\"outn\", contacts(pair, \"outn\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:12:46: pair.outp.sd.3: one of `pair`'s contacts of \"outp\"
                t_outp := track(wire(\"outp\", contacts(pair, \"outp\"), layer = \"m3\")),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:18:17: mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): the correspondence of a mirror_x
                mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^"
        );
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, &want_located, "{pdk}");
    }
}

pub fn run_facing_gate_straps_lower_on_their_shared_via(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("gates_facing", pdk, false, recorded);
        let landings: BTreeSet<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        assert_eq!(landings.len(), 1, "{pdk}: {landings:?}");
        let via = *landings.iter().next().expect("one via");
        assert_eq!(via, "t_bias.bias/upper.bias.gate.0.via");
        assert_eq!(f.graph.accesses.len(), 2);
        assert!(f.points().contains_key(via));
    }
}

pub fn run_facing_gate_straps_lower_on_one_via_that_is_its_own_image(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("gates_facing_mirrored", pdk, false, recorded);
        let landings: BTreeSet<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        assert_eq!(landings.len(), 1);
        let via = *landings.iter().next().expect("one via");
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        assert!(
            mirror
                .pairs
                .iter()
                .any(|p| p.first == via && p.second == via),
            "{pdk}: ({via}, {via}) not in {:?}",
            mirror.pairs
        );
        assert_eq!(f.points()[via].0, 0);
    }
}

pub fn run_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for (pdk, on_run) in [("gf180mcuD", true), ("sky130A", false)] {
        let f = ok_lower("capacitor", pdk, false, recorded);
        let landed = f.graph.nodes.iter().any(
            |n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.at.as_deref() == Some("cc.C1.a")),
        );
        assert_eq!(!landed, on_run, "{pdk}: nodes = {:?}", f.graph.nodes);
    }
}

pub fn run_a_resistors_terminal_lowers_landed_on(recorded: &mut Vec<lowering::LoweringRequest>) {
    let f = ok_lower("terminals", "gf180mcuD", false, recorded);
    let via = f
        .graph
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.at.as_deref() == Some("chain.R1.a") => Some(v),
            _ => None,
        })
        .expect("resistor landing via at chain.R1.a");
    assert_eq!((via.bottom.as_str(), via.top.as_str()), ("m1", "m2"));
    let terminal = f
        .rows
        .rows
        .as_option()
        .and_then(|r| r.pins.iter().find(|p| p.name == "chain.R1.a"))
        .and_then(|p| p.shape.as_option())
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .expect("chain.R1.a row pin");
    let owned = |layer: &str| -> Vec<Rect> {
        f.drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner == via.name && s.layer == layer && s.net == "outp")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect()
    };
    let cuts = owned("via1");
    let m1_pads = owned("m1");
    let m2_pads = owned("m2");
    assert!(!cuts.is_empty(), "resistor landing missing via1 cuts");
    assert_eq!(m1_pads.len(), 1, "expected 1 m1 landing pad: {m1_pads:?}");
    assert_eq!(m2_pads.len(), 1, "expected 1 m2 landing pad: {m2_pads:?}");
    assert!(
        terminal.contains(&m1_pads[0]),
        "m1 pad {} outside resistor terminal {terminal}",
        m1_pads[0]
    );
    for cut in &cuts {
        assert!(
            terminal.contains(cut),
            "via1 cut {cut} outside resistor terminal {terminal}"
        );
        assert!(
            m2_pads[0].contains(cut),
            "via1 cut {cut} outside m2 pad {}",
            m2_pads[0]
        );
    }
    let in_cell = |layer: &str, rect: Rect| {
        f.drawing.cell.shapes.iter().any(|s| {
            s.layer == layer && s.net == "outp" && cell_tree::rect(s.rect.as_option()) == rect
        })
    };
    assert!(in_cell("m1", m1_pads[0]), "m1 landing pad missing in cell");
    assert!(in_cell("m2", m2_pads[0]), "m2 landing pad missing in cell");
    for cut in &cuts {
        assert!(in_cell("via1", *cut), "via1 cut {cut} missing in cell");
    }
}

pub fn run_columns_lower_through_their_joins_to_the_edges(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("columns", pdk, false, recorded);
        assert!(f.graph.exports.iter().any(|e| e.run));
    }
}

pub fn run_a_wire_to_an_edge_lowers_with_its_pin_there(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("layer_change", "gf180mcuD", false, recorded);
    assert!(
        f.graph
            .exports
            .iter()
            .any(|e| e.segment == "t_outp.outp.change/outp_col-right")
    );
    let box_ = f.bbox();
    let pins = f.pin_rects();
    assert_eq!(
        pinning::unreached(&pins, &box_, &[("outp", "right"), ("outp", "top")]),
        Vec::<String>::new()
    );
    let m4_pins: Vec<Rect> = f
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "outp" && p.layer == "m4")
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .collect();
    let [right_pin] = m4_pins.as_slice() else {
        panic!("expected one m4 outp pin at right edge, got {m4_pins:?}");
    };
    assert_eq!(right_pin.reach(Side::Right), box_.reach(Side::Right));
    let m3_pins: Vec<Rect> = f
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "outp" && p.layer == "m3")
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .collect();
    let [top_pin] = m3_pins.as_slice() else {
        panic!("expected one m3 outp pin at top edge, got {m3_pins:?}");
    };
    assert_eq!(top_pin.reach(Side::Top), box_.reach(Side::Top));
}

type NetEdge = (&'static str, &'static str, Side);

const EDGES: &[(&str, &[NetEdge])] = &[
    (
        "edges_both",
        &[("outn", "top", Side::Top), ("outp", "bottom", Side::Bottom)],
    ),
    (
        "edges_both_mirror_x",
        &[
            ("outn", "bottom", Side::Bottom),
            ("outp", "bottom", Side::Bottom),
        ],
    ),
    (
        "edges_sides",
        &[("inp", "left", Side::Left), ("inn", "right", Side::Right)],
    ),
    (
        "edges_sides_mirror_x",
        &[("inp", "left", Side::Left), ("inn", "right", Side::Right)],
    ),
];

pub fn run_pins_reach_their_edges_with_and_without_a_mirror(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for &(fixture, edges) in EDGES {
        let edge_pairs: Vec<(&str, &str)> = edges.iter().map(|&(n, e, _)| (n, e)).collect();
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, true, recorded);
            let box_ = f.bbox();
            let pins = f.pin_rects();
            assert_eq!(
                pinning::unreached(&pins, &box_, &edge_pairs),
                Vec::<String>::new(),
                "{fixture} ({pdk})"
            );
            for &(net, edge, side) in edges {
                let matching: Vec<Rect> = pins
                    .iter()
                    .filter(|(n, _)| *n == net)
                    .map(|(_, r)| *r)
                    .collect();
                assert_eq!(matching.len(), 1, "{fixture} ({pdk}) net {net}");
                assert_eq!(
                    matching[0].reach(side),
                    box_.reach(side),
                    "{fixture} ({pdk}) net {net} edge {edge}"
                );
            }
        }
    }
}

pub fn run_only_a_pins_own_metal_reaches_past_the_rest(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for &(fixture, _) in EDGES {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, true, recorded);
            let pins = &f.drawing.cell.pins;
            let pin_metal = |s: &cell_rust_proto::ledare::Shape| {
                let sr = cell_tree::rect(s.rect.as_option());
                pins.iter().any(|p| {
                    p.net == s.net
                        && p.layer == s.layer
                        && cell_tree::rect(p.rect.as_option()).contains(&sr)
                })
            };
            // Reference region independent of arbitrary routed shapes: the
            // placed rows' own bounding box (`rows_box`), plus — in
            // `edges_sides*`, where `t_in` sits above `pair` — each routed
            // `t_in.*.via` pad's own rectangle, on its own net and layer (with
            // `via1` cuts allowed inside their own net's `m1` pad), anchored
            // into `rows_box`. No other non-pin shape may extend past
            // `rows_box`.
            let rows_box = f.rows_bbox();
            let allowed_pads: Vec<(&str, &str, Rect)> = if fixture.starts_with("edges_sides") {
                let at = f.points();
                let pads: Vec<(&str, &str, Rect)> = f
                    .drawn
                    .shapes
                    .iter()
                    .filter_map(|owned| {
                        let s = owned.shape.as_option()?;
                        if !(owned.owner.starts_with("t_in.")
                            && owned.owner.ends_with(".via")
                            && matches!(s.layer.as_str(), "m1" | "m2"))
                        {
                            return None;
                        }
                        let r = cell_tree::rect(s.rect.as_option());
                        let (x, y) = at[owned.owner.as_str()];
                        assert!(
                            r.x0 >= rows_box.x0 && r.x1 <= rows_box.x1,
                            "{fixture} ({pdk}): t_in via pad {r} past rows horizontally {rows_box}"
                        );
                        assert!(
                            r.y0 < rows_box.y1,
                            "{fixture} ({pdk}): t_in via pad {r} detached above rows {rows_box}"
                        );
                        assert_eq!(
                            r.x1 - x,
                            x - r.x0,
                            "{fixture} ({pdk}): t_in via pad {r} not centred on x={x}"
                        );
                        assert_eq!(
                            r.y1 - y,
                            y - r.y0,
                            "{fixture} ({pdk}): t_in via pad {r} not centred on y={y}"
                        );
                        Some((s.layer.as_str(), s.net.as_str(), r))
                    })
                    .collect();
                assert!(
                    !pads.is_empty(),
                    "{fixture} ({pdk}): expected t_in via pads"
                );
                pads
            } else {
                Vec::new()
            };
            let covered_by_rows_and_pads = |s: &cell_rust_proto::ledare::Shape| {
                let sr = cell_tree::rect(s.rect.as_option());
                if rows_box.contains(&sr) {
                    return true;
                }
                let matching_layer = |pad_layer: &str| {
                    pad_layer == s.layer || (s.layer == "via1" && pad_layer == "m1")
                };
                let covers = std::iter::once(rows_box).chain(
                    allowed_pads
                        .iter()
                        .filter(|&&(layer, net, _)| net == s.net && matching_layer(layer))
                        .map(|&(_, _, r)| r),
                );
                let Ok(covered) =
                    geometry::covered(&sr, covers.map(Ok::<Rect, std::convert::Infallible>));
                covered
            };
            let beyond: Vec<_> = f
                .drawing
                .cell
                .shapes
                .iter()
                .filter(|s| !covered_by_rows_and_pads(s))
                .collect();
            assert!(
                beyond.iter().all(|s| pin_metal(s)),
                "{fixture} ({pdk}): non-pin metal beyond rows {rows_box} and pads {allowed_pads:?}: {beyond:?}"
            );
        }
    }
}

pub fn run_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    struct ImagedCase {
        fixture: &'static str,
        plain: &'static str,
        mirrored: bool,
        edges: &'static [(&'static str, &'static [(&'static str, Side)])],
    }
    let cases: &[ImagedCase] = &[
        ImagedCase {
            fixture: "edges_mirror_y",
            plain: "edges_mirror_y_plain",
            mirrored: false,
            edges: &[("vss", &[("top", Side::Top), ("bottom", Side::Bottom)])],
        },
        ImagedCase {
            fixture: "edges_half_turn",
            plain: "half_turn",
            mirrored: true,
            edges: &[
                ("outn", &[("top", Side::Top), ("bottom", Side::Bottom)]),
                ("outp", &[("top", Side::Top), ("bottom", Side::Bottom)]),
            ],
        },
    ];
    for case in cases {
        for pdk in PDKS {
            let f = ok_lower(case.fixture, pdk, case.mirrored, recorded);
            let box_ = f.bbox();
            let pins = f.pin_rects();
            for &(net, sides) in case.edges {
                let net_pins: Vec<Rect> = pins
                    .iter()
                    .filter(|(n, _)| *n == net)
                    .map(|(_, r)| *r)
                    .collect();
                assert!(
                    !net_pins.is_empty(),
                    "{} ({pdk}) {net}: expected at least one pin",
                    case.fixture,
                );
                for &(edge, side) in sides {
                    assert_eq!(
                        pinning::unreached(&pins, &box_, &[(net, edge)]),
                        Vec::<String>::new(),
                        "{} ({pdk}) {net} {edge}",
                        case.fixture,
                    );
                    assert!(
                        net_pins.iter().any(|r| r.reach(side) == box_.reach(side)),
                        "{} ({pdk}) {net} {edge}: no pin reaches {} in {net_pins:?}",
                        case.fixture,
                        box_.reach(side),
                    );
                }
            }
            let twin = ok_lower(case.plain, pdk, case.mirrored, recorded);
            assert_eq!(
                box_,
                twin.bbox(),
                "{} vs {} ({pdk})",
                case.fixture,
                case.plain
            );
        }
    }
}

pub fn run_a_column_lowers_landed_between_two_contacts(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("landings", pdk, false, recorded);
        let landing = f
            .graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == "tail_col@t_tail" => Some(v),
                _ => None,
            })
            .expect("tail_col@t_tail via");
        let on = landing.on.as_option().expect("landing.on set");
        assert_ne!(on.first, on.second);
    }
}

pub fn run_a_column_over_contacts_lowers_on_the_middle_or_between_two(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("over", "gf180mcuD", false, recorded);
    let via_named = |name: &str| {
        f.graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == name => Some(v),
                _ => None,
            })
            .unwrap_or_else(|| panic!("via {name} not found"))
    };
    assert_eq!(via_named("odd@t_tail").bottom, "m1");
    assert!(via_named("even@t_outn").on.as_option().is_some());
}

pub fn run_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("part_over_outer", pdk, true, recorded);
        let vias: Vec<_> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => Some(v),
                _ => None,
            })
            .collect();
        let rises: Vec<_> = vias.iter().filter(|v| v.name == "trunk@t_tail").collect();
        assert_eq!(rises.len(), 1);
        assert_eq!(
            (rises[0].bottom.as_str(), rises[0].top.as_str()),
            ("m1", "m3")
        );
        let others: Vec<&str> = vias
            .iter()
            .filter(|v| v.name.starts_with("t_tail.tail/"))
            .map(|v| v.name.as_str())
            .collect();
        assert_eq!(others.len(), 1, "{pdk}: others = {others:?}");
        let at = f.points();
        assert!(at["trunk@t_tail"].0 < at[others[0]].0);
    }
}

pub fn run_a_left_of_against_a_part_lowers_beside_its_contacts_supports(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("part_left_of_supports", pdk, true, recorded);
        let objects = f.objects();
        let stated: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| {
                o.items.len() >= 2
                    && objects
                        .get(o.items[1].as_str())
                        .is_some_and(|obj| obj.role.as_known() == Some(object::Role::SUPPORT))
            })
            .collect();
        let mut got: Vec<(&str, Vec<&str>)> = stated
            .iter()
            .map(|o| {
                (
                    o.items[0].as_str(),
                    o.layers.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![
                ("outn_col/t_out-top", Vec::<&str>::new()),
                ("outp_col/t_out-top", Vec::<&str>::new()),
            ]
        );
        for order in stated {
            let [piece, support] = order.items.as_slice() else {
                panic!(
                    "{pdk} {}: expected exactly 2 items, got {:?}",
                    order.name, order.items
                );
            };
            let right = f
                .drawn
                .shapes
                .iter()
                .filter(|owned| owned.owner == piece.as_str())
                .map(|owned| {
                    cell_tree::rect(owned.shape.as_option().expect("shape").rect.as_option()).x1
                })
                .max()
                .expect("piece shapes");
            let support_x0 = cell_tree::rect(objects[support.as_str()].rect.as_option()).x0;
            assert!(
                right <= support_x0,
                "{pdk} {}: right {right} > support.x0 {support_x0}",
                order.name
            );
        }
    }
}

pub fn run_a_rails_contacts_landings_and_metal_beyond_its_ends_lower(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("rails", pdk, false, recorded);
        assert!(f.graph.segments.iter().any(|s| s.continues));
    }
}

pub fn run_a_rails_gate_straps_lower_strapped_to_it(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("rail_gates", pdk, false, recorded);
        let at = f.points();
        let straps: Vec<_> = f
            .graph
            .segments
            .iter()
            .filter(|s| s.name.ends_with(".strap"))
            .collect();
        assert_eq!(straps.len(), 2);
        for strap in straps {
            assert_eq!(strap.layer, "m1");
            assert_eq!(at[strap.start.as_str()].0, at[strap.end.as_str()].0);
            assert!(at[strap.start.as_str()].1 < at[strap.end.as_str()].1);
        }
    }
}

pub fn run_straps_between_rows_a_diode_and_beside_a_rail_lower(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let _ = ok_lower("straps", pdk, false, recorded);
    }
}

fn assert_flush(
    fixture: &str,
    landings: &[(&str, &str, &str)],
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let expected: BTreeSet<(&str, &str, &str)> = landings.iter().copied().collect();
    for pdk in PDKS {
        let f = ok_lower(fixture, pdk, false, recorded);
        let got: BTreeSet<(&str, &str, &str)> = f
            .graph
            .withins
            .iter()
            .map(|w| {
                (
                    w.item.as_str(),
                    w.object.as_str(),
                    end_name(w.end.as_known()),
                )
            })
            .collect();
        assert_eq!(got, expected, "{fixture} ({pdk})");
        let grid = f.inputs.tech.grid();
        let objects = f.objects();
        for &(via, rail, end) in landings {
            let pads: Vec<Rect> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|owned| {
                    let s = owned.shape.as_option()?;
                    (owned.owner == via && s.layer == "m1")
                        .then(|| cell_tree::rect(s.rect.as_option()))
                })
                .collect();
            assert_eq!(pads.len(), 1, "{fixture} ({pdk}) {via}: {pads:?}");
            let pad = pads[0];
            let edge = cell_tree::rect(objects[rail].rect.as_option());
            let inside = if end == "left" {
                pad.x0 - edge.x0
            } else {
                edge.x1 - pad.x1
            };
            assert!(
                0 <= inside && inside < grid,
                "{fixture} ({pdk}) {via}: inside={inside}, grid={grid}, pad={pad}, edge={edge}"
            );
        }
    }
}

pub fn run_straps_land_at_their_rails_ends(recorded: &mut Vec<lowering::LoweringRequest>) {
    assert_flush(
        "rail_landings",
        &[
            (
                "strap.vss.vss_left-ground/ground",
                "native.ground.rail",
                "left",
            ),
            (
                "strap.vss.ground-vss_right/ground",
                "native.ground.rail",
                "right",
            ),
            ("strap.vdd.top-vdd_right/top", "native.top.rail", "right"),
        ],
        recorded,
    );
}

pub fn run_a_strap_after_empty_brackets_lands_on_its_rails_right_end(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    assert_flush(
        "rail_landing_brackets",
        &[(
            "strap.vss.ground-vss_right/ground",
            "native.ground.rail",
            "right",
        )],
        recorded,
    );
}

pub fn run_passive_terminals_joined_by_straps_lower(recorded: &mut Vec<lowering::LoweringRequest>) {
    let _ = ok_lower("passive_straps", "gf180mcuD", false, recorded);
}

pub fn run_a_column_over_a_contact_that_shares_a_via_rises_from_it(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("over_shared", pdk, false, recorded);
        let rises = f
            .graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == "c@t_tail" => Some(v),
                _ => None,
            })
            .expect("c@t_tail via");
        assert_eq!((rises.bottom.as_str(), rises.top.as_str()), ("m1", "m3"));
    }
}

pub fn run_a_pin_between_two_landings_and_a_rails_own_pin_lower(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("pin_landings", pdk, false, recorded);
        let mut exports: Vec<(&str, Vec<&str>)> = f
            .graph
            .exports
            .iter()
            .map(|e| {
                (
                    e.segment.as_str(),
                    e.parts.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        exports.sort();
        assert_eq!(
            exports,
            vec![
                (
                    "t_vdd.vdd/load.vdd.sd.3-load.vdd.sd.4",
                    vec!["t_vdd.vdd/load.vdd.sd.4-load.vdd.sd.5"],
                ),
                ("top.pin", vec![]),
            ]
        );
        let pins: Vec<_> = f
            .drawn
            .pins
            .iter()
            .filter(|p| p.net == "vdd")
            .map(|p| p.shape.as_option().expect("pin shape"))
            .collect();
        assert_eq!(pins.len(), 2, "{pdk}: pins = {pins:?}");
        let points = f.points();
        let vias = [
            points["t_vdd.vdd/load.vdd.sd.3.via"].0,
            points["t_vdd.vdd/load.vdd.sd.4.via"].0,
            points["t_vdd.vdd/load.vdd.sd.5.via"].0,
        ];
        let wire: Vec<_> = pins.iter().filter(|p| p.layer == "m2").collect();
        assert_eq!(wire.len(), 1, "{pdk}: m2 pins = {wire:?}");
        let wire_rect = cell_tree::rect(wire[0].rect.as_option());
        assert!(wire_rect.x0 <= *vias.iter().min().expect("min"));
        assert!(wire_rect.x1 >= *vias.iter().max().expect("max"));
    }
}

pub fn run_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("substrate_tie", pdk, false, recorded);
        let exports: Vec<&str> = f.graph.exports.iter().map(|e| e.segment.as_str()).collect();
        assert_eq!(exports, vec!["tie.pin"]);
        let shapes = &f.drawing.cell.shapes;
        let taps: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "tap" && s.net == "vss")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        assert!(!taps.is_empty(), "{pdk}: no vss taps");
        let wells: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "nwell")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        let implants: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "pplus")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        for tap in taps {
            assert!(!wells.iter().any(|w| tap.overlaps(w)), "{pdk}: {tap}");
            assert!(implants.iter().any(|i| i.contains(&tap)), "{pdk}: {tap}");
        }
    }
}

pub fn run_a_column_across_frames_lowers_in_the_order_stated(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("frames_ordered", pdk, false, recorded);
        let link = f
            .graph
            .segments
            .iter()
            .find(|s| s.name == "link/ground-roof")
            .expect("link/ground-roof");
        assert_eq!(
            (link.start.as_str(), link.end.as_str()),
            ("link_ground", "link_roof")
        );
    }
}

pub fn run_a_frame_that_doesnt_exist_stands_nowhere(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("frames_per_variant", pdk, false, recorded);
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail_key = if pdk == "gf180mcuD" {
            "row.low"
        } else {
            "row.tail"
        };
        let tail = cell_tree::rect(objects[tail_key].rect.as_option());
        let load = cell_tree::rect(objects["row.load"].rect.as_option());
        if pdk == "gf180mcuD" {
            assert!(tail.y1 <= pair.y0);
            assert!(tail.x0 < pair.x1);
            assert!(pair.x0 < tail.x1);
            assert!(load.x0 - pair.x1.max(tail.x1) >= 1000);
        } else {
            assert!(pair.x1 <= tail.x0);
            assert!(load.x0 - tail.x1 >= 1000);
        }
    }
}

pub fn run_two_columns_that_overlap_in_height_lower_in_their_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_columns", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("left_of(outn_col, outp_col)"));
        let at = f.points();
        assert!(at["outn_col@t_out"].0 < at["outp_col@t_out"].0);
    }
}

pub fn run_columns_beside_the_bands_lower_beyond_their_ends(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_ends", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("left_of(vss_left, pair)"));
        assert!(labels.contains("left_of(pair, vss_right)"));
        assert!(!labels.iter().any(|l| l.contains("ground")));
        let at = f.points();
        assert!(at["vss_left.top"].0 < at["vss_col@t_vss"].0);
        assert!(at["vss_col@t_vss"].0 < at["vss_right.top"].0);
    }
}

pub fn run_a_column_lowers_within_its_bands_ends_by_its_centre_line(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("column_within", pdk, false, recorded);
        let held: BTreeSet<(&str, &str)> = f
            .graph
            .withins
            .iter()
            .map(|w| (w.item.split('/').next().unwrap_or(""), w.object.as_str()))
            .collect();
        let expected: BTreeSet<(&str, &str)> = [
            ("outn_col", "row.pair"),
            ("outn_col", "row.ground"),
            ("bias_col", "row.pair"),
            ("bias_col", "row.tail"),
        ]
        .into_iter()
        .collect();
        assert_eq!(held, expected);
        assert!(f.graph.withins.iter().all(|w| w.points));
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail = cell_tree::rect(objects["row.tail"].rect.as_option());
        let at = f.points();
        let outn = at["outn_col.bottom"].0;
        assert!(pair.x0 <= outn && outn < tail.x0);
        let bias = at["bias_col.top"].0;
        assert!(tail.x0 <= bias && bias <= tail.x1);
        let half = 2500;
        assert!(bias - half < tail.x0 || tail.x1 < bias + half);
    }
}

pub fn run_a_column_of_no_run_lowers_held_by_its_junctions_point(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("junction_within", pdk, false, recorded);
        let junction = "bias_col@strap.bias.tail.gate-bias_col";
        let got: BTreeSet<(&str, &str, bool)> = f
            .graph
            .withins
            .iter()
            .map(|w| (w.item.as_str(), w.object.as_str(), w.points))
            .collect();
        assert_eq!(got, [(junction, "row.tail", true)].into_iter().collect());
        let tail = cell_tree::rect(f.objects()["row.tail"].rect.as_option());
        let x = f.points()[junction].0;
        assert!(tail.x0 <= x && x <= tail.x1);
    }
}

pub fn run_two_tracks_whose_wires_pass_lower_in_their_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_tracks", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in ["above(t_n, t_x)", "above(t_n, t_p)", "above(t_x, t_p)"] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        let at = f.points();
        assert!(at["n1@t_n"].1 > at["p2@t_x"].1);
        assert!(at["p2@t_x"].1 > at["p1@t_p"].1);
    }
}

pub fn run_tracks_whose_wires_dont_pass_lower_in_their_written_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_unpassing", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("above(t_p, t_n)"));
        let at = f.points();
        assert!(at["p1@t_p"].1 > at["n1@t_n"].1);
    }
}

pub fn run_a_rows_own_tracks_lower_within_the_bands_beyond_their_row(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_row_track", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in [
            "above(top, t_load)",
            "above(t_pair, ground)",
            "above(t_load, t_pair)",
        ] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        assert!(!labels.contains("above(t_load, load)"));
        assert!(!labels.contains("above(pair, t_pair)"));
        let at = f.points();
        assert!(at["vdd_col@strap.vdd.top-vdd_col"].1 > at["out_col@t_load"].1);
        assert!(at["out_col@t_load"].1 > at["tail_col@t_pair"].1);
    }
}

pub fn run_a_rows_own_track_lowers_above_the_band_beyond_its_row(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_row_track_far", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in ["above(top, t)", "above(t, lower)"] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        let lower_y1 = cell_tree::rect(f.objects()["row.lower"].rect.as_option()).y1;
        assert!(f.points()["c1@t"].1 > lower_y1);
    }
}
