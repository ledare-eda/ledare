//! The parity gate of the Stick lowering cases (`stick_cases::cases`), as
//! `lowering_cases::gate` runs it: each ported case's requests held byte for
//! byte to those that its Python test made at the base.

use std::process::ExitCode;

/// The tests that it ports: the classes and the module each of whose tests
/// is a case, and of the classes whose other tests the Python keeps, each
/// test that is a case.
const PORTED: &[&str] = &[
    "ledare.layout.stick.cases.frames_test.FreeGapsTest.test_a_frames_room_holds_gaps_of_a_frame_equal",
    "ledare.layout.stick.cases.frames_test.FreeGapsTest.test_frames_are_placed_again_by_the_rules_at_their_new_heights",
    "ledare.layout.stick.cases.passives_test.CapacitorsTest.test_a_via_down_from_terminal_b_is_refused_on_the_plate",
    "ledare.layout.stick.cases.passives_test.CapacitorsTest.test_an_objects_own_space_is_on_a_metal_that_it_stands_for",
    "ledare.layout.stick.cases.passives_test.CapacitorsTest.test_the_plate_s_space_widens_a_gap",
    "ledare.layout.stick.cases.passives_test.CapacitorsTest.test_without_its_space_the_proof_refuses_unrelated_metal",
    "ledare.layout.stick.cases.requests_test.PathsTest",
    "ledare.layout.stick.cases.requests_test.RequestsTest",
    "ledare.layout.stick.cases.requests_test.StatedBackTest",
    "ledare.layout.stick.cases.room_test.RoomTest.test_a_conflict_across_x_says_nothing_of_the_rows",
    "ledare.layout.stick.cases.room_test.RoomTest.test_on_free_gaps_the_error_leads_with_what_no_gaps_fix",
    "ledare.layout.stick.cases.room_test.RoomTest.test_where_no_gaps_would_do_the_error_says_so",
    "ledare.layout.stick.cases.shapes_before_test",
];

fn main() -> ExitCode {
    lowering_cases::gate::run("stick_cases_parity", PORTED, &stick_cases::cases())
}
