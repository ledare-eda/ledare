// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The figures of a wire's or a cut's current over an activity's period
//! (figures.py's `over_periods`), and what a net carries over a period
//! (`period_carried`), as the Python found them (proposals/done/layout_in_rust.md,
//! step 16g): its time average's size; its average over the direction with
//! the higher peak; its larger direction's average; and its RMS, each exact
//! for a current linear between the transient's times. Its products and
//! sums are its own, in their own order, as the Python's BLAS's were in
//! its: a figure is within Decided 8's tolerance of the Python's
//! (decisions/signoff.md, "The tolerance that a port starts from").
//! Which way a current peaks higher is exact arithmetic's answer, as the
//! Python's was, whatever the products round to (`higher`): a correctly
//! rounded exact sum where the products' rounding leaves it open, and an
//! exact one, in integers, where the roundings tie.

use std::collections::HashMap;

use num_bigint::BigInt;

use crate::worst::Matrix;

/// How many rows' currents `integrated` finds together, each region's
/// currents read once for them all.
const LANES: usize = 4;

/// How many figures of a current each row has (figures.py's `FIGURES`).
pub const FIGURES: usize = 4;

/// Relative peak-separation margin for [`over_periods_checked`]: rows whose
/// positive and negative peaks are closer than this fraction of peak magnitude
/// fall back to the ungrouped solve when directional averages differ.
const GROUPED_PEAK_REL_MARGIN: f64 = 1e-5;
/// Scale-based peak-separation margin multiplied by `(row_scale * largest).max(part_l1)`
/// to catch cancellation rows whose peak is much smaller than individual terms.
const GROUPED_PEAK_SCALE_MARGIN: f64 = 1e-10;
/// Relative directional-average difference below which `up` and `down` are
/// treated as symmetric (when `GROUPED_SCALE_LIMIT_RATIO` also holds).
const GROUPED_DIRECTION_DIFF_REL: f64 = 1e-14;
/// Maximum ratio of `max(up, down)` to `bi_limit` treated as a dead stub
/// (when `GROUPED_SCALE_LIMIT_RATIO` also holds).
const GROUPED_DEAD_STUB_REL: f64 = 1e-12;
/// Maximum ratio of `GROUPED_PEAK_SCALE_MARGIN * scale` to `bi_limit` allowed
/// before disabling the dead-stub and symmetric-direction shortcuts so large
/// cancellation cannot mask a limit crossing.
const GROUPED_SCALE_LIMIT_RATIO: f64 = 1e-3;

/// Per-row parameters for certifying grouped bidirectional peak direction in
/// [`over_periods_checked`].
#[derive(Clone, Copy, Debug)]
pub struct PeakCert {
    /// Conservative upper bound on the row's `L1` response across original
    /// regions (`unit * here_count`).
    pub row_scale: f64,
    /// Bidirectional limit of this row (`> 0.0` when finite).
    pub bi_limit: f64,
}

/// Twice a dot product's relative error bound per term, the unit roundoff
/// (figures.py's `_ROUNDING`).
const ROUNDING: f64 = 2.0 * f64::EPSILON;

/// The bounds within which a product's rounding error is a double, of the
/// products and of the factors (figures.py's `_LEAST` and `_MOST`).
const LEAST: f64 = 9.332636185032189e-290; // 2^-960
const MOST: f64 = 3.3479101466775464e299; // 2^995

/// An activity's period: what enters each region, a row each, at each of
/// `times`, between which a current is linear.
#[derive(Clone, Copy, Debug)]
pub struct Period<'a> {
    pub w: Matrix<'a>,
    pub times: &'a [f64],
}

/// What `over_periods` did, for its tests: how many distinct periods it
/// integrated; how many samples within their rounding of nought it summed
/// exactly; and how many rows' peaks it compared from a correctly rounded
/// exact sum, and how many in integers.
#[derive(Debug, Default, PartialEq)]
pub struct Seen {
    pub periods: usize,
    pub accurate: usize,
    pub rounded: usize,
    pub exact: usize,
}

/// The least subnormal, 2^-1074: the most that a product of two doubles
/// loses where it underflows, beyond a relative bound.
const TINY: f64 = 5e-324;

