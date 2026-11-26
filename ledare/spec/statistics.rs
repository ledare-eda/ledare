//! Statistics of Monte Carlo samples (decisions/specs.md, "Monte Carlo
//! statistics"): samples, quantities, as numbers in one unit, their normative
//! unit unless the spec names one (`samples`, `normative`), and their standard
//! deviation and mean, each with its one-sided bounds at the confidence
//! (`sigma`, `mean`), as spec.py computed them with numpy and scipy, to the
//! bit: numpy's sum, pairwise in blocks of eight within its default buffers
//! of 8192 values (`sum`), `np.std`'s two passes, IEEE's square root, which
//! Python's `math.sqrt` and numpy's take, and scipy's quantiles, which the
//! crate holds (`quantiles`). And Python's own `sum` of floats, which a
//! spec's `sum(...)` adds by (`builtin_sum`).
//!
//! `builtin_sum` is derived from CPython 3.12's Python/bltinmodule.c
//! (`builtin_sum_impl`), Copyright (c) 2001 Python Software Foundation; All
//! Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says. `pairwise` is derived from NumPy
//! 1.26.4's numpy/core/src/umath/loops_utils.h.src (`pairwise_sum`, of
//! doubles), Copyright (c) 2005-2023, NumPy Developers; under NumPy's
//! BSD-3-Clause licence, as third_party/licenses/README.md says.

use expectations_rust_proto::ledare::Statistic;
use quantity_rust_proto::ledare::Quantity;

use crate::estimates::{Estimate, Refusal};
use crate::quantiles::{self, CONFIDENCE, MOST_SAMPLES};

/// The values that numpy's sum adds pairwise at a time, the size of its
/// iterator's buffer, and adds those sums in order: its default
/// (`np.getbufsize()`), which the crate reproduces. A program that set
/// another (`np.setbufsize`) would sum more than 8192 values otherwise;
/// nothing in Ledare sets one.
const BUFFER: usize = 8192;

/// The values that numpy's pairwise sum adds in one block, with eight
/// accumulators, rather than halving them (its `PW_BLOCKSIZE`).
const BLOCK: usize = 128;

/// numpy's sum of `values`, as `np.sum`, `np.mean` and `np.std` of a
/// contiguous array of doubles add them: from 0, the identity of its add,
/// each buffer of `BUFFER` values in turn, each summed pairwise (`pairwise`).
pub fn sum(values: &[f64]) -> f64 {
    values
        .chunks(BUFFER)
        .fold(0.0, |total, buffer| total + pairwise(buffer))
}

/// Python's sum of `values`, floats, as its builtin `sum` adds them from
/// its start, the int 0, since 3.12: the first added to 0, then each of the
/// rest with Neumaier's compensation, which it adds at the end where it is
/// finite and not 0 (CPython's `builtin_sum_impl`), so that a spec's
/// `sum(...)` adds a comprehension's figures as a Python spec's `sum` did.
/// 0 of none.
pub fn builtin_sum(values: &[f64]) -> f64 {
    let Some((first, rest)) = values.split_first() else {
        return 0.0;
    };
    let mut total = 0.0 + first;
    let mut compensation = 0.0;
    for &value in rest {
        let next = total + value;
        if total.abs() >= value.abs() {
            compensation += (total - next) + value;
        } else {
            compensation += (value - next) + total;
        }
        total = next;
    }
    if compensation != 0.0 && compensation.is_finite() {
        total += compensation;
    }
    total
}

/// numpy's pairwise sum of `values` (its `pairwise_sum` of doubles): fewer
/// than eight in order; up to `BLOCK` in eight accumulators, each of every
/// eighth value, added as a tree, then the rest in order; more split in two
/// at half, rounded down to a multiple of eight, each summed so.
fn pairwise(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 8 {
        return values.iter().fold(-0.0, |total, value| total + value);
    }
    if n <= BLOCK {
        let mut r = [0.0; 8];
        r.copy_from_slice(&values[..8]);
        let whole = n - n % 8;
        for eight in values[8..whole].chunks_exact(8) {
            for (accumulator, value) in r.iter_mut().zip(eight) {
                *accumulator += value;
            }
        }
        let tree = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        return values[whole..]
            .iter()
            .fold(tree, |total, value| total + value);
    }
    let half = n / 2;
    let half = half - half % 8;
    pairwise(&values[..half]) + pairwise(&values[half..])
}

/// The standard deviation of `values`, of which it takes at least two, with
/// one degree of freedom less than their number (ddof 1), as `np.std`
/// computes it: their mean, the sum of their squared deviations from it, that
/// over n - 1, and its square root.
pub fn deviation(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = sum(values) / n;
    let squares: Vec<f64> = values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .collect();
    (sum(&squares) / (n - 1.0)).sqrt()
}

