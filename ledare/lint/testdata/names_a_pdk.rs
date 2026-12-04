// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fixture for the `pdk_names` aspect's analysis tests: a Rust crate with a
//! production PDK string and a `#[cfg(test)]` module.

#[cfg(test)]
#[path = "cfg_test_only_tests.rs"]
mod tests;

pub const PDK: &str = "GF180MCU";