/// NumPy's `maximum` and `minimum`: NaN where either is.
fn maximum(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn minimum(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// The weight of each of `times` in the integral, by the trapezoid rule,
/// of a function linear between them (figures.py's `_trapezoid`): each
/// half of the step after it, then half of the step before it.
pub fn trapezoid(times: &[f64]) -> Vec<f64> {
    let mut weights = vec![0.0; times.len()];
    let steps: Vec<f64> = times.windows(2).map(|t| t[1] - t[0]).collect();
    for (i, step) in steps.iter().enumerate() {
        weights[i] += step / 2.0;
    }
    for (i, step) in steps.iter().enumerate() {
        weights[i + 1] += step / 2.0;
    }
    weights
}

/// What a net carries over an activity's period, of what enters its
/// regions at each of `times` (`w`, a row each): its average over the
/// period of the larger of what enters and what leaves, and its most.
pub fn period_carried(times: &[f64], w: Matrix<'_>) -> (f64, f64) {
    let regions = w.rows;
    if regions == 0 {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for k in 0..regions {
                let v = w.values[k * w.columns + t];
                entering += if v > 0.0 { v } else { 0.0 };
                leaving += if v < 0.0 { v } else { 0.0 };
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// What a net carries over an activity's period, of what enters each group of
/// identically-fed regions at each of `times` (`w`, one row per group) weighted
/// by each group's region multiplicity (`multiplicities`).
///
/// Every region in a group carries the exact same signed current at every
/// sample, so weighting `v` by its multiplicity preserves every original
/// region's contribution into `entering` (`v > 0.0`) or `leaving` (`v < 0.0`)
/// without cancelling opposing regions.
pub fn period_carried_weighted(
    times: &[f64],
    w: Matrix<'_>,
    multiplicities: &[usize],
) -> (f64, f64) {
    assert_eq!(
        w.rows,
        multiplicities.len(),
        "multiplicities length must match waveform rows"
    );
    if w.rows == 0 || multiplicities.iter().all(|&m| m == 0) {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for (k, &mult) in multiplicities.iter().enumerate() {
                if mult == 0 {
                    continue;
                }
                let v = w.values[k * w.columns + t];
                if v > 0.0 {
                    entering += (mult as f64) * v;
                } else if v < 0.0 {
                    leaving += (mult as f64) * v;
                }
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// Exact-order equivalent of [`period_carried`] over a compact grouped waveform
/// matrix (`w`, one row per group), iterating `group_of_index` in the original
/// region order so floating-point summation order matches `period_carried`
/// bit-for-bit without materializing repeated rows.
pub fn period_carried_indexed(
    times: &[f64],
    w: Matrix<'_>,
    group_of_index: &[usize],
) -> (f64, f64) {
    if group_of_index.is_empty() {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for &g in group_of_index {
                let v = w.values[g * w.columns + t];
                entering += if v > 0.0 { v } else { 0.0 };
                leaving += if v < 0.0 { v } else { 0.0 };
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// `over_periods`, its tests' record of what it did apart (`Seen`).
pub fn over_periods(response: Matrix<'_>, periods: &[Period<'_>]) -> Vec<Vec<f64>> {
    over_periods_seen(response, periods, &mut Seen::default())
}

/// As [`over_periods`], also certifying grouped peak direction for each row
/// whose `peak_certs[row]` is `Some(cert)` and setting `uncertain[row]` to
/// `true` whenever any period has non-finite peaks, extreme cancellation
/// relative to `cert.bi_limit`, or distinct directional averages whose positive
/// and negative peaks are not separated beyond solver/readout rounding.
pub fn over_periods_checked(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    peak_certs: &[Option<PeakCert>],
    uncertain: &mut [bool],
) -> Vec<Vec<f64>> {
    assert_eq!(peak_certs.len(), response.rows);
    assert_eq!(uncertain.len(), response.rows);
    over_periods_core(
        response,
        periods,
        &mut Seen::default(),
        Some((peak_certs, uncertain)),
    )
}

/// The `FIGURES` of the current through each cross-section or cut,
/// `response` a row each of its current in its unit for an
/// ampere into each region, a column each, over each of `periods`, a row each of four in
/// each period's array, in the given order (figures.py's `over_periods`).
/// Exactly equal periods are integrated once. Each row's current is
/// sampled at each time and integrated step by step, a sample within its
/// rounding of nought summed exactly first, so that a row whose regions'
/// currents cancel carries nothing.
pub fn over_periods_seen(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    seen: &mut Seen,
) -> Vec<Vec<f64>> {
    over_periods_core(response, periods, seen, None)
}

fn over_periods_core(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    seen: &mut Seen,
    certify: Option<(&[Option<PeakCert>], &mut [bool])>,
) -> Vec<Vec<f64>> {
    if periods.is_empty() {
        return Vec::new();
    }
    if response.rows == 0 {
        return periods.iter().map(|_| Vec::new()).collect();
    }
    if periods.len() == 1 {
        return integrated(response, periods, seen, certify);
    }
    // The first of each exactly equal period, and each period's first.
    let mut first: HashMap<(usize, Vec<u64>, Vec<u64>), usize> = HashMap::new();
    let mut distinct: Vec<Period<'_>> = Vec::new();
    let mut inverse = Vec::with_capacity(periods.len());
    for period in periods {
        let key = (
            period.w.columns,
            period.w.values.iter().map(|v| v.to_bits()).collect(),
            period.times.iter().map(|v| v.to_bits()).collect(),
        );
        let at = *first.entry(key).or_insert_with(|| {
            distinct.push(*period);
            distinct.len() - 1
        });
        inverse.push(at);
    }
    let found = integrated(response, &distinct, seen, certify);
    inverse.into_iter().map(|k| found[k].clone()).collect()
}

fn is_grouped_peak_uncertain(
    top: f64,
    bottom: f64,
    up: f64,
    down: f64,
    cert: PeakCert,
    part_l1: f64,
    largest: f64,
) -> bool {
    if !top.is_finite()
        || !bottom.is_finite()
        || !up.is_finite()
        || !down.is_finite()
        || !cert.row_scale.is_finite()
        || !part_l1.is_finite()
        || !largest.is_finite()
    {
        return true;
    }
    let scale = (cert.row_scale * largest).max(part_l1);
    if !scale.is_finite() {
        return true;
    }
    let peak = maximum(top, -bottom);
    let margin = GROUPED_PEAK_REL_MARGIN * peak + GROUPED_PEAK_SCALE_MARGIN * scale;
    if !margin.is_finite() {
        return true;
    }
    // Only allow symmetric-direction or dead-stub shortcuts when the scale
    // rounding margin itself is tiny compared to the row's bidirectional limit;
    // large-scale cancellation must not mask an `up` vs `down` limit crossing.
    let scale_small_vs_limit = cert.bi_limit.is_finite()
        && cert.bi_limit > 0.0
        && GROUPED_PEAK_SCALE_MARGIN * scale <= GROUPED_SCALE_LIMIT_RATIO * cert.bi_limit;
    if scale_small_vs_limit {
        let dir_max = maximum(up, down);
        if dir_max <= GROUPED_DEAD_STUB_REL * cert.bi_limit
            || (up - down).abs() <= GROUPED_DIRECTION_DIFF_REL * dir_max
        {
            return false;
        }
    }
    (top + bottom).abs() <= margin
}

/// The figures of each distinct period (figures.py's `_integrated`), each
/// of a row's sampled currents: its time average, its size less what the
/// trapezoid rule overstates where it changes sign, and its square, each
/// integrated step by step as linear between times.
fn integrated(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    seen: &mut Seen,
    mut certify: Option<(&[Option<PeakCert>], &mut [bool])>,
) -> Vec<Vec<f64>> {
    let (rows, regions) = (response.rows, response.columns);
    let row_of = |r: usize| &response.values[r * regions..(r + 1) * regions];
    let mut found = Vec::with_capacity(periods.len());
    for period in periods {
        seen.periods += 1;
        let times = period.times.len();
        let duration = period.times[times - 1] - period.times[0];
        // Each step's share of the period, so that no figure overflows or
        // underflows where its average doesn't, and each time's: half of
        // each step's either side, as `trapezoid`.
        let steps: Vec<f64> = (period.times.windows(2))
            .map(|t| (t[1] - t[0]) / duration)
            .collect();
        let mut weights = vec![0.0; times];
        for (i, step) in steps.iter().enumerate() {
            weights[i] += step / 2.0;
        }
        for (i, step) in steps.iter().enumerate() {
            weights[i + 1] += step / 2.0;
        }
        // A third of each step: the square of a current linear over it
        // integrates to (a^2 + ab + b^2) of it.
        let thirds: Vec<f64> = steps.iter().map(|step| step / 3.0).collect();
        let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];
        let largest = period.w.values.iter().map(|v| v.abs()).fold(
            if period.w.values.is_empty() {
                0.0
            } else {
                f64::NEG_INFINITY
            },
            maximum,
        );
        // Each region's largest current's size, NaN where any is.
        let largest_of: Vec<f64> = (0..regions)
            .map(|region| w_row(region).iter().map(|v| v.abs()).fold(0.0, maximum))
            .collect();
        let mut figures = Vec::with_capacity(rows * FIGURES);
        // Whether each region's currents are finite, so that a coefficient
        // of 0 adds nothing to its terms, and its row is skipped.
        let finite: Vec<bool> = (0..regions)
            .map(|region| w_row(region).iter().all(|v| v.is_finite()))
            .collect();
        // The currents of `LANES` rows at a time, each region's read once
        // for them all, each row's in its own order of regions.
        let mut currents = vec![vec![0.0; times]; LANES];
        for first in (0..rows).step_by(LANES) {
            let lanes = LANES.min(rows - first);
            let coefficients: Vec<[f64; LANES]> = (0..regions)
                .map(|region| {
                    let mut lane_of = [0.0; LANES];
                    for (lane, c) in lane_of.iter_mut().enumerate().take(lanes) {
                        *c = row_of(first + lane)[region];
                    }
                    lane_of
                })
                .collect();
            // The regions that add to any of the rows: a coefficient of 0
            // of finite currents adds nothing.
            let adding: Vec<usize> = (0..regions)
                .filter(|&region| !finite[region] || coefficients[region].iter().any(|&c| c != 0.0))
                .collect();
            tile(
                &mut currents,
                lanes,
                &adding,
                &coefficients,
                period.w.values,
                times,
            );
            for (lane, current) in currents.iter_mut().take(lanes).enumerate() {
                let part = row_of(first + lane);
                let summed = accurate(part, &w_row, current, &largest_of, seen);
                let Sums {
                    mean,
                    up,
                    down,
                    rms,
                    top,
                    bottom,
                } = sums(current, &weights, &steps, &thirds);
                let higher = if summed {
                    rounded_higher(part, &w_row, current, seen)
                } else {
                    higher(part, &w_row, current, (top, bottom), largest, seen)
                };
                if let Some((peak_certs, uncertain)) = certify.as_mut()
                    && let Some(cert) = peak_certs[first + lane]
                {
                    let part_l1: f64 = part.iter().zip(&largest_of).map(|(c, w)| c.abs() * w).sum();
                    if is_grouped_peak_uncertain(top, bottom, up, down, cert, part_l1, largest) {
                        uncertain[first + lane] = true;
                    }
                }
                figures.extend([
                    mean.abs(),
                    if higher { up } else { down },
                    maximum(up, down),
                    rms,
                ]);
            }
        }
        found.push(figures);
    }
    found
}

/// A dot product's error bound at each time of the terms of `part`'s
/// coefficients and each region's currents (`w_row`), of `times` times:
/// `rounding` times their sizes' sum, and the least subnormal for each term
/// that isn't nought, which a product loses where it underflows; nought
/// only where every term is, whose sum is exact. Each region's currents
/// read in turn.
fn bounds<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    times: usize,
    rounding: f64,
) -> Vec<f64> {
    let mut sizes = vec![0.0; times];
    let mut terms = vec![0u32; times];
    for (region, &c) in part.iter().enumerate() {
        if c == 0.0 {
            continue;
        }
        for ((size, count), &v) in sizes.iter_mut().zip(terms.iter_mut()).zip(w_row(region)) {
            if v != 0.0 {
                *size += c.abs() * v.abs();
                *count += 1;
            }
        }
    }
    (sizes.into_iter().zip(terms))
        .map(|(size, count)| {
            if count == 0 {
                0.0
            } else {
                rounding * size + f64::from(count) * TINY
            }
        })
        .collect()
}

/// A row's sampled currents, where every one is within its rounding of
/// nought (`largest`, each region's largest current's size, bounding its
/// terms), each summed exactly and rounded once: so that a row whose
/// regions' currents cancel is nought where exact arithmetic says so, and
/// its figures nought, and another row's are as computed. Whether it
/// summed them.
fn accurate<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &mut [f64],
    largest: &[f64],
    seen: &mut Seen,
) -> bool {
    let rounding = ROUNDING * (part.len() + 1) as f64;
    let terms = part.iter().filter(|&&c| c != 0.0).count();
    let loose = rounding
        * part
            .iter()
            .zip(largest)
            .map(|(c, w)| c.abs() * w)
            .sum::<f64>()
        + terms as f64 * TINY;
    // A sample past the bound, or not a number, leaves the row as computed.
    if !loose.is_finite() || current.iter().any(|c| c.is_nan() || c.abs() > loose) {
        return false;
    }
    let error = bounds(part, w_row, current.len(), rounding);
    let mut addends = Vec::new();
    for (t, sample) in current.iter_mut().enumerate() {
        if error[t] == 0.0 {
            continue;
        }
        *sample = match rounded_at(part, w_row, t, &mut addends) {
            Some(found) => found,
            None => exactly_rounded(part, w_row, t),
        };
        seen.accurate += 1;
    }
    true
}

/// Whether a row's current, each of its samples its exact value rounded
/// once (`accurate`), peaks at least as high one way as the other: as its
/// roundings compare, but where the most and the least round alike and
/// aren't nought, in integers (`exactly_higher`'s end).
fn rounded_higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    seen: &mut Seen,
) -> bool {
    let top = current.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bottom = current.iter().copied().fold(f64::INFINITY, f64::min);
    if top != -bottom || top == 0.0 {
        return top >= -bottom;
    }
    seen.exact += 1;
    let error = vec![1.0; current.len()];
    let tied_most: Vec<usize> = (0..current.len()).filter(|&t| current[t] == top).collect();
    let tied_least: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] == bottom)
        .collect();
    exact(part, w_row, current, &error, &tied_most, true)
        >= -exact(part, w_row, current, &error, &tied_least, false)
}

/// The exact current at time `t`, rounded once to the nearest double: by
/// Dekker's products and `fsum` where they are exact, else in integers.
fn exactly_rounded<'a>(part: &[f64], w_row: &dyn Fn(usize) -> &'a [f64], t: usize) -> f64 {
    if let Some(found) = rounded_at(part, w_row, t, &mut Vec::new()) {
        return found;
    }
    let sum: BigInt = (part.iter().enumerate())
        .filter(|(_, c)| **c != 0.0)
        .map(|(region, &c)| product(c, w_row(region)[t]))
        .sum();
    round_scaled(&sum)
}

/// The exact sum of the products of `pairs`, each two finite doubles,
/// rounded once to the nearest double, ties to even, infinite past the
/// largest: in integers, as `exactly_rounded` sums what `fsum` can't; for
/// the poly checks' feeds (poly.rs's `exactly`).
pub fn exact_dot(pairs: &[(f64, f64)]) -> f64 {
    let sum: BigInt = (pairs.iter())
        .filter(|(a, b)| *a != 0.0 && *b != 0.0)
        .map(|&(a, b)| product(a, b))
        .sum();
    round_scaled(&sum)
}

/// `value` times 2^-SCALE, rounded once to the nearest double, ties to
/// even, infinite past the largest.
fn round_scaled(value: &BigInt) -> f64 {
    use num_bigint::Sign;
    let (sign, magnitude) = (value.sign(), value.magnitude());
    if sign == Sign::NoSign {
        return 0.0;
    }
    let bits = magnitude.bits() as i64;
    // The value's binary exponent, of its leading bit.
    let exponent = bits - 1 - SCALE;
    let negative = sign == Sign::Minus;
    if exponent >= 1024 {
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    // The bit of the result's last place: 53 bits below a normal's lead,
    // the least subnormal's below that.
    let last = (exponent - 52).max(-1074);
    let shift = (last + SCALE) as u64;
    let mut kept = magnitude >> shift;
    let lost = magnitude - (&kept << shift);
    if shift > 0 {
        let half = num_bigint::BigUint::from(1u8) << (shift - 1);
        let odd = kept.bit(0);
        if lost > half || (lost == half && odd) {
            kept += 1u8;
        }
    }
    let mantissa: u64 = kept.try_into().unwrap_or(u64::MAX);
    let found = ldexp(mantissa as f64, last);
    if negative { -found } else { found }
}

/// `x` times 2^`k`, exactly where the result is a double.
fn ldexp(x: f64, k: i64) -> f64 {
    let mut found = x;
    let mut k = k;
    while k > 0 {
        let step = k.min(1000);
        found *= 2f64.powi(step as i32);
        k -= step;
    }
    while k < 0 {
        let step = (-k).min(1000);
        found *= 2f64.powi(-step as i32);
        k += step;
    }
    found
}

/// How many times' currents `tile` holds at once for each row.
const WIDTH: usize = 8;

/// The currents of `lanes` rows at each of `times`, into `currents`: each
/// the sum, in the order of `adding`, the regions that add to any, of its
/// coefficient times the region's current, a row of `times` of `w`, each
/// product rounded and then added, so that every processor gives its bits (a fused multiply-add
/// would round once where another processor rounds twice). A tile of
/// `LANES` rows and `WIDTH` times is summed at once, each region's
/// currents read once for every row of it; compiled for AVX2 too, four
/// doubles a step, where the processor has it, the same operations.
fn tile(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the feature that `tile_avx2` is
        // compiled for, as just detected.
        unsafe { tile_avx2(currents, lanes, adding, coefficients, w, times) };
        return;
    }
    tile_of(currents, lanes, adding, coefficients, w, times);
}

/// `tile`, compiled for AVX2: the same products and sums, four at a step.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn tile_avx2(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    tile_of(currents, lanes, adding, coefficients, w, times);
}

/// `tile`'s sums, each product rounded and then added.
#[inline(always)]
fn tile_of(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    let mut start = 0;
    while start + WIDTH <= times {
        let mut sums = [[0.0f64; WIDTH]; LANES];
        for &region in adding {
            let at = region * times + start;
            let values: &[f64; WIDTH] = w[at..at + WIDTH].try_into().expect("a tile's width");
            let c = &coefficients[region];
            for lane in 0..LANES {
                for t in 0..WIDTH {
                    sums[lane][t] += c[lane] * values[t];
                }
            }
        }
        for (lane, row) in sums.iter().enumerate().take(lanes) {
            currents[lane][start..start + WIDTH].copy_from_slice(row);
        }
        start += WIDTH;
    }
    // The last times, fewer than a tile's.
    for (lane, current) in currents.iter_mut().enumerate().take(lanes) {
        for (t, slot) in current.iter_mut().enumerate().take(times).skip(start) {
            let mut sum = 0.0f64;
            for &region in adding {
                sum += coefficients[region][lane] * w[region * times + t];
            }
            *slot = sum;
        }
    }
}

/// A row's sums over its period, of its sampled currents, each step's
/// weight its share of the period: its average; its averages in each
/// direction, `up` and `down`, of its size by the trapezoid rule less what
/// it overstates where the current changes sign within a step
/// (figures.py's `_crossings`); its RMS, as linear between times; and its
/// most and its least, NumPy's `max` and `min`, NaN where any is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sums {
    mean: f64,
    up: f64,
    down: f64,
    rms: f64,
    top: f64,
    bottom: f64,
}

/// A power of two that brings `largest`, a row's largest current's size,
/// to between 1 and 2, as near as a double's exponents allow, and its
/// inverse: the samples scaled by it square and sum without overflowing
/// or underflowing where the figures don't, exactly as unscaled where
/// neither would. 1 where `largest` is 0 or isn't finite.
fn scale(largest: f64) -> (f64, f64) {
    if largest == 0.0 || !largest.is_finite() {
        return (1.0, 1.0);
    }
    let exponent = ((largest.to_bits() >> 52) as i64 - 1023).clamp(-1022, 1022);
    let power = |e: i64| f64::from_bits(((1023 + e) as u64) << 52);
    (power(-exponent), power(exponent))
}

/// How many running sums `sums` keeps of each, every `LANES`th sample
/// each, joined as ((0 + 1) + (2 + 3)): the same order on every processor.
const RUNNING: usize = 4;

/// A row's `Sums`, of its weights and its steps each a share of the
/// period, and their thirds: a pass over its samples for its peaks, then
/// one over its samples and one over its steps scaled by `scale`, each of
/// `RUNNING` running sums; compiled for AVX2 too where the processor has it, the same operations.
fn sums(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the feature that `sums_avx2` is
        // compiled for, as just detected.
        return unsafe { sums_avx2(current, weights, steps, thirds) };
    }
    sums_of(current, weights, steps, thirds)
}

