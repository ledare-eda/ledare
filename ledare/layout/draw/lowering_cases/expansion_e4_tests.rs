// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for the 35 cells, `max_centre_distance` and `unordered` cases ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (MR E4;
//! `proposals/done/layout_in_rust.md`, step 17).

use expansion_cases::expansion_e4;

macro_rules! e4_test {
    ($name:ident, $runner:ident) => {
        #[test]
        fn $name() {
            expansion_e4::$runner();
        }
    };
}

e4_test!(
    a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued,
    run_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued
);
e4_test!(
    a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone,
    run_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone
);

#[test]
fn the_expand_step_prints_the_cells_pins_that_have_no_image() {
    expansion_e4::run_the_expand_step_prints_the_cells_pins_that_have_no_image();
}

e4_test!(
    a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin,
    run_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin
);
e4_test!(
    a_column_unordered_against_its_pins_row_lowers_on_the_pin,
    run_a_column_unordered_against_its_pins_row_lowers_on_the_pin
);
e4_test!(
    columns_unordered_against_image_rows_of_cells_lower_at_mirror_places,
    run_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places
);
e4_test!(
    a_max_centre_distance_draws_two_columns_nearer,
    run_a_max_centre_distance_draws_two_columns_nearer
);
e4_test!(
    a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal,
    run_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal
);
e4_test!(
    a_max_centre_distance_holds_a_column_on_a_pin_alone_by_the_pins_point,
    run_a_max_centre_distance_holds_a_column_on_a_pin_alone_by_the_pins_point
);
e4_test!(
    two_columns_on_one_pin_take_no_order,
    run_two_columns_on_one_pin_take_no_order
);
e4_test!(
    a_via_on_one_pin_and_a_pin_alone_take_an_order,
    run_a_via_on_one_pin_and_a_pin_alone_take_an_order
);
e4_test!(
    a_straps_stops_take_no_order_of_their_own,
    run_a_straps_stops_take_no_order_of_their_own
);
e4_test!(
    two_columns_on_two_pins_alone_take_the_cells_order,
    run_two_columns_on_two_pins_alone_take_the_cells_order
);
e4_test!(
    a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal,
    run_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal
);
e4_test!(
    a_max_centre_distance_moves_a_pins_point_along_its_terminal,
    run_a_max_centre_distance_moves_a_pins_point_along_its_terminal
);
e4_test!(
    a_max_centre_distance_that_cant_hold_is_the_solves_conflict_naming_it,
    run_a_max_centre_distance_that_cant_hold_is_the_solves_conflict_naming_it
);
e4_test!(
    one_max_centre_distance_holds_its_columns_images_too,
    run_one_max_centre_distance_holds_its_columns_images_too
);
e4_test!(
    a_max_centre_distance_that_the_layout_meets_draws_the_same_cell,
    run_a_max_centre_distance_that_the_layout_meets_draws_the_same_cell
);
e4_test!(
    two_columns_on_one_cells_pin_lower_within_it,
    run_two_columns_on_one_cells_pin_lower_within_it
);
e4_test!(
    two_columns_on_a_short_cells_pin_lower_as_one_conductor,
    run_two_columns_on_a_short_cells_pin_lower_as_one_conductor
);
e4_test!(
    columns_on_mirrored_cells_pins_lower_at_mirror_places,
    run_columns_on_mirrored_cells_pins_lower_at_mirror_places
);
e4_test!(
    a_column_wider_than_the_pin_that_it_stands_on_is_refused,
    run_a_column_wider_than_the_pin_that_it_stands_on_is_refused
);
e4_test!(
    a_rails_continuation_stops_at_a_terminal_on_its_metal,
    run_a_rails_continuation_stops_at_a_terminal_on_its_metal
);
e4_test!(
    a_column_continues_a_cells_upright_rail_at_its_width,
    run_a_column_continues_a_cells_upright_rail_at_its_width
);
e4_test!(
    a_piece_between_two_upright_rails_continues_the_lower_one,
    run_a_piece_between_two_upright_rails_continues_the_lower_one
);
e4_test!(
    a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses,
    run_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses
);
e4_test!(
    a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it,
    run_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it
);
e4_test!(
    columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them,
    run_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them
);
e4_test!(
    a_column_unordered_against_rows_of_cells_lowers_over_them,
    run_a_column_unordered_against_rows_of_cells_lowers_over_them
);
e4_test!(
    a_column_unordered_against_a_row_of_cells_that_fills_its_layer_lowers,
    run_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_lowers
);
e4_test!(
    a_column_that_over_fixes_across_a_cells_interior_lowers_over_it,
    run_a_column_that_over_fixes_across_a_cells_interior_lowers_over_it
);
e4_test!(
    a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row,
    run_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row
);
e4_test!(
    rails_continued_across_the_seam_between_two_cells_lower_on_sky130a,
    run_rails_continued_across_the_seam_between_two_cells_lower_on_sky130a
);
e4_test!(
    a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end,
    run_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end
);
e4_test!(
    a_track_over_metal_that_a_child_fills_lowers_over_it,
    run_a_track_over_metal_that_a_child_fills_lowers_over_it
);
