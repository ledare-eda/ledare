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
//! `estimates::{firmness_words, estimated_words, stresses, stress_cells}`,
//! `planned_estimates::basis_words`, `quantity::value_in`,
//! `python_format::{format_g, format_general, format_fixed, splitlines,
//! true_divide}`, and `ledare_literals::quoted`.
//!
//! Keeps minimal local copies of three helpers whose crates cannot be linked
//! here without editing existing targets (to be folded in a later cleanup):
//!
//! - `cell_box` (top-cell bounding box of a validated `cell.proto` `Library`,
//!   from `cell_tree.rs` / `geometry.rs`, whose package visibility excludes
//!   `//ledare/spec/dut`);
//! - `net_names` (`flat_nets`, `net`, typed-card `capacitors` and pair
//!   `capacitances`, from `ledare/circuit/net_names.rs`, whose visibility is
//!   restricted to `symmetry` and `extraction`, and `parasitics.py`);
//! - `upb_maps` (`upb_order`, `varint`, `delimited`, `map`, from
//!   `ledare/signoff/measure/upb_maps.rs`, whose crate `prepared_rust`
//!   restricts visibility to `signoff`, `spec/gate`, and `pools`).

#![deny(missing_docs)]

pub mod block;
mod cell_box;
pub mod coupling;
pub mod extracted;
mod net_names;
mod upb_maps;

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
