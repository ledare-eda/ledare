//! The parity gate of the routing's cases that place rows from declarations
//! (rows_cases' `cases`), as lowering_cases' `gate` runs it: each ported
//! case's requests held byte for byte to those that its Python test made at
//! a base, as the recorder recorded them (routing/lowering/cases/gate.rs
//! says how).

use std::process::ExitCode;

/// The tests that it ports: the modules and the classes each of whose
/// tests is a case, and of those whose other tests the lowering's gate
/// (routing/lowering:cases_parity) or the Python holds, each test that is a
/// case: within_test.py's by their ids, as the Python keeps its test of
/// graph_messages.py's refusal, which sends no request.
const PORTED: &[&str] = &[
    "ledare.layout.routing.lowering.capacitor_edges_test.CapacitorEdgesTest.test_an_order_can_abut_a_projected_bound_without_a_margin",
    "ledare.layout.routing.lowering.capacitor_edges_test.CapacitorEdgesTest.test_lowering_accepts_disjoint_and_refuses_inside_and_crossing",
    "ledare.layout.routing.lowering.capacitor_edges_test.CapacitorEdgesTest.test_lowering_proves_enclosure_of_the_whole_plate",
    "ledare.layout.routing.lowering.completion_test.HolderLayersTest",
    "ledare.layout.routing.lowering.completion_test.UnheldTest.test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused",
    "ledare.layout.routing.lowering.end_rooms_test.BoxWithoutBoundaryTest",
    "ledare.layout.routing.lowering.end_rooms_test.EndRoomsTest.test_images_keep_mirrored_rooms_and_no_second_cut_is_lost",
    "ledare.layout.routing.lowering.matched_vias_test",
    "ledare.layout.routing.lowering.notch_test",
    "ledare.layout.routing.lowering.own_orders_test",
    "ledare.layout.routing.lowering.rail_continues_test",
    "ledare.layout.routing.lowering.requests_test.PathsTest",
    "ledare.layout.routing.lowering.requests_test.RequestsTest",
    "ledare.layout.routing.lowering.requests_test.StatedBackTest",
    "ledare.layout.routing.lowering.room_of_test.RoomOfTest.test_the_errors_room_is_its_room_requests",
    "ledare.layout.routing.lowering.room_of_test.RoomOfTest.test_the_room_holds_a_stated_order_as_the_draw_pass_holds_it",
    "ledare.layout.routing.lowering.room_of_test.RoomOfTest.test_the_room_holds_the_orders_that_the_layout_states",
    "ledare.layout.routing.lowering.room_of_test.RoomOfTest.test_the_rows_at_the_rooms_gaps_hold_the_track_and_no_nearer",
    "ledare.layout.routing.lowering.room_of_test.RowNamedYTest",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_a_reaching_junction_ends_one_segment_that_a_counterpart_holds",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_a_via_pad_lies_along_a_pin_that_holds_it_only_so",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_an_object_on_layers_keeps_their_spacing_and_a_grid",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_bend_direction_conflict_names_segment_and_pins",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_cross_net_branch_is_rejected",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_direct_via_landing_must_fit_native_terminal",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_each_way_of_a_vias_cuts_fits_its_pin_alone",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_layer_change_requires_explicit_via",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_native_pin_mirror_axes_and_a_completed_obstacle_order",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_obstacle_needs_a_selected_side",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_reordering_declarations_does_not_change_geometry",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_reversing_endpoint_spelling_preserves_physical_geometry",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_split_each_segment_keeps_bends_branches_and_vias",
    "ledare.layout.routing.lowering.segments_test.SegmentsTest.test_via_area_is_shared_only_on_incident_segment_layers",
    "ledare.layout.routing.lowering.sides_test.SideStatementTest.test_a_side_whose_via_no_lowering_held_is_refused_at_finish",
    "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.test_a_name_of_no_via_of_the_nets_is_refused",
    "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.test_a_name_that_no_lowering_found_is_refused",
    "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.test_a_named_via_that_would_take_two_keeps_one",
    "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.test_a_via_named_without_its_mirror_image_is_refused",
    "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.test_the_named_vias_keep_one_cut_and_the_others_take_two",
    "ledare.layout.routing.lowering.site_bounds_test.SiteBoundsTest",
    "ledare.layout.routing.lowering.supply_wires_test",
    "ledare.layout.routing.lowering.widths_test",
    "ledare.layout.routing.lowering.within_test.WithinTest.test_a_spine_held_at_a_bands_right_end_stands_flush_with_it",
    "ledare.layout.routing.lowering.within_test.WithinTest.test_a_spine_held_by_its_points_stands_its_wire_past_a_narrower_band",
    "ledare.layout.routing.lowering.within_test.WithinTest.test_a_turn_held_by_its_point_stands_within_a_band_on_each_pdk",
    "ledare.layout.routing.lowering.within_test.WithinTest.test_a_within_of_no_items_own_shape_or_of_no_object_is_refused",
];

fn main() -> ExitCode {
    lowering_cases::gate::run("rows_cases_parity", PORTED, &rows_cases::cases())
}
