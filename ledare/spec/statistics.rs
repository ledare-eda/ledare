// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Statistics of Monte Carlo samples (decisions/specs.md, "Monte Carlo
//! statistics"): samples, quantities, as numbers in one unit, their normative
//! unit (`samples`, `normative`), none in dB, a level or a compound unit
//! with a logarithmic part, and their standard deviation and mean, each with
//! its one-sided bounds at the confidence (`sigma`, `mean`); and their
//! logarithms' mean and standard deviation, the geometric statistics, by the
//! same bounds of the logarithms (`geometric_mean`, `geometric_sigma`,
//! decisions/specs.md, "A geometric statistic is the mean or the standard
//! deviation of its samples' logarithms, ..."). `sigma` and `mean` are as
//! spec.py computed them with numpy and scipy, to the
//! bit: numpy's sum, pairwise in blocks of eight within its default buffers
//! of 8192 values (`sum`), `np.std`'s two passes, IEEE's square root, which
//! Python's `math.sqrt` and numpy's take, and scipy's quantiles, which the
//! crate holds (`quantiles`). And Python's own `sum` of floats, which a
//! spec's `sum(...)` adds by (`builtin_sum`).

use bounds::arithmetic::{self, Mode, Samples, Undefined};
use expectations_rust_proto::ledare::Statistic;
use numpy_statistics::pairwise;
use quantity::evaluator::Decibels;
use quantity_rust_proto::ledare::Quantity;

use crate::estimates::{Estimate, Refusal};
use crate::quantiles::{self, CONFIDENCE, MOST_SAMPLES};

/// The values that numpy's sum adds pairwise at a time, the size of its
/// iterator's buffer, and adds those sums in order: its default
/// (`np.getbufsize()`), which the crate reproduces. A program that set
/// another (`np.setbufsize`) would sum more than 8192 values otherwise;
/// nothing in Ledare sets one.
const BUFFER: usize = 8192;

/// numpy's sum of `values`, as `np.sum`, `np.mean` and `np.std` of a
/// contiguous array of doubles add them: from 0, the identity of its add,
/// each buffer of `BUFFER` values in turn, each summed pairwise (`pairwise`).
pub fn sum(values: &[f64]) -> f64 {
    values
        .chunks(BUFFER)
        .fold(0.0, |total, buffer| total + pairwise(buffer))
}

/// CPython's compensated sum, with zero for an empty slice.
pub fn builtin_sum(values: &[f64]) -> f64 {
    cpython_math::builtin_sum(values.iter().copied()).unwrap_or(0.0)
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

/// The unit that the statistic named `statistic` reads samples in `units`
/// in, as the one definition of a statistic's arithmetic chooses it for the
/// checker and the core (`arithmetic::samples_unit`): of linear samples the
/// normative unit that those whose units have one establish, whatever their
/// order, `mean([1 V, 500 mV])` and `mean([500 mV, 1 V])` both of V; of
/// samples in dB or levels, the first's. Refused, as a QuantityError, where
/// none has one, as a unit whose normative spelling passes the grammar's
/// bounds, or where they disagree, as V and A do.
pub fn normative(units: &[&str], statistic: &str) -> Result<String, Refusal> {
    Ok(arithmetic::samples_unit(statistic, units)
        .map_err(Undefined::from)?
        .unit)
}

/// `samples`, quantities, as numbers in one unit, and that unit, their
/// normative unit (`normative`), the same for every unit of their
/// dimension, of the statistic named `statistic`. Refused for a sample in
/// dB, a level or a compound unit with a logarithmic part, which the
/// statistic takes none of (`bounds::statistic_unit`), for a sample that
/// lacks its value or its unit or doesn't convert, the first in order, and
/// for fewer than two, as numpy's shape of them says.
pub fn samples(samples: &[Quantity], statistic: &str) -> Result<(Vec<f64>, String), Refusal> {
    let units: Vec<&str> = samples
        .iter()
        .map(|sample| sample.unit.as_deref().unwrap_or(""))
        .collect();
    for unit in &units {
        if quantity::check_unit(unit).is_ok() {
            bounds::statistic_unit(statistic, unit)
                .map_err(|refused| Refusal::Value(refused.to_string()))?;
        }
    }
    let stated = normative(&units, statistic)?;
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
/// to first order. It is of their values in their normative unit
/// (`samples`), and in that unit's differences (`difference_unit`), a spread
/// and a difference: a spread of gains in V/V is in 1, as like units
/// cancel, which a report records in its limit's unit, V/V where the limit
/// is, and one of temperatures in degC is in K.
pub fn sigma(samples: &[Quantity]) -> Result<Estimate, Refusal> {
    let (values, stated) = self::samples(samples, "sigma")?;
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
        ..made("sigma", &stated, None)?
    }))
}

