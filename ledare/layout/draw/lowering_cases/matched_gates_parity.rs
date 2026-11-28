//! Byte-for-byte parity gate of all 17 recorded cases from
//! `matched_gates_test.py` (`LoweringTest`, `MatchingTest`, `BranchTest`,
//! `EqualTest`, `KeepOffTest`, and `PlacedGatesTest`; the hand-written
//! path-waiver test moved earlier to `routing/lowering:cases_parity`) against
//! `//framework_tests:lowering_requests_record`.

use std::process::ExitCode;

/// All 17 recorded tests ported from `matched_gates_test.py`, by exact
/// unittest id.
const PORTED: &[&str] = &[
    "ledare.layout.routing.lowering.matched_gates_test.BranchTest.test_a_pad_stands_on_a_side_of_each_gate",
    "ledare.layout.routing.lowering.matched_gates_test.BranchTest.test_a_track_along_the_gates_stands_below_or_above_them",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_a_crossing_that_only_pinned_gaps_prove_is_kept_off",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_a_failed_decide_pass_reports_the_room_by_its_crossings",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_a_track_along_every_members_gates_covers_them_alike",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_shares_that_no_place_matches_name_the_conflict",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_the_room_finds_the_crossings_that_the_decide_pass_finds",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_the_room_keeps_off_a_crossing_that_only_pinned_gaps_prove",
    "ledare.layout.routing.lowering.matched_gates_test.EqualTest.test_the_solve_places_a_column_for_the_same_share",
    "ledare.layout.routing.lowering.matched_gates_test.KeepOffTest.test_a_column_that_no_place_keeps_off_names_the_conflict",
    "ledare.layout.routing.lowering.matched_gates_test.KeepOffTest.test_other_nets_routing_stays_off_the_gates_within_the_rule",
    "ledare.layout.routing.lowering.matched_gates_test.KeepOffTest.test_the_waiver_lets_the_routing_cross_and_is_reported",
    "ledare.layout.routing.lowering.matched_gates_test.LoweringTest.test_a_column_that_no_place_keeps_off_names_the_conflict",
    "ledare.layout.routing.lowering.matched_gates_test.LoweringTest.test_the_lowering_keeps_a_column_off_the_gates",
    "ledare.layout.routing.lowering.matched_gates_test.MatchingTest.test_the_drawn_cell_meets_the_matching_tests_same_metal",
    "ledare.layout.routing.lowering.matched_gates_test.PlacedGatesTest.test_the_lowering_and_finish_refuse_one_fixture",
];

fn main() -> ExitCode {
    lowering_cases::gate::run(
        "matched_gates_parity",
        PORTED,
        &matched_gates_cases::cases(),
    )
}
