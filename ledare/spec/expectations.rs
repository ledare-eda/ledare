// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The expectation core (proposals/done/measurements.md, "The runner, in Rust
//! from the start", step 3; decisions/specs.md, "The expectation core is the
//! crate `expectations`, ..."): what a spec's expectations mean, on
//! measurement.proto's messages, which the spec framework in Python reaches
//! through `ledare.spec._expectations` and the runner of specs as data is to
//! use as it is, so that both runners share one implementation. It moves
//! from spec.py, reports.py and reading.py slice by slice, each keeping
//! every report's bytes: this one holds a limit made from its bounds, a
//! value's margins at it (`limits`), and the order in which a value or a
//! measurement is the one nearest failing (`order`); an expectation's
//! values, quantities or statistics of them, converted into its limit's
//! unit (`values`), and the expectation stated, its limit made of
//! quantities, and the measurement that it records (`recording`), on the
//! crate `quantity`'s units; several values in one statement, every one
//! held to one limit or each a measurement of its own, by their keys, and a
//! functional check's conditions (`several`); statistics of Monte Carlo
//! samples (`statistics`), with their bounds from scipy's quantiles, which
//! the crate compiles in (`quantiles`), and their arithmetic by kind
//! (`estimates`); and a measurement's sensitivities to gradients across the
//! block, the parts of its values odd in each, in their units, and their
//! worsts over the direction, with CPython's `math.hypot` (`gradients`).
//!
//! Its arithmetic is Python's, to the bit: IEEE's operations, which round
//! alike in both languages, in the order in which spec.py wrote them, and
//! Python's `min`, which keeps the first of those that tie, with its
//! comparisons of tuples, where `f64::min` and `f64::total_cmp` would order
//! signed zeros and NaN otherwise; numpy's, in its order of summation; and
//! CPython's own algorithms, where Python's are its own, as `math.hypot` is.

pub mod estimates;
pub mod gradients;
pub mod limits;
pub mod order;
pub mod quantiles;
pub mod recording;
pub mod several;
pub mod statistics;
pub mod values;

use std::fmt;

/// Why a limit can't be made, or a measurement recorded, in the words that
/// spec.py raised as a `ValueError`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
