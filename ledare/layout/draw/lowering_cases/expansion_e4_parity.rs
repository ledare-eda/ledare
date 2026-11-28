//! The parity gate of E4's 34 lowering cases from `lowered_test.py` built in
//! Rust (`expansion_cases::e4_cases`), held byte for byte to the base Python
//! recording (`//framework_tests:lowering_requests_record`).
//!
//! For `test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point`,
//! Python's `assertRaises(ConstraintError)` inspected `.conflict` without
//! formatting `str(err)`, leaving `ConstraintError`'s lazy room thunk
//! unevaluated unless `str(err)` is forced at base when recording the baseline;
//! with `str(raised.exception)` forced at base, all 8 requests (6 `First` + 2
//! `Room`) are captured and compared byte-for-byte here alongside the other 33
//! cases (84 requests total).

use std::process::ExitCode;

/// The tests that it ports: of `LoweredTest`, whose other tests the Python
/// and the other expansion gates hold, each test that is a case.
const PORTED: &[&str] = &[
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_continues_a_cells_upright_rail_at_its_width",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_that_over_fixes_across_a_cells_reserved_metal_is_refused",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_stands_beside",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_unordered_against_its_pins_row_lowers_on_the_pin",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_unordered_against_rows_of_cells_lowers_over_them",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_column_wider_than_the_pin_that_it_stands_on_is_refused",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_most_gap_draws_two_columns_nearer",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_most_gap_moves_a_pins_point_along_its_terminal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_most_gap_that_cant_hold_is_the_solves_conflict_naming_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_most_gap_that_the_layout_meets_draws_the_same_cell",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_piece_between_two_upright_rails_continues_the_lower_one",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rails_continuation_stops_at_a_terminal_on_its_metal",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_stops_take_no_order_of_their_own",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_track_over_metal_that_a_child_fills_is_kept_off_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_via_on_one_pin_and_a_pin_alone_take_an_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_on_mirrored_cells_pins_lower_at_mirror_places",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_one_most_gap_holds_its_columns_images_too",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_rails_continued_across_the_seam_between_two_cells_lower_on_sky130A",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_columns_on_a_short_cells_pin_lower_as_one_conductor",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_columns_on_one_cells_pin_lower_within_it",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_columns_on_one_pin_take_no_order",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_two_columns_on_two_pins_alone_take_the_cells_order",
];

fn main() -> ExitCode {
    let cases = expansion_cases::e4_cases();
    let reqs: usize = cases.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== drawer-captured cases: {} cases, {reqs} requests ===",
        cases.len()
    );
    lowering_cases::gate::run("expansion_e4_parity", PORTED, &cases)
}