/// The normative unit of samples in `units`, which those whose units have
/// one establish, whatever their order: `mean([100 V/V, 40 dB])` and
/// `mean([40 dB, 100 V/V])` are both of V/V. Refused, as a QuantityError,
/// where none has one, as samples in dB alone don't say whether they are of
/// V/V or W/W, or where they disagree, as V and A do: the statistic, named
/// `statistic`, names its unit then.
pub fn normative(units: &[&str], statistic: &str) -> Result<String, Refusal> {
    let mut established: Vec<String> = Vec::new();
    for unit in units {
        if let Ok(found) = quantity::normative(unit)
            && !established.contains(&found)
        {
            established.push(found);
        }
    }
    if let [one] = established.as_slice() {
        return Ok(one.clone());
    }
    let mut named: Vec<&str> = Vec::new();
    for unit in units {
        if !named.contains(unit) {
            named.push(unit);
        }
    }
    let units = named.join(", ");
    let why = if established.is_empty() {
        format!("samples in {units} establish no normative unit")
    } else {
        format!(
            "samples in {units} disagree on their normative unit, {}",
            established.join(" or ")
        )
    };
    Err(Refusal::Quantity(format!(
        "{statistic}: {why}; name the unit that the statistic is of, {statistic}(..., \
         unit=\"dB\") for one of levels"
    )))
}

/// `samples`, quantities, as numbers in one unit, and that unit: `unit`, or
/// else their normative unit (`normative`), the same for every unit of
/// their dimension, of the statistic named `statistic`. Refused for a sample
/// that lacks its value or its unit or doesn't convert, the first in order,
/// and for fewer than two, as numpy's shape of them says.
pub fn samples(
    samples: &[Quantity],
    unit: Option<&str>,
    statistic: &str,
) -> Result<(Vec<f64>, String), Refusal> {
    let stated = match unit {
        Some(unit) => unit.to_string(),
        None if samples.is_empty() => String::new(),
        None => {
            let units: Vec<&str> = samples
                .iter()
                .map(|sample| sample.unit.as_deref().unwrap_or(""))
                .collect();
            normative(&units, statistic)?
        }
    };
    let values = samples
        .iter()
        .map(|sample| quantity::value_in(sample, &stated))
        .collect::<Result<Vec<f64>, _>>()?;
    if values.len() < 2 {
        return Err(Refusal::Value(format!(
            "a statistic of samples needs at least two values, got ({},)",
            values.len()
        )));
    }
    Ok((values, stated))
}

/// The quantiles of `n` samples, of n - 1 degrees of freedom, for the
/// statistic named `statistic`: refused for more samples than the table
/// holds the quantiles of.
fn quantiles_of(n: usize, statistic: &str) -> Result<quantiles::Quantile, Refusal> {
    quantiles::of(n - 1).ok_or_else(|| {
        Refusal::Value(format!(
            "{statistic}: a statistic of {n} samples, where the expectation core holds the \
             quantiles that bound one of at most {MOST_SAMPLES} (ledare/spec/quantiles.rs)"
        ))
    })
}

/// The standard deviation of the population that `samples`, quantities,
/// sample (ddof 1), with its bounds from the chi-square distribution of
/// n - 1 degrees of freedom: exact for a normal population, as mismatch is
/// to first order. It is of their values in `unit`, or their normative unit
/// (`samples`), and in that unit's differences (`difference_unit`), a spread
/// and a difference: a spread of gains in V/V is in V/V, one of their levels,
/// in dB, a difference of dB, and one of temperatures in degC is in K.
pub fn sigma(samples: &[Quantity], unit: Option<&str>) -> Result<Estimate, Refusal> {
    let (values, stated) = self::samples(samples, unit, "sigma")?;
    let n = values.len();
    let s = deviation(&values);
    let quantiles = quantiles_of(n, "sigma")?;
    let degrees = (n - 1) as f64;
    Ok(Estimate(Statistic {
        estimate: s,
        lower: s * (degrees / quantiles.chi_square_high).sqrt(),
        upper: s * (degrees / quantiles.chi_square_low).sqrt(),
        samples: count(n),
        confidence: CONFIDENCE,
        spread: true,
        unit: quantity::difference_unit(&stated)?,
        difference: true,
        ..Default::default()
    }))
}

/// The mean of the population that `samples`, quantities, sample, with its
/// bounds from Student's t distribution of n - 1 degrees of freedom, the
/// mean plus or minus t s / sqrt(n). It is of their values in `unit`, or
/// their normative unit (`samples`), and in that unit: the mean of levels
/// isn't the level of their mean, so a mean of gains is of V/V, unless the
/// spec asks for the mean of their levels.
pub fn mean(samples: &[Quantity], unit: Option<&str>) -> Result<Estimate, Refusal> {
    let (values, stated) = self::samples(samples, unit, "mean")?;
    let n = values.len();
    let m = sum(&values) / n as f64;
    let quantiles = quantiles_of(n, "mean")?;
    let half = quantiles.student_t * deviation(&values) / (n as f64).sqrt();
    Ok(Estimate(Statistic {
        estimate: m,
        lower: m - half,
        upper: m + half,
        samples: count(n),
        confidence: CONFIDENCE,
        unit: stated,
        ..Default::default()
    }))
}

/// `n`, a number of samples that the table bounds, as `Statistic` counts.
fn count(n: usize) -> i32 {
    i32::try_from(n).expect("MOST_SAMPLES fits in an int32")
}

#[cfg(test)]
#[path = "statistics_tests.rs"]
mod tests;
