//! Final 12 tests ported from `ledare/layout/stick/expansion/lowered_test.py`
//! (9 remaining `LoweredTest` tests + 3 `SubcellReservedTest` tests; MR E5,
//! `proposals/layout_in_rust.md`, step 17).

use expansion_cases::expansion_e5;

#[test]
fn straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal() {
    expansion_e5::run_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal(
        &mut Vec::new(),
    );
}

#[test]
fn a_straps_pin_between_landings_is_its_runs_own_piece() {
    expansion_e5::run_a_straps_pin_between_landings_is_its_runs_own_piece(&mut Vec::new());
}

#[test]
fn a_pin_on_pieces_that_continue_a_rail_is_each_piece() {
    expansion_e5::run_a_pin_on_pieces_that_continue_a_rail_is_each_piece(&mut Vec::new());
}

#[test]
fn a_wires_pin_between_landings_is_its_runs_own_piece() {
    expansion_e5::run_a_wires_pin_between_landings_is_its_runs_own_piece(&mut Vec::new());
}

#[test]
fn a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad() {
    expansion_e5::run_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad(
        &mut Vec::new(),
    );
}

#[test]
fn a_rows_end_under_when_places_a_column_by_the_variant() {
    expansion_e5::run_a_rows_end_under_when_places_a_column_by_the_variant(&mut Vec::new());
}

#[test]
fn a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires() {
    expansion_e5::run_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires(
        &mut Vec::new(),
    );
}

#[test]
fn a_straps_width_sizes_its_pieces_one_above_the_other() {
    expansion_e5::run_a_straps_width_sizes_its_pieces_one_above_the_other(&mut Vec::new());
}

#[test]
fn a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused() {
    expansion_e5::run_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused(&mut Vec::new());
}

#[test]
fn a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block() {
    expansion_e5::run_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block(
        &mut Vec::new(),
    );
}

#[test]
fn a_column_across_a_subcells_empty_interior_lowers() {
    expansion_e5::run_a_column_across_a_subcells_empty_interior_lowers(&mut Vec::new());
}

#[test]
fn a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers() {
    expansion_e5::run_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers(
        &mut Vec::new(),
    );
}
