// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Validation, item-form checks, and extraction for block exceptions files.
//!
//! A block's exceptions file (`ledare.Exceptions` in `ledare/exceptions.proto`)
//! holds accepted rule shortfalls (`known_violation`), declined guideline
//! findings (`guideline_decline`), check opt-outs (`unchecked`),
//! block-owned transient figures (`transient_figure`), and what it takes of
//! Ledare's estimates (`estimate_decline`, `estimate_override`) for one or
//! more targets in a package (`docs/proposals/done/exceptions_file.md`,
//! `docs/proposals/done/symbolic_block_macros.md`).
//!
//! Every syntax and semantic error carries `<path>:<line>: ...` with the exact
//! 1-based line number from the source textproto. Check flags, known PDKs, and
//! guideline classifications are passed in as data so this crate names no PDK.

pub mod cli;
pub mod items;
pub mod textproto;
pub mod validate;

pub use items::{ITEM_CHECKS, ItemValidator, VOLTAGE_CAUSES, counted_noun};
pub use signoff_checks::INVARIANT_CHECKS;
pub use validate::{
    CheckBasisSpec, CheckSpec, ESTIMATE_KINDS, EstimateSpec, Estimates, ExceptionsError, Extracted,
    PdkCheckEntry, PdkChecks, TargetSpec, ValidationContext, inheritable_effective_inputs,
    invariant_checks, opt_out_message, parse_and_extract, parse_problems, validate_message,
};

#[cfg(test)]
mod tests;
