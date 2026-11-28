//! The parity gate of E3's lowering cases from `lowered_test.py` built in Rust
//! (`expansion_cases::e3_cases` for the 36 drawer-captured cases and
//! `expansion_cases::e3_direct_room_cases` for the 1 direct `NeededRoom` case),
//! held byte for byte to the base Python recording
//! (`//framework_tests:lowering_requests_record`) with drawer-captured requests
//! and direct room queries counted and reported separately.

use std::process::ExitCode;

/// The tests that its drawer-captured cases port: of `LoweredTest`, whose
/// other tests the Python and the other expansion gates hold, each test
/// that is a case.
const PORTED: &[&str] = &[
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_that_is_its_own_image_lowers_on_the_axis",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_columns_cuts_on_a_rail_lower_with_a_width",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_contacts_cuts_name_the_via_that_a_column_rises_from",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_frames_mirror_y_holds_its_own_rows_gaps_alone",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_free_image_gap_stands_as_wide_as_its_pinned_one",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_half_turn_lowers_about_the_rows_middle",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_left_of_lowers_against_the_order_of_columns",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_left_of_on_a_layer_of_a_wires_interior_join_lowers",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_left_of_that_the_text_binds_too_keeps_its_pads",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_mirror_x_lowers_its_pairs_about_the_rows_axis",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_mirror_y_lowers_with_its_gaps_held_equal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_parts_cuts_lower_at_its_contacts_alone",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_spacing_and_a_width_lower_as_the_graph_holds_them",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_cuts_at_its_landing_on_a_rail_lower_there",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_vias_on_terminals_lower_paired",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_track_lowers_below_a_strap_on_a_row_of_resistors_body",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_trunk_and_its_landing_lower_in_the_order_of_their_run",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_trunk_and_its_landing_lower_through_a_stop_between",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_written_about_binds_and_lowers",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_an_above_lowers_against_the_order_of_rows",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_whose_heights_another_frame_splits_lower_in_their_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_derived_image_gaps_lower_held_equal_and_are_recorded",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_each_frames_statement_lowers_about_its_own_frames_axis",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_free_ends_lower_held_by_their_correspondence",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_free_ends_reach_towards_their_images",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_free_image_gaps_placed_apart_stand_as_wide_as_the_widest",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_pinned_images_that_place_alike_lower_held_equal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_rows_kept_clear_and_a_shielded_column_are_stated",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_the_abutting_edges_are_stated",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_the_joins_cuts_lower_at_their_vias",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_tracks_lower_in_their_order_against_the_straps_on_the_rails",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_landings_in_one_wires_brackets_lower_in_their_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_what_the_rows_draw_by_is_stated_before_they_are_placed",
];

/// The test that its direct room query ports.
const PORTED_DIRECT: &[&str] = &[
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides",
];

fn main() -> ExitCode {
    let drawer = expansion_cases::e3_cases();
    let drawer_reqs: usize = drawer.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== drawer-captured cases: {} cases, {drawer_reqs} requests ===",
        drawer.len()
    );
    let drawer_rc = lowering_cases::gate::run("expansion_e3_parity", PORTED, &drawer);

    let direct = expansion_cases::e3_direct_room_cases();
    let direct_reqs: usize = direct.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== direct NeededRoom queries (test-built, not drawer-captured): {} cases, \
         {direct_reqs} requests ===",
        direct.len()
    );
    let direct_rc =
        lowering_cases::gate::run("expansion_e3_parity (direct)", PORTED_DIRECT, &direct);

    if drawer_rc == ExitCode::SUCCESS && direct_rc == ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
