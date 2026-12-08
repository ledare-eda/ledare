// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extraction check, report records and wiring coupling of a block under
//! test, in Rust (docs/proposals/done/block_under_test_in_rust.md, step 1b).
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
//! `net_names::flat_nets`, `capacitances::{of_typed_cards, pair_key}`,
//! `dut_places::{bbox, points_of, sizes_of, Tree}`,
//! `estimates::{firmness_words, estimated_words, stresses, stress_cells}`,
//! `planned_estimates::basis_words`, `quantity::value_in`,
//! `python_format::{format_g, format_general, format_fixed, splitlines,
//! true_divide}`, `ledare_literals::quoted`, and `upb_maps::{delimited, map}`.

#![deny(missing_docs)]

use buffa::Message;
use circuit_rust_proto::ledare::{Module, Package};
use dut_rust_proto::ledare::dut::BlockUnderTest;

pub mod block;
pub mod coupling;
pub mod extracted;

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

/// Encodes `message` deterministically in ascending field-number order,
/// matching Python protobuf (upb) byte for byte: buffa writes fields 1..=14,
/// [`coupling::coupling_field_bytes`] writes field 15 in upb's map key order,
/// and buffa writes fields 17..=18.
#[must_use]
pub fn encode_block_under_test(mut message: BlockUnderTest) -> Vec<u8> {
    let coupling = std::mem::take(&mut message.coupling);
    let facts = std::mem::take(&mut message.facts);
    let taken = std::mem::take(&mut message.taken);
    let mut out = message.encode_to_vec();
    out.extend_from_slice(&coupling::coupling_field_bytes(&coupling));
    let tail = BlockUnderTest {
        facts,
        taken,
        ..Default::default()
    };
    out.extend_from_slice(&tail.encode_to_vec());
    out
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
