// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Stick lowering cases (`stick_cases`), each run through the lowering's
//! program and held to what its Python test in `ledare/layout/stick/cases/`
//! held of what the program gave, its refusal and Unproven words whole.

#[path = "stick_frames_rooms_tests.rs"]
mod stick_frames_rooms;
#[path = "stick_passives_tests.rs"]
mod stick_passives;
#[path = "stick_requests_tests.rs"]
mod stick_requests;
#[path = "stick_room_tests.rs"]
mod stick_room;
#[path = "stick_shapes_before_tests.rs"]
mod stick_shapes_before;
