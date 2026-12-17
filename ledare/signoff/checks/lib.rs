// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared leaf metadata for Ledare's built-in sign-off checks.
//!
//! Per-PDK check policy (`shortfall_uses_figure`, `unfinished`, `opt_out`,
//! `opt_out_follows`, `basis`, `purposes`, `reads_layout`, `reads_spec`, etc.)
//! lives in each PDK's compiled `ledare.PdkList`. This crate holds only the
//! intrinsic traits of Ledare's own invariants and built-in checks (counted
//! bound nouns, fill sensitivity for inheritance) and shared item-string
//! codecs (`item_keys`, `symmetry_items`) so producers, `ledare/exceptions`,
//! check judges, and `ledare/signoff/table` share one source of truth without
//! pulling in measuring code, judging code, or PDK data.

pub mod item_keys;
pub mod registry;
pub mod symmetry_items;

pub use registry::{
    BUILTIN_CHECKS, BuiltinCheck, CountedKind, CountedNoun, INVARIANT_CHECK_KEYS, INVARIANT_CHECKS,
    INVARIANT_UNFINISHING, InvariantCheck, builtin, check_reads_fill, counted, finding_counted,
    finding_counted_nouns,
};
