// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The quantiles that bound a statistic of Monte Carlo samples at the
//! confidence of every spec (decisions/specs.md, "A statistic of Monte Carlo
//! samples is checked by its one-sided 95 % confidence bound, ..."): scipy's,
//! which a build action computes (quantile_table.py) for each number of
//! degrees of freedom that a statistic may take, from 1, of two samples, to
//! one less than `MOST_SAMPLES`, and which the crate compiles in, as the crate
//! `quantity` compiles its registry, so that they are scipy's doubles by
//! construction, on whatever machine builds them, and no program that bounds a
//! statistic carries scipy. statistics_scipy_test holds each to scipy's.

use std::sync::LazyLock;

use buffa::Message;
use quantiles_rust_proto::ledare::Quantiles;

/// The one-sided confidence of every statistic's bounds: Ledare's, the same
/// in every spec, so that margins compare across blocks and a spec can't buy
/// a pass with less (spec.py's `CONFIDENCE`). The table is computed at it,
/// which a test holds.
pub const CONFIDENCE: f64 = 0.95;

/// The most samples of which a statistic is bounded: the table holds the
/// quantiles of 1 to `MOST_SAMPLES - 1` degrees of freedom, as many as
/// BUILD.bazel's `quantiles_binpb` asks for, which a test holds. The specs'
/// statistics are of 2 to 176 samples, and the tests' of up to 4000.
pub const MOST_SAMPLES: usize = 10_000;

static BYTES: &[u8] = include_bytes!(env!("QUANTILES"));

static TABLE: LazyLock<Quantiles> = LazyLock::new(|| {
    Quantiles::decode_from_slice(BYTES).expect("quantiles.binpb decodes as Quantiles")
});

/// The quantiles of one number of degrees of freedom at `CONFIDENCE`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quantile {
    /// The chi-square value that they exceed with probability
    /// 1 - `CONFIDENCE`, of which a standard deviation's lower bound is made.
    pub chi_square_high: f64,
    /// The chi-square value that they exceed with probability `CONFIDENCE`,
    /// of which its upper bound is made.
    pub chi_square_low: f64,
    /// The value of Student's t below which `CONFIDENCE` of it lies, of
    /// which a mean's bounds are made.
    pub student_t: f64,
}

/// The quantiles of `degrees` degrees of freedom: None of none, or of more
/// than the table holds.
pub fn of(degrees: usize) -> Option<Quantile> {
    let index = degrees.checked_sub(1)?;
    Some(Quantile {
        chi_square_high: *TABLE.chi_square_high.get(index)?,
        chi_square_low: *TABLE.chi_square_low.get(index)?,
        student_t: *TABLE.student_t.get(index)?,
    })
}

#[cfg(test)]
#[path = "quantiles_tests.rs"]
mod tests;
