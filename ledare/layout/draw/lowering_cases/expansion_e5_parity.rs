//! The parity gate of E5's 12 lowering cases from `lowered_test.py` (9
//! remaining `LoweredTest` + 3 `SubcellReservedTest`) built in Rust
//! (`expansion_cases::e5_cases`), held byte for byte to the base Python
//! recording (`//framework_tests:lowering_requests_record`).

use std::process::ExitCode;

/// The 12 tests that E5 ports from `lowered_test.py`: the remaining nine of
/// `LoweredTest` and all three of `SubcellReservedTest`.
const PORTED: &[&str] = &[
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_pin_on_pieces_that_continue_a_rail_is_each_piece",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_rows_end_under_when_places_a_column_by_the_variant",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_pin_between_landings_is_its_runs_own_piece",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_straps_width_sizes_its_pieces_one_above_the_other",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_a_wires_pin_between_landings_is_its_runs_own_piece",
    "ledare.layout.stick.expansion.lowered_test.LoweredTest.test_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal",
    "ledare.layout.stick.expansion.lowered_test.SubcellReservedTest.test_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block",
    "ledare.layout.stick.expansion.lowered_test.SubcellReservedTest.test_a_column_across_a_subcells_empty_interior_lowers",
    "ledare.layout.stick.expansion.lowered_test.SubcellReservedTest.test_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers",
];

fn main() -> ExitCode {
    let cases = expansion_cases::e5_cases();
    let reqs: usize = cases.iter().map(|(_, r)| r.len()).sum();
    println!(
        "=== drawer-captured cases: {} cases, {reqs} requests ===",
        cases.len()
    );
    lowering_cases::gate::run("expansion_e5_parity", PORTED, &cases)
}
