// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check in Rust (proposals/done/layout_in_rust.md, step 16h), of
//! the readings that its action gives it (symmetry_readings.proto): the
//! extracted netlist's cards (`cards`), its passives' sizes and its devices'
//! points of the extraction's typed result and the units and the fingers of
//! the cells that it was extracted from (`Evidence`), the schematic's names in them
//! (the crate `net_names`, ledare/circuit) and the nets' capacitances
//! (`parasitics`); the nets' resistor networks, solved (`networks`); the
//! pairs' comparison (`compare`), the calibration (`calibration`) and the
//! matched groups' comparison (`groups`); and the report that the check's
//! program (symmetry_report.rs) writes of them (`report`).
//! Each refusal is Python's, by its class and its words (`Raised`).

mod allocation;
pub mod calibration;
pub mod cards;
pub mod compare;
pub mod groups;
pub mod networks;
pub mod parasitics;
pub mod report;

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;

#[cfg(test)]
mod parallel_mosfets_tests;

/// An error as the Python raised it: its class and its words, the net
/// names' crate's (ledare/circuit/net_names.rs), which the check shares.
pub use net_names::Raised;

/// What the comparisons read of a block's extraction and its cells, the
/// extracted passives' sizes by their cards' names, and what they read of
/// the PDK with it.
pub use allocation::{Evidence, Sizes, Sizing};
