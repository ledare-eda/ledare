// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's cases built in Rust (lowering_cases), each run through the
//! lowering's program and held to what its Python test held of what the
//! program gave, its refusal's words whole.

#[path = "hand_written_tests.rs"]
mod hand_written;
#[path = "no_rows_tests.rs"]
mod no_rows;
#[path = "plate_reach_tests.rs"]
mod plate_reach;
#[path = "sides_tests.rs"]
mod sides;