/// `sums`, compiled for AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn sums_avx2(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    sums_of(current, weights, steps, thirds)
}

#[inline(always)]
fn sums_of(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    let joined = |v: [f64; RUNNING]| (v[0] + v[1]) + (v[2] + v[3]);
    let (mut top, mut bottom) = ([f64::NEG_INFINITY; RUNNING], [f64::INFINITY; RUNNING]);
    let mut nan = [false; RUNNING];
    for (t, &c) in current.iter().enumerate() {
        let k = t % RUNNING;
        top[k] = if c > top[k] { c } else { top[k] };
        bottom[k] = if c < bottom[k] { c } else { bottom[k] };
        nan[k] |= c.is_nan();
    }
    let (top, bottom) = if nan.iter().any(|&n| n) {
        (f64::NAN, f64::NAN)
    } else {
        (
            top.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            bottom.iter().copied().fold(f64::INFINITY, f64::min),
        )
    };
    let (shrink, grow) = scale(maximum(top, -bottom));
    let (mut size, mut mean, mut squares, mut over) = (
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
    );
    let sample =
        |k: usize, c: f64, w: f64, size: &mut [f64; RUNNING], mean: &mut [f64; RUNNING]| {
            let c = c * shrink;
            size[k] += c.abs() * w;
            mean[k] += c * w;
        };
    let (whole, rest) = (current.len() / RUNNING * RUNNING, current.len() % RUNNING);
    for (c, w) in current[..whole]
        .chunks_exact(RUNNING)
        .zip(weights.chunks_exact(RUNNING))
    {
        for k in 0..RUNNING {
            sample(k, c[k], w[k], &mut size, &mut mean);
        }
    }
    for k in 0..rest {
        sample(
            k,
            current[whole + k],
            weights[whole + k],
            &mut size,
            &mut mean,
        );
    }
    // Each step's square's integral, and what the trapezoid rule overstates
    // of its size where the current changes sign within it.
    let step = |k: usize,
                a: f64,
                b: f64,
                step: f64,
                third: f64,
                squares: &mut [f64; RUNNING],
                over: &mut [f64; RUNNING]| {
        let (a, b) = (a * shrink, b * shrink);
        squares[k] += (a * a + a * b + b * b) * third;
        let across = -(a * b);
        let crossing = across / (a.abs() + b.abs()) * step;
        over[k] += if across > 0.0 { crossing } else { 0.0 };
    };
    let pairs = steps.len();
    let (whole, rest) = (pairs / RUNNING * RUNNING, pairs % RUNNING);
    for s in (0..whole).step_by(RUNNING) {
        for k in 0..RUNNING {
            step(
                k,
                current[s + k],
                current[s + k + 1],
                steps[s + k],
                thirds[s + k],
                &mut squares,
                &mut over,
            );
        }
    }
    for k in 0..rest {
        let s = whole + k;
        step(
            k,
            current[s],
            current[s + 1],
            steps[s],
            thirds[s],
            &mut squares,
            &mut over,
        );
    }
    let (size, scaled) = (joined(size) - joined(over), joined(mean));
    Sums {
        mean: scaled * grow,
        up: maximum((size + scaled) / 2.0, 0.0) * grow,
        down: maximum((size - scaled) / 2.0, 0.0) * grow,
        rms: maximum(joined(squares), 0.0).sqrt() * grow,
        top,
        bottom,
    }
}

