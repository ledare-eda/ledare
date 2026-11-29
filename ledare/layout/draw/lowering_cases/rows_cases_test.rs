// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's cases that place rows from declarations (rows_cases), each
//! run through the lowering's program and held to what its Python test held
//! of what the program gave, its refusal's words whole.

#[path = "capacitor_edges_tests.rs"]
mod capacitor_edges;
#[path = "completion_tests.rs"]
mod completion;
#[path = "end_rooms_tests.rs"]
mod end_rooms;
#[path = "matched_vias_tests.rs"]
mod matched_vias;
#[path = "notch_tests.rs"]
mod notch;
#[path = "own_orders_tests.rs"]
mod own_orders;
#[path = "paths_tests.rs"]
mod paths;
#[path = "pins_alone_tests.rs"]
mod pins_alone;
#[path = "plate_reach_words_tests.rs"]
mod plate_reach_words;
#[path = "rail_continues_tests.rs"]
mod rail_continues;
#[path = "requests_tests.rs"]
mod requests;
#[path = "room_of_tests.rs"]
mod room_of;
#[path = "segments_tests.rs"]
mod segments;
#[path = "side_statements_tests.rs"]
mod side_statements;
#[path = "sides_words_tests.rs"]
mod sides_words;
#[path = "single_cut_vias_tests.rs"]
mod single_cut_vias;
#[path = "site_bounds_tests.rs"]
mod site_bounds;
#[path = "stated_tests.rs"]
mod stated;
#[path = "supply_wires_tests.rs"]
mod supply_wires;
#[path = "widths_tests.rs"]
mod widths;
#[path = "within_tests.rs"]
mod within;

use lowering_cases::{first, refused, result_of};
use lowering_rust_proto::ledare::lowering;

/// The refusal of `request`'s first request, its kind and its words.
fn refusal(request: lowering::Request) -> (lowering::refused::Kind, String) {
    refused(&result_of(&first(request)))
}

/// The words of the Unproven failure that `request`'s first request gave,
/// as the Python's Unproven said them (`str(messages.error_of_message(m))`,
/// failure_words' `text`); a failure of another kind, a refusal among them,
/// fails the test, as the Python required an Unproven.
fn unproven(request: lowering::Request) -> String {
    let result = result_of(&first(request));
    let Some(lowering_cases::Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Unproven(_)) = &failure.failure else {
        panic!("an Unproven: {failure:?}");
    };
    failure_words::text(&lowering_cases::failure(&result))
}