/// The statistic `name` of samples in `stated`, of the ratio that
/// `decibels` says samples in dB are of, as the one definition of a
/// statistic's arithmetic says that it is (`arithmetic::of_samples`): its
/// unit, its flags, a spread, a difference or geometric, where its figures
/// stand on the samples' axis and, in dB or a level, its ratio; its figures
/// unset.
fn made(name: &str, stated: &str, decibels: Option<Decibels>) -> Result<Statistic, Refusal> {
    let typed = arithmetic::of_samples(name, stated, decibels)?.typed;
    Ok(Statistic {
        unit: typed.unit,
        spread: typed.operand.spread(),
        geometric: typed.operand.geometric(),
        difference: typed.difference,
        axis: crate::estimates::recorded_axis(typed.axis),
        decibels: crate::estimates::recorded_ratio(typed.decibels),
        ..Default::default()
    })
}

/// The mean of the population that `samples`, quantities, sample, with its
/// bounds from Student's t distribution of n - 1 degrees of freedom, the
/// mean plus or minus t s / sqrt(n). It is of their values in their
/// normative unit (`samples`), and in that unit.
pub fn mean(samples: &[Quantity]) -> Result<Estimate, Refusal> {
    let (values, stated) = self::samples(samples, "mean")?;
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
        ..made("mean", &stated, None)?
    }))
}

/// `value` in `unit`, as a refusal names a sample: "-0.002 A", "no number".
fn shown(value: f64, unit: &str) -> String {
    if value.is_nan() {
        return "no number".to_string();
    }
    let figure = ledare_literals::float(value);
    if unit.is_empty() || unit == "1" {
        figure
    } else {
        format!("{figure} {unit}")
    }
}

/// Why a sample of a geometric statistic, `statistic`, the one at
/// `position`, `value` in the statistic's unit, isn't one, if it isn't: a
/// linear sample that isn't positive and finite, whose logarithm is none,
/// and one in dB or a level that isn't finite, -inf, the level of none, too.
/// The refusal names it as it was `given`, in its own unit, as `-4.5 V/V`,
/// not in its normative unit, which may be a number's.
fn refused_sample(
    statistic: &str,
    position: usize,
    value: f64,
    given: &Quantity,
    logarithmic: bool,
) -> Option<Refusal> {
    let sample = format!(
        "{statistic}(...)'s sample {position} is {}",
        shown(
            given.value.unwrap_or(value),
            given.unit.as_deref().unwrap_or("")
        )
    );
    let why = if logarithmic {
        if value == f64::NEG_INFINITY {
            format!(
                "{sample}, which isn't finite: of samples in dB and levels {statistic}(...) takes \
                 finite ones alone, as -inf is the level of none"
            )
        } else if !value.is_finite() {
            format!(
                "{sample}, which isn't finite: of samples in dB and levels {statistic}(...) takes \
                 finite ones alone"
            )
        } else {
            return None;
        }
    } else if !value.is_finite() {
        format!(
            "{sample}, which isn't finite: of linear samples {statistic}(...) takes positive \
             finite ones alone"
        )
    } else if value == 0.0 {
        format!(
            "{sample}, which isn't positive: of linear samples {statistic}(...) takes positive \
             ones alone, as 0 has no logarithm"
        )
    } else if value < 0.0 {
        format!(
            "{sample}, which isn't positive: of linear samples {statistic}(...) takes positive \
             ones alone, as a negative value has no logarithm; write {statistic}(abs(...)) where \
             their magnitudes are meant"
        )
    } else {
        return None;
    };
    Some(Refusal::Value(why))
}

