//! The parity gate of the first 36 `lowered_test.py` cases built in Rust
//! (`expansion_cases::e2_cases`), as `lowering_cases::gate` runs it: each
//! case's requests held byte for byte to those that its Python test made at
//! the base (`//framework_tests:lowering_requests_record`).

use std::process::ExitCode;

/// The tests that it ports: of `LoweredTest`, whose other tests the Python
/// and the other expansion gates hold, each test that is a case.
const PORTED: &[&str] = &[
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_across_frames_lowers_in_the_order_stated",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_lowers_landed_between_two_contacts",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_lowers_within_its_bands_ends_by_its_centre_line",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_of_no_run_lowers_held_by_its_junctions_point",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_over_a_contact_that_shares_a_via_rises_from_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_over_contacts_lowers_on_the_middle_or_between_two",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_frame_that_doesnt_exist_stands_nowhere",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_left_of_against_a_part_lowers_beside_its_contacts_supports",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_pin_between_two_landings_and_a_rails_own_pin_lower",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rails_contacts_landings_and_metal_beyond_its_ends_lower",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rails_gate_straps_lower_strapped_to_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_resistors_terminal_lowers_landed_on",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rows_own_track_lowers_above_the_band_beyond_its_row",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rows_own_tracks_lower_within_the_bands_beyond_their_row",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_shared_track_lowers_between_its_rows",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_strap_after_empty_brackets_lands_on_its_rails_right_end",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_wire_to_an_edge_lowers_with_its_pin_there",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_beside_the_bands_lower_beyond_their_ends",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_lower_through_their_joins_to_the_edges",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_contacts_too_near_for_a_via_each_on_one_track_are_refused",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_facing_contacts_lower_on_their_shared_vias",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_facing_gate_straps_lower_on_one_via_that_is_its_own_image",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_facing_gate_straps_lower_on_their_shared_via",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_only_a_pins_own_metal_reaches_past_the_rest",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_passive_terminals_joined_by_straps_lower",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_pins_reach_their_edges_with_and_without_a_mirror",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_straps_between_rows_a_diode_and_beside_a_rail_lower",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_straps_land_at_their_rails_ends",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_tracks_whose_wires_dont_pass_lower_in_their_written_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_columns_that_overlap_in_height_lower_in_their_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_tracks_whose_wires_pass_lower_in_their_order",
];

fn main() -> ExitCode {
    lowering_cases::gate::run("expansion_e2_parity", PORTED, &expansion_cases::e2_cases())
}