/// Whether a row's current, `part`'s coefficients of each region's
/// currents (`w_row`), computed as `current`, peaks at least as high one
/// way as the other, as exact arithmetic decides it (figures.py's
/// `_higher`): as computed where its peaks are apart by more than their
/// rounding's bounds, a cheap bound of every term at the period's
/// `largest` entering current first; else held to its terms' own bound at
/// each time; and compared exactly only where that leaves it open.
fn higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    (top, bottom): (f64, f64),
    largest: f64,
    seen: &mut Seen,
) -> bool {
    let computed = top >= -bottom;
    let rounding = ROUNDING * (part.len() + 1) as f64;
    let terms = part.iter().filter(|&&c| c != 0.0).count();
    let loose =
        rounding * part.iter().map(|p| p.abs()).sum::<f64>() * largest + terms as f64 * TINY;
    let near = top.is_finite()
        && bottom.is_finite()
        && loose.is_finite()
        && (top + bottom).abs() <= 2.0 * loose;
    if !near {
        return computed;
    }
    // Each time's bound, nought only where every term is: a product that
    // underflows loses up to the least subnormal, beyond a relative bound.
    let error = bounds(part, w_row, current.len(), rounding);
    let least_most = (current.iter().zip(&error))
        .map(|(c, e)| c - e)
        .fold(f64::NEG_INFINITY, maximum);
    let most_least = (current.iter().zip(&error))
        .map(|(c, e)| c + e)
        .fold(f64::INFINITY, minimum);
    let lowest = least_most
        + (current.iter().zip(&error))
            .map(|(c, e)| c - e)
            .fold(f64::INFINITY, minimum);
    let highest = (current.iter().zip(&error))
        .map(|(c, e)| c + e)
        .fold(f64::NEG_INFINITY, maximum)
        + most_least;
    if lowest > 0.0 || highest < 0.0 {
        return lowest > 0.0;
    }
    if error.iter().all(|&e| e == 0.0) {
        return computed;
    }
    exactly_higher(part, w_row, current, &error, least_most, most_least, seen)
}