/// Samples of a geometric statistic, `statistic`, as their logarithms, and
/// their unit, and what they are, linear, in dB or levels, as the one
/// definition of a statistic's arithmetic says of their units for the
/// checker and the core (`arithmetic::samples_unit`): of linear samples, the
/// natural logarithms of their values in their normative unit; of samples
/// in dB or of levels, which are logarithms, their values in the first's
/// unit, as two levels against different references, `dBm` and `dBW`,
/// compose in the first's, the same quantities either way. Refused for a sample in a unit that a geometric statistic
/// takes none of (`bounds::statistic_unit`), samples of two kinds, a linear
/// sample and a level, or levels of two dimensions, and a sample that isn't
/// one (`refused_sample`), each naming the first such sample by its position;
/// for a sample that lacks its value or its unit or doesn't convert; and for
/// fewer than two, as `samples` refuses them.
fn logarithms(samples: &[Quantity], statistic: &str) -> Result<(Vec<f64>, String, Mode), Refusal> {
    let units: Vec<&str> = samples
        .iter()
        .map(|sample| sample.unit.as_deref().unwrap_or(""))
        .collect();
    for unit in &units {
        if quantity::check_unit(unit).is_ok() {
            bounds::statistic_unit(statistic, unit)
                .map_err(|refused| Refusal::Value(refused.to_string()))?;
        }
    }
    let level = |unit: &str| quantity::kind(unit).map(|kind| kind == "level");
    let Samples {
        unit: stated, mode, ..
    } = arithmetic::samples_unit(statistic, &units).map_err(Undefined::from)?;
    let logarithmic = mode != Mode::Linear;
    let mut logarithms = Vec::with_capacity(samples.len());
    for (position, (sample, unit)) in samples.iter().zip(&units).enumerate() {
        let of_kind = level(unit)? == logarithmic
            && (!logarithmic || bounds::converts_within_kind(unit, &stated)?);
        if !of_kind {
            let is = |logarithmic: bool| {
                if logarithmic {
                    "in dB or a level"
                } else {
                    "linear"
                }
            };
            return Err(Refusal::Value(format!(
                "{statistic}(...)'s sample {position} is {}, {}, where its first sample is in \
                 {}, {}: {statistic}(...) takes samples of one kind, of one dimension",
                shown(sample.value.unwrap_or(f64::NAN), unit),
                is(level(unit)?),
                units[0],
                is(logarithmic)
            )));
        }
        let value = quantity::value_in(sample, &stated)?;
        if let Some(refused) = refused_sample(statistic, position, value, sample, logarithmic) {
            return Err(refused);
        }
        logarithms.push(if logarithmic { value } else { value.ln() });
    }
    if logarithms.len() < 2 {
        return Err(Refusal::Value(format!(
            "a statistic of samples needs at least two values, got ({},)",
            logarithms.len()
        )));
    }
    Ok((logarithms, stated, mode))
}

/// `figure`, a logarithm of a geometric statistic of samples that are
/// `logarithmic`, as the statistic gives it: itself in dB or a level, its
/// exponential of linear samples.
fn delogged(figure: f64, logarithmic: bool) -> f64 {
    if logarithmic { figure } else { figure.exp() }
}

/// The deviation of a geometric statistic's samples' logarithms within
/// which they don't spread, in nepers: rounding leaves about 1e-16 of a
/// logarithm, and mismatch more than 1e-6 of one.
pub const UNSPREAD_LOGARITHMS: f64 = 1e-12;

/// The natural logarithm of a level's magnitude, `value` in `unit`, as
/// `dBm` or `dBV`, from its figure in dB: the logarithm of its reference in
/// its linear unit, 0 dBm's 1 mW, plus its figure at its linear unit's power
/// degree, `LN_10 / 10` nepers a dB of a power and half that of an
/// amplitude. No conversion to its linear unit, which a level far below its
/// reference underflows to 0, whose logarithm is none.
fn level_nepers(value: f64, unit: &str) -> Result<f64, Refusal> {
    let linear = quantity::normative(unit)?;
    let reference = quantity::convert(0.0, unit, &linear)?;
    let degree = quantity::power_degree(&linear)?.to_f64();
    Ok(reference.ln() + value * degree * std::f64::consts::LN_10 / 10.0)
}

/// Whether a geometric statistic, `statistic`, of `samples`, whose
/// logarithms are `logs` in `stated`, of samples that `mode` says are
/// linear, in dB or levels, and whose figures in its logarithms are `figures`, its estimate
/// and its bounds, is of samples that don't spread: their logarithms'
/// standard deviation about their mean is within `UNSPREAD_LOGARITHMS`, in
/// nepers, decided once of the samples, before any conversion or power, so
/// that it is the same of a factor near 1, of values near 0 dB and of levels
/// against any reference, and of the statistic to any power. Of linear
/// samples, their natural logarithms in their normative unit; of levels,
/// those of their magnitudes, each of its figure in its own unit
/// (`level_nepers`); of values in dB, their values at `LN_10 / 20` nepers a
/// dB, as of an amplitude; each set summed in its sorted order, so that the
/// samples' order, which chooses the unit that a mean of levels is in,
/// chooses nothing here. Refused where the deviation, or one of `figures`,
/// isn't a finite number, as of samples past the doubles' range: no number
/// is a pass, nor proof that the samples spread.
fn unspread(
    statistic: &str,
    samples: &[Quantity],
    logs: &[f64],
    mode: Mode,
    figures: [f64; 3],
) -> Result<bool, Refusal> {
    let mut nepers: Vec<f64> = match mode {
        Mode::Linear => logs.to_vec(),
        Mode::Level => samples
            .iter()
            .map(|sample| {
                let unit = sample.unit.as_deref().unwrap_or("");
                level_nepers(quantity::value_in(sample, unit)?, unit)
            })
            .collect::<Result<_, _>>()?,
        Mode::Decibels => logs
            .iter()
            .map(|decibels| decibels * std::f64::consts::LN_10 / 20.0)
            .collect(),
    };
    nepers.sort_by(f64::total_cmp);
    let deviation = deviation(&nepers);
    if !(deviation.is_finite() && figures.iter().all(|figure| figure.is_finite())) {
        return Err(Refusal::Value(format!(
            "{statistic}(...) of these samples is no number: their logarithms' deviation, mean \
             or bounds aren't finite, as of samples past the doubles' range, and a statistic \
             that is no number is refused, not held to its limit"
        )));
    }
    Ok(deviation <= UNSPREAD_LOGARITHMS)
}

