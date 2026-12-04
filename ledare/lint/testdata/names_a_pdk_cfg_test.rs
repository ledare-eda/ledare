// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fixture for the `pdk_names` aspect: a Rust crate whose only PDK names are
//! in comments and `#[cfg(test)]` items (inline and out-of-line).

#[cfg(test)]
#[path = "cfg_test_only_tests.rs"]
mod ext_tests;

/// Comments may mention SKY130 or GF180MCU as examples.
pub fn neutral() -> &'static str {
    "generic_pdk"
}

#[cfg(test)]
mod inline_tests {
    const _PDK: &str = "SKY130";
}
