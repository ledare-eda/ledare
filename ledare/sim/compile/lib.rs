// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The deck compiler in Rust (`ledare/sim/compile`, proposals/measurement_api.md,
//! Step 4): pure leaf helpers for process gradients, BSIM4 diffusion stress,
//! read-back deck commands, SPICE module writing, and the shared probe walk,
//! carrying no dependency on `//ledare/spec`.

pub mod adapt;
pub mod gradient;
pub mod mismatch;
pub mod netlister;
pub mod readback;
pub mod spice_writer;
pub mod stress;

pub use sim_compile_probed as probed;

#[cfg(test)]
mod adapt_tests;
#[cfg(test)]
mod leaves_tests;
#[cfg(test)]
mod mismatch_tests;
#[cfg(test)]
mod netlister_tests;
#[cfg(test)]
mod spice_writer_tests;