/// The geometric mean of the population that `samples`, quantities,
/// sample: the mean of their logarithms, with its bounds from Student's t
/// distribution of n - 1 degrees of freedom, as `mean`'s of the logarithms,
/// exact where they are normally distributed (`logarithms`). Of linear
/// samples it is the exponential of their logarithms' mean, in their
/// normative unit, 2 V of 1 V and 4 V; of samples in dB or of levels, the
/// mean of their values, in the first's unit, and of the ratio that
/// `decibels` says samples in dB are of, as their typing says, a level's
/// its unit's (`arithmetic::of_samples`).
pub fn geometric_mean(
    samples: &[Quantity],
    decibels: Option<Decibels>,
) -> Result<Estimate, Refusal> {
    let statistic = bounds::GEOMETRIC_MEAN;
    let (logs, stated, mode) = logarithms(samples, statistic)?;
    let logarithmic = mode != Mode::Linear;
    let n = logs.len();
    let m = sum(&logs) / n as f64;
    let quantiles = quantiles_of(n, statistic)?;
    let half = quantiles.student_t * deviation(&logs) / (n as f64).sqrt();
    let unspread = unspread(statistic, samples, &logs, mode, [m, m - half, m + half])?;
    Ok(Estimate(Statistic {
        estimate: delogged(m, logarithmic),
        lower: delogged(m - half, logarithmic),
        upper: delogged(m + half, logarithmic),
        samples: count(n),
        confidence: CONFIDENCE,
        unspread,
        ..made(statistic, &stated, decibels)?
    }))
}

/// The geometric standard deviation of the population that `samples`,
/// quantities, sample: the standard deviation of their logarithms (ddof
/// 1), with its bounds from the chi-square distribution of n - 1 degrees
/// of freedom, as `sigma`'s of the logarithms (`logarithms`). A factor, a
/// spread by ratio: of linear samples the exponential of their logarithms'
/// deviation, a number of at least 1, in `1`; of samples in dB or of
/// levels, their values' deviation, in dB, which is their ratio, of the
/// ratio that `decibels` says samples in dB are of, of levels their unit's
/// (`arithmetic::of_samples`). Never in the samples' unit.
pub fn geometric_sigma(
    samples: &[Quantity],
    decibels: Option<Decibels>,
) -> Result<Estimate, Refusal> {
    let statistic = bounds::GEOMETRIC_SIGMA;
    let (logs, stated, mode) = logarithms(samples, statistic)?;
    let logarithmic = mode != Mode::Linear;
    let n = logs.len();
    let s = deviation(&logs);
    let quantiles = quantiles_of(n, statistic)?;
    let degrees = (n - 1) as f64;
    let made = made(statistic, &stated, decibels)?;
    let (lower, upper) = (
        s * (degrees / quantiles.chi_square_high).sqrt(),
        s * (degrees / quantiles.chi_square_low).sqrt(),
    );
    // A factor of linear samples keeps its logarithms, which a power
    // multiplies (`Estimate::raised`); one in dB is its own.
    let (log_estimate, log_lower, log_upper) = if logarithmic {
        (0.0, 0.0, 0.0)
    } else {
        (s, lower, upper)
    };
    Ok(Estimate(Statistic {
        estimate: delogged(s, logarithmic),
        lower: delogged(lower, logarithmic),
        upper: delogged(upper, logarithmic),
        samples: count(n),
        confidence: CONFIDENCE,
        unspread: unspread(statistic, samples, &logs, mode, [s, lower, upper])?,
        log_estimate,
        log_lower,
        log_upper,
        ..made
    }))
}

/// `n`, a number of samples that the table bounds, as `Statistic` counts.
fn count(n: usize) -> i32 {
    i32::try_from(n).expect("MOST_SAMPLES fits in an int32")
}

#[cfg(test)]
#[path = "statistics_tests.rs"]
mod tests;
