// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Descriptor-driven parameter and requirement validation, merging, clearing,
//! variant and child assembly, lifetime extraction, and deterministic binary
//! serialization.
//!
//! Shared core used by both the native `merge_parameters` CLI binary and the
//! `ledare._parameters` PyO3 extension.

pub mod encode;
pub mod lifetime;
pub mod merge;
pub mod schema;
pub mod validate;
pub mod values;

use std::fmt;

pub use encode::encode_deterministic;
pub use lifetime::extract_lifetime;
pub use merge::{
    ChildInput, VariantInput, cleared, exposed_fields, merge_parameters, merge_requirements,
    replaced,
};
pub use schema::{FieldMeta, MessageSetExtInfo, Schema, decode_options};
pub use validate::{check_fields, check_quantities, find_initialization_errors, outside_ranges};
pub use values::{ParamKey, ParamValue, with_values};

/// Full proto name of `ledare.Quantity`.
pub const QUANTITY_FULL_NAME: &str = "ledare.Quantity";

/// Full proto name of `ledare.Lifetime`.
pub const LIFETIME_FULL_NAME: &str = "ledare.Lifetime";

/// An error in reading, validating, merging, or clearing parameters or
/// requirements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamError(pub String);

impl ParamError {
    /// Creates an error with `message`.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParamError {}

#[cfg(test)]
#[path = "params_tests.rs"]
mod tests;