/// Whether the exact current peaks at least as high one way as the other,
/// from its values at the times where it can peak (figures.py's
/// `_exactly_higher`): a value of no error as it is, any other summed
/// exactly, first rounded once (`rounded`), and in integers where the
/// roundings of the most and the least tie and aren't 0 (`exact`).
fn exactly_higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    error: &[f64],
    least_most: f64,
    most_least: f64,
    seen: &mut Seen,
) -> bool {
    let most_times: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] + error[t] >= least_most)
        .collect();
    let least_times: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] - error[t] <= most_least)
        .collect();
    let mut union: Vec<usize> = most_times.iter().chain(&least_times).copied().collect();
    union.sort_unstable();
    union.dedup();
    let exact_at =
        |times: &[usize], largest: bool| exact(part, w_row, current, error, times, largest);
    let Some(rounded) = rounded(part, w_row, &union, current.len()) else {
        seen.exact += 1;
        let (most, least) = (exact_at(&most_times, true), exact_at(&least_times, false));
        return most >= -least;
    };
    seen.rounded += 1;
    let exactly = |t: usize| {
        if error[t] == 0.0 {
            current[t]
        } else {
            rounded[t]
        }
    };
    let top = most_times
        .iter()
        .map(|&t| exactly(t))
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = least_times
        .iter()
        .map(|&t| exactly(t))
        .fold(f64::INFINITY, f64::min);
    // A rounding of an exact sum of doubles is 0 only where the sum is.
    if top != -bottom || top == 0.0 {
        return top >= -bottom;
    }
    seen.exact += 1;
    let tied_most: Vec<usize> = most_times
        .iter()
        .copied()
        .filter(|&t| exactly(t) == top)
        .collect();
    let tied_least: Vec<usize> = least_times
        .iter()
        .copied()
        .filter(|&t| exactly(t) == bottom)
        .collect();
    exact_at(&tied_most, true) >= -exact_at(&tied_least, false)
}

