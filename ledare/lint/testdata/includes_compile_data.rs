// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fixture for `pdk_names` Rust `compile_data` scanning: embeds a file with a
//! PDK name via `include_str!`.

pub const STYLE: &str = include_str!("included_pdk.css");
