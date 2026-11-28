//! The parity gate of the routing's cases that need no rows
//! (lowering_cases' `cases`), as lowering_cases' `gate` runs it: each
//! ported case's requests held byte for byte to those that its Python test
//! made at a base, as the recorder recorded them (gate.rs says how).

use std::process::ExitCode;

/// The tests that it ports: the modules and the classes each of whose
/// tests is a case, and of those whose other tests the rows' gate
/// (draw/lowering_cases:rows_cases_parity) or the Python holds, each test
/// that is a case.
const PORTED: &[&str] = &[
    "ledare.layout.routing.lowering.arrays_before_test",
    "ledare.layout.routing.lowering.assembled_test",
    "ledare.layout.routing.lowering.completion_test.UnheldTest.test_no_order_keeps_apart_a_shape_that_no_object_holds",
    "ledare.layout.routing.lowering.end_rooms_test.CrossedStacksTest",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_a_branch_at_the_far_station_stands_within_the_room",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_an_edge_that_a_boundary_sets_holds_the_rooms",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_every_pad_that_g13_proposes_lies_within_the_room",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_no_end_pads_at_a_via_releases_its_rooms_alone",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_no_end_pads_releases_the_rooms_of_its_nets_and_metals",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_sky130A_keeps_no_room_and_draws_as_before",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_the_rooms_keep_the_drawn_space_and_are_drawn_by_none",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_where_no_room_fits_the_conflict_names_no_end_pads",
    "ledare.layout.routing.lowering.matched_gates_test.PlacedGatesTest.test_the_program_refuses_a_waiver_by_paths_of_no_recorded_group",
    "ledare.layout.routing.lowering.own_net_test",
    "ledare.layout.routing.lowering.past_64_bits_test",
    "ledare.layout.routing.lowering.plate_reach_test",
    "ledare.layout.routing.lowering.reading_test",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_a_pad_just_past_its_native_metal_closes_only_a_subspacing_notch",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_a_runs_minimum_area_counts_the_pads_at_its_ends",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_automatic_native_area_credit_falls_back_to_sized_access",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_connected_via_pads_close_only_subspacing_run_notches",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_interior_joint_keeps_branch_via_order_and_export",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_native_area_requires_existing_qualified_metal",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_run_area_still_rejects_a_too_short_split_wire",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_the_fill_joins_the_straps_on_its_native_metal",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_vias_that_a_run_joins_merge_without_a_notch_or_a_neck",
    "ledare.layout.routing.lowering.site_bounds_test.ManyMembersTest",
    "ledare.layout.routing.lowering.site_bounds_test.SolvedBoundsTest",
    "ledare.layout.routing.lowering.sides_test.LoweredSideTest",
];

fn main() -> ExitCode {
    lowering_cases::gate::run("cases_parity", PORTED, &lowering_cases::cases())
}