/// The exponent below which every double, and every product of two, is a
/// whole number of 2^-SCALE.
const SCALE: i64 = 2200;

/// `value`, a finite double, times 2^SCALE, a whole number.
fn scaled(value: f64) -> BigInt {
    let (mantissa, exponent) = parts(value);
    BigInt::from(mantissa) << ((exponent + SCALE) as usize)
}

/// A finite double's integer mantissa and exponent: `value` is mantissa
/// times 2^exponent, the exponent at least -1074.
fn parts(value: f64) -> (i64, i64) {
    let bits = value.to_bits();
    let sign = if bits >> 63 == 1 { -1 } else { 1 };
    let biased = ((bits >> 52) & 0x7ff) as i64;
    let fraction = (bits & ((1u64 << 52) - 1)) as i64;
    if biased == 0 {
        (sign * fraction, -1074)
    } else {
        (sign * (fraction | (1i64 << 52)), biased - 1075)
    }
}

/// The exact product of two finite doubles, times 2^SCALE.
fn product(a: f64, b: f64) -> BigInt {
    let ((ma, ea), (mb, eb)) = (parts(a), parts(b));
    BigInt::from(i128::from(ma) * i128::from(mb)) << ((ea + eb + SCALE) as usize)
}

/// The most, or the least, of the exact current at `times`, times 2^SCALE:
/// a value of no error as it is, any other summed exactly (figures.py's
/// `_exact`, its `Fraction`s whole numbers here).
fn exact<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    error: &[f64],
    times: &[usize],
    largest: bool,
) -> BigInt {
    let mut values: Vec<BigInt> = (times.iter())
        .filter(|&&t| error[t] != 0.0)
        .map(|&t| {
            (part.iter().enumerate())
                .filter(|(_, c)| **c != 0.0)
                .map(|(region, &c)| product(c, w_row(region)[t]))
                .sum()
        })
        .collect();
    let known = (times.iter())
        .filter(|&&t| error[t] == 0.0)
        .map(|&t| current[t]);
    let known = if largest {
        known.fold(None, |m: Option<f64>, v| {
            Some(m.map_or(v, |m| maximum(m, v)))
        })
    } else {
        known.fold(None, |m: Option<f64>, v| {
            Some(m.map_or(v, |m| minimum(m, v)))
        })
    };
    if let Some(value) = known {
        values.push(scaled(value));
    }
    let chosen = if largest {
        values.into_iter().max()
    } else {
        values.into_iter().min()
    };
    chosen.unwrap_or_default()
}

