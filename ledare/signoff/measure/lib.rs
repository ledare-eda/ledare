// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `signoff_measure`: sign-off's own measuring in Rust
//! (proposals/done/measurement_api.md, step 7), which the planners of the
//! electromigration, channels' and symmetry pools and their readings'
//! writers link (the proposal's Decided 5: sign-off's own measurements are
//! no measurement types). It depends on no solver, no
//! cell of a PDK and no runner: a pool's identity (`identity`), the
//! testbenches that it simulates (`transform`), of the block's circuit or of
//! the extraction of its layout (`extracted`), what it reads of their
//! results (`extract`), and the block's spec's hooks and the conditions of
//! its use (`hooks`).
//!
//! A citation of a retired Python implementation in this crate's comments, as
//! "(simulation.py's `_DcTerminals`)", names what the Rust replaced, which step
//! 8 of proposals/done/measurement_api.md deleted; git keeps it.

pub mod extract;
pub mod extracted;
pub mod hooks;
pub mod identity;
pub mod transform;

#[cfg(test)]
mod testing;
