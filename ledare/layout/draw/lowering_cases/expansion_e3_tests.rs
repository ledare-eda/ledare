// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for the next 39 order, symmetry, image-gap and statement cases ported
//! from `ledare/layout/stick/expansion/lowered_test.py` (MR E3;
//! `proposals/done/layout_in_rust.md`, step 17).

use expansion_cases::expansion_e3;

macro_rules! e3_test {
    ($name:ident, $runner:ident) => {
        #[test]
        fn $name() {
            expansion_e3::$runner();
        }
    };
}

e3_test!(
    tracks_lower_in_their_order_against_the_straps_on_the_rails,
    run_tracks_lower_in_their_order_against_the_straps_on_the_rails
);
e3_test!(
    a_track_lowers_below_a_strap_on_a_row_of_resistors_body,
    run_a_track_lowers_below_a_strap_on_a_row_of_resistors_body
);
e3_test!(
    a_left_to_right_lowers_against_the_order_of_columns,
    run_a_left_to_right_lowers_against_the_order_of_columns
);
e3_test!(
    an_above_lowers_against_the_order_of_rows,
    run_an_above_lowers_against_the_order_of_rows
);
e3_test!(
    columns_whose_heights_another_frame_splits_lower_in_their_order,
    run_columns_whose_heights_another_frame_splits_lower_in_their_order
);
e3_test!(
    a_left_to_right_on_a_layer_of_a_wires_interior_join_lowers,
    run_a_left_to_right_on_a_layer_of_a_wires_interior_join_lowers
);
e3_test!(
    a_left_to_right_that_the_text_binds_too_keeps_its_pads,
    run_a_left_to_right_that_the_text_binds_too_keeps_its_pads
);
e3_test!(
    a_trunk_and_its_landing_lower_in_the_order_of_their_run,
    run_a_trunk_and_its_landing_lower_in_the_order_of_their_run
);
e3_test!(
    a_trunk_and_its_landing_lower_through_a_stop_between,
    run_a_trunk_and_its_landing_lower_through_a_stop_between
);
e3_test!(
    two_landings_in_one_wires_brackets_lower_in_their_order,
    run_two_landings_in_one_wires_brackets_lower_in_their_order
);
e3_test!(
    a_mirror_x_lowers_its_pairs_about_the_rows_axis,
    run_a_mirror_x_lowers_its_pairs_about_the_rows_axis
);
e3_test!(
    a_mirror_y_lowers_with_its_gaps_held_equal,
    run_a_mirror_y_lowers_with_its_gaps_held_equal
);
e3_test!(
    a_half_turn_lowers_about_the_rows_middle,
    run_a_half_turn_lowers_about_the_rows_middle
);
e3_test!(
    a_written_about_binds_and_lowers,
    run_a_written_about_binds_and_lowers
);
e3_test!(
    a_straps_vias_on_terminals_lower_paired,
    run_a_straps_vias_on_terminals_lower_paired
);
e3_test!(
    pinned_images_that_place_alike_lower_held_equal,
    run_pinned_images_that_place_alike_lower_held_equal
);
e3_test!(
    free_ends_lower_held_by_their_correspondence,
    run_free_ends_lower_held_by_their_correspondence
);
e3_test!(
    a_column_that_is_its_own_image_lowers_on_the_axis,
    run_a_column_that_is_its_own_image_lowers_on_the_axis
);

#[test]
fn a_statement_that_placement_pairs_nothing_is_refused() {
    expansion_e3::run_a_statement_that_placement_pairs_nothing_is_refused();
}

e3_test!(
    free_ends_reach_towards_their_images,
    run_free_ends_reach_towards_their_images
);
e3_test!(
    each_frames_statement_lowers_about_its_own_frames_axis,
    run_each_frames_statement_lowers_about_its_own_frames_axis
);
e3_test!(
    a_frames_and_a_free_centres_variables_are_placed_as_the_index_says,
    run_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says
);
e3_test!(
    a_frames_mirror_y_holds_its_own_rows_gaps_alone,
    run_a_frames_mirror_y_holds_its_own_rows_gaps_alone
);
e3_test!(
    the_room_holds_image_gaps_equal_where_alone_it_is_one_sides,
    run_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides
);
e3_test!(
    derived_image_gaps_lower_held_equal_and_are_recorded,
    run_derived_image_gaps_lower_held_equal_and_are_recorded
);
e3_test!(
    a_free_image_gap_stands_as_wide_as_its_pinned_one,
    run_a_free_image_gap_stands_as_wide_as_its_pinned_one
);
e3_test!(
    a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused,
    run_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused
);
e3_test!(
    free_image_gaps_placed_apart_stand_as_wide_as_the_widest,
    run_free_image_gaps_placed_apart_stand_as_wide_as_the_widest
);

#[test]
fn the_centroids_refusals_pair_points_of_their_rows() {
    expansion_e3::run_the_centroids_refusals_pair_points_of_their_rows();
}

e3_test!(
    the_joins_cuts_lower_at_their_vias,
    run_the_joins_cuts_lower_at_their_vias
);
e3_test!(
    a_columns_cuts_on_a_rail_lower_with_a_width,
    run_a_columns_cuts_on_a_rail_lower_with_a_width
);
e3_test!(
    a_straps_cuts_at_its_landing_on_a_rail_lower_there,
    run_a_straps_cuts_at_its_landing_on_a_rail_lower_there
);
e3_test!(
    a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names,
    run_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names
);
e3_test!(
    a_spacing_and_a_width_lower_as_the_graph_holds_them,
    run_a_spacing_and_a_width_lower_as_the_graph_holds_them
);
e3_test!(
    rows_kept_clear_and_a_shielded_column_are_stated,
    run_rows_kept_clear_and_a_shielded_column_are_stated
);
e3_test!(
    what_the_rows_draw_by_is_stated_before_they_are_placed,
    run_what_the_rows_draw_by_is_stated_before_they_are_placed
);
e3_test!(
    the_abutting_edges_are_stated,
    run_the_abutting_edges_are_stated
);
e3_test!(
    a_contacts_cuts_name_the_via_that_a_column_rises_from,
    run_a_contacts_cuts_name_the_via_that_a_column_rises_from
);
e3_test!(
    a_parts_cuts_lower_at_its_contacts_alone,
    run_a_parts_cuts_lower_at_its_contacts_alone
);