/// The exact current at each of `times`, rounded once to the nearest
/// double, NaN at the others (figures.py's `_rounded`): each product's
/// exact value a double and its error, whose sum `fsum` rounds correctly.
/// None where a product or a factor is beyond the bounds of that
/// exactness, or isn't finite.
fn rounded<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    times: &[usize],
    count: usize,
) -> Option<Vec<f64>> {
    let mut found = vec![f64::NAN; count];
    let mut addends = Vec::new();
    for &t in times {
        found[t] = rounded_at(part, w_row, t, &mut addends)?;
    }
    Some(found)
}

/// The exact current at time `t`, rounded once (`rounded`), its terms'
/// products and errors gathered in `addends`; None where one is beyond the
/// bounds of that exactness or isn't finite, or their sum overflows.
fn rounded_at<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    t: usize,
    addends: &mut Vec<f64>,
) -> Option<f64> {
    addends.clear();
    for (k, &a) in part.iter().enumerate() {
        if a == 0.0 {
            continue;
        }
        let b = w_row(k)[t];
        let p = a * b;
        if (p != 0.0 && p.abs() < LEAST)
            || a.abs() > MOST
            || b.abs() > MOST
            || (b != 0.0 && p == 0.0)
            || !p.is_finite()
        {
            return None;
        }
        addends.push(p);
        addends.push(a.mul_add(b, -p));
    }
    fsum(addends)
}

pub use cpython_math::fsum;

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
