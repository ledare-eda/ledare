// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Estimate basis words (`estimates.py`'s `BASIS`).
//!
//! Minimal copy of `planned_estimates::basis_words` (`ledare/pdk/planned_estimates.rs`);
//! `estimates.rs` currently provides `firmness_words` and `estimated_words` alone.

use buffa::EnumValue;
use estimate_part_rust_proto::ledare::Basis;

/// What an estimate rests on, in the words that the results quote
/// (`estimates.py`'s `BASIS`); `None` where the estimate states none or an
/// unknown value.
pub(crate) fn basis_words(basis: EnumValue<Basis>) -> Option<&'static str> {
    match basis.as_known() {
        Some(Basis::SAME_PDK_FIGURE) => Some("the same PDK's figure"),
        Some(Basis::OTHER_PDK_FIGURE) => Some("another PDK's figure"),
        Some(Basis::OTHER_PDK_RULE) => Some("another PDK's rule"),
        Some(Basis::OTHER_PDK_MODEL_RANGE) => Some("another PDK's model range"),
        Some(Basis::OTHER_PDK_FORMULA) => Some("another PDK's formula"),
        Some(Basis::MEASUREMENT) => Some("a published measurement"),
        Some(Basis::RULE_OF_THUMB) => Some("a rule of thumb"),
        _ => None,
    }
}
