// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Decoding simulation results into `protocol::SimulationResult` messages
//! (`lookup`, `results`), apart from the rest of `spec_runner` so standalone
//! callers (the Python decode extension for `data_run`, `measured.py`, and
//! tests) link only the decoder, `raw_plot` and `external_spice`.

pub mod lookup;
pub mod results;

#[cfg(test)]
mod decode_tests;

/// The deck compiler's input messages (fixtures, conditions and plans).
pub use compile_rust_proto::ledare::sim as compile;

/// The messages of the protocol that a type's program speaks.
pub use protocol_rust_proto::ledare::measurements as protocol;
