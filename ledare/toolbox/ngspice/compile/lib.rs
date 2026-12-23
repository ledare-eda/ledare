// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The deck compiler in Rust (`ledare/toolbox/ngspice/compile`, the ngspice
//! simulator's, proposals/done/measurement_api.md, Step 4, and
//! proposals/done/pdk_packages.md, step 4): pure helpers for process gradients, BSIM4 diffusion stress,
//! read-back deck commands, mismatch dealing, SPICE module writing, netlisting,
//! input adaptation, tolerances, full deck compilation, and the shared probe
//! walk, carrying no dependency on `//ledare/spec`.

pub mod ablation;
pub mod adapt;
pub mod deck;
pub mod mask;
pub mod meters;
pub mod mismatch;
pub mod netlister;
pub mod process;
pub mod readback;
pub mod readings;
pub mod stored;
pub mod tolerances;

pub use sim_compile_probed as probed;
// The writer of SPICE cards, a crate of its own that links nothing of the
// simulator's configuration, so that LVS's reference netlist needs none.
pub use spice_cards::{body, gradient, spice_writer, stress};

#[cfg(test)]
mod ablation_tests;
#[cfg(test)]
mod adapt_tests;
#[cfg(test)]
mod deck_tests;
#[cfg(test)]
mod leaves_tests;
#[cfg(test)]
mod mask_tests;
#[cfg(test)]
mod mismatch_tests;
#[cfg(test)]
mod netlister_tests;
#[cfg(test)]
mod stored_tests;
