// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extraction check, report records and wiring coupling of a block under
//! test, in Rust (docs/proposals/block_under_test_in_rust.md, step 1b).
//!
//! Ports the computation of `ledare/layout/extracted.py` ([`extracted`]),
//! `ledare/spec/dut/block.py` and `ledare/sim/stress.py`'s `fingers`
//! ([`block`]), and `ledare/spec/dut/dut.py`'s `chosen_mismatch`,
//! `stress_coefficients`, `coupling` and `wiring_coupling` ([`block`] and
//! [`coupling`]).
//!
//! Reuses `circuit_cards::of_extraction`, `circuit_cards::number`,
//! `circuit::validate::validate`, `circuit::symmetry::partial`,
//! `circuit::intents::classified_nets`, `circuit::devices::terminals`,
//! `net_names::{flat_nets, net}`,
//! `dut_places::{bbox, points_of, sizes_of, Tree}`,
//! `estimates::{firmness_words, estimated_words, stresses, stress_cells}`,
//! `planned_estimates::basis_words`, `quantity::value_in`,
//! `python_format::{format_g, format_general, format_fixed, splitlines,
//! true_divide}`, and `ledare_literals::quoted`.
//!
//! Keeps minimal local copies of two helpers left for step 4
//! (`docs/proposals/block_under_test_in_rust.md`, step 4):
//!
//! - `net_names` (typed-card `capacitors` and unordered-pair `capacitances`,
//!   from `ledare/layout/names.py` and `parasitics.py`, whose step-4 fold
//!   shares the sum with sign-off's symmetry check);
//! - `upb_maps` (`upb_order`, `varint`, `delimited`, `map`, from
//!   `ledare/signoff/measure/upb_maps.rs`, whose crate `prepared_rust`
//!   restricts visibility to `signoff`, `spec/gate`, and `pools`).

#![deny(missing_docs)]

use circuit_rust_proto::ledare::{Module, Package};

pub mod block;
pub mod coupling;
pub mod extracted;
mod net_names;
mod upb_maps;

/// Returns `package`'s top module (matching `package.top`).
///
/// # Errors
///
/// Returns an error message if no module in `package.modules` is named
/// `package.top`.
pub fn top_module(package: &Package) -> Result<&Module, String> {
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("package has no top module {}", package.top))
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
