// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A limit (`ledare.Limit`) made from its bounds, a value's margins at it,
//! and which of a statistic's bounds it checks (decisions/specs.md, "A
//! margin is the signed distance from the value to the bound that applies,
//! ..."), as spec.py computed them.

use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::{Limit, Range};

use crate::Error;
use crate::order;

/// A limit that `bound` bounds from below.
pub fn at_least(bound: f64) -> Limit {
    Limit {
        kind: Some(Kind::AtLeast(bound)),
        ..Default::default()
    }
}

/// A limit that `bound` bounds from above.
pub fn at_most(bound: f64) -> Limit {
    Limit {
        kind: Some(Kind::AtMost(bound)),
        ..Default::default()
    }
}

/// The range from `low` to `high`, both included; an error where it is
/// empty, `low` above `high`, or where either isn't a number.
pub fn between(low: f64, high: f64) -> Result<Limit, Error> {
    // As Python's `not low <= high`: a bound that isn't a number makes no
    // range either.
    if low > high || low.is_nan() || high.is_nan() {
        return Err(Error(format!(
            "empty range [{}, {}]",
            ledare_literals::float(low),
            ledare_literals::float(high)
        )));
    }
    Ok(Limit {
        kind: Some(Kind::Between(Box::new(Range {
            low,
            high,
            ..Default::default()
        }))),
        ..Default::default()
    })
}

/// The range from `low` to `high` of a band, as `between` makes it, but
/// refused where an edge comes out infinite, as of a target that is one or
/// a tolerance so wide that it overflows: a band that holds a value to
/// nothing on one side holds no tolerance.
fn band(low: f64, high: f64) -> Result<Limit, Error> {
    if low.is_infinite() || high.is_infinite() {
        return Err(Error(format!(
            "a band from {} to {} has an infinite edge",
            ledare_literals::float(low),
            ledare_literals::float(high)
        )));
    }
    between(low, high)
}

/// The band within `tolerance` of `target`, the target less to the target
/// plus it (`within(..., absolute = ...)`), and of a target in dB or a
/// level, its band by a factor in dB (`within(..., factor = ...)`), which
/// is the same arithmetic of its figures.
pub fn absolute(target: f64, tolerance: f64) -> Result<Limit, Error> {
    band(target - tolerance, target + tolerance)
}

/// The band within `fraction` of `target`'s magnitude, as 0.05 for ±5 %
/// (`within(..., relative = ...)`).
pub fn relative(target: f64, fraction: f64) -> Result<Limit, Error> {
    let tolerance = target.abs() * fraction;
    band(target - tolerance, target + tolerance)
}

/// The band from `target` over `factor` to `target` times it, of a linear
/// target (`within(..., factor = ...)`): about 100, a factor of 1.1 accepts
/// 90.91 to 110. Refused where its lower edge rounds to 0 about a positive
/// target, as about 1e-300 a factor of 1e100 would, which would accept a
/// value of none.
pub fn factor(target: f64, factor: f64) -> Result<Limit, Error> {
    let (low, high) = (target / factor, target * factor);
    if target > 0.0 && low == 0.0 && high.is_finite() {
        return Err(Error(format!(
            "a band from 0.0 to {} about a positive target has a lower edge of 0, as the target \
             over its factor underflows",
            ledare_literals::float(high)
        )));
    }
    band(low, high)
}

/// A value's margins at a limit: the signed distance from the value to the
/// bound that applies, positive on a pass, and that relative to the limit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Margins {
    /// The signed distance, in the limit's unit: the subtraction, signed
    /// zeros as it gives them, but 0 where the value and the bound are the
    /// same infinity.
    pub margin: f64,
    /// The margin over the limit's size: its bound's, a range's half width,
    /// or of a range with one infinite end its finite end's; where that is
    /// 0, over one of its dimension's normative unit (`margins_in`), so that
    /// a ranking of margins survives a change of prefix.
    pub relative: f64,
}

impl Margins {
    /// Whether the value meets the limit: a margin of 0 does, -0 too, and
    /// one that isn't a number doesn't.
    pub fn passed(&self) -> bool {
        self.margin >= 0.0
    }
}

/// How far `value` is above `bound`, their difference, signed zeros as
/// they are; 0 where both are the same infinity, as a gain of 0 is at a
/// bound of -inf dB, where the difference would be NaN.
fn above(value: f64, bound: f64) -> f64 {
    if value == bound && value.is_infinite() {
        return 0.0;
    }
    value - bound
}

/// `size`, or `one` where it is 0, as Python's `size or 1.0` gave it of a
/// limit in its dimension's normative unit: a size that isn't a number
/// stays one.
fn or_one(size: f64, one: f64) -> f64 {
    if size == 0.0 { one } else { size }
}

/// The bounds of a range, or of a limit whose kind is unset, which Python
/// read as the range from 0 to 0.
fn range(limit: &Limit) -> (f64, f64) {
    match &limit.kind {
        Some(Kind::Between(range)) => (range.low, range.high),
        _ => (0.0, 0.0),
    }
}

/// `value`'s margins at `limit`, of a limit in its dimension's normative
/// unit (`margins_in`).
pub fn margins(value: f64, limit: &Limit) -> Margins {
    margins_in(value, limit, 1.0)
}

/// `value`'s margins at `limit`, in a unit in which one of its dimension's
/// normative unit is `one`, 1000 in mV: a limit of no size, a bound of 0 or
/// a range of one value, is relative to that one, so that its relative
/// margin, and the label's worst that it ranks, are the same whatever the
/// prefix that its limit is written in (decisions/specs.md, "A margin is the
/// signed distance from the value to the bound that applies, ...").
pub fn margins_in(value: f64, limit: &Limit, one: f64) -> Margins {
    match limit.kind {
        Some(Kind::AtLeast(bound)) => {
            let margin = above(value, bound);
            Margins {
                margin,
                relative: margin / or_one(bound.abs(), one),
            }
        }
        Some(Kind::AtMost(bound)) => {
            let margin = above(bound, value);
            Margins {
                margin,
                relative: margin / or_one(bound.abs(), one),
            }
        }
        _ => {
            let (low, high) = range(limit);
            let margin = order::python_min(above(value, low), above(high, value));
            // A range with one infinite end is relative to its finite end,
            // as the one-sided limit that it is: half of an infinite width
            // would make every relative margin a zero, a failing one's -0
            // tying a passing +0.
            let size = if high.is_infinite() && !low.is_infinite() {
                low.abs()
            } else if low.is_infinite() && !high.is_infinite() {
                high.abs()
            } else {
                (high - low) / 2.0
            };
            Margins {
                margin,
                relative: margin / or_one(size, one),
            }
        }
    }
}

/// What a limit checks of a value: the value itself, or of a statistic of
/// Monte Carlo samples, which is checked by its confidence bound towards
/// the limit, its bounds below and above it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Figure {
    Value(f64),
    Bounds { lower: f64, upper: f64 },
}

/// The bound of a statistic, `lower` to `upper`, that `limit` is checked
/// against: the upper for an upper limit, the lower for a lower one, and of
/// a range the one whose margin is the least, as the margins score them,
/// with an infinite end or a bound that isn't a number: the lower where it
/// is strictly nearer failing, else the upper.
pub fn bound(lower: f64, upper: f64, limit: &Limit) -> f64 {
    if checks_lower(lower, upper, limit) {
        lower
    } else {
        upper
    }
}

/// Whether `limit` checks the lower bound of a statistic, `lower` to
/// `upper`, rather than its upper (`bound`).
pub fn checks_lower(lower: f64, upper: f64, limit: &Limit) -> bool {
    match limit.kind {
        Some(Kind::AtLeast(_)) => true,
        Some(Kind::AtMost(_)) => false,
        _ => {
            let below = margins(lower, limit).margin;
            let above = margins(upper, limit).margin;
            order::nearer_failing(below, above)
        }
    }
}

/// `limit` with each of its bounds mapped by `convert`, as into another
/// unit of its kind, which keeps their order, as every conversion increases
/// with its value; or `convert`'s error.
pub fn mapped<E>(limit: &Limit, convert: impl Fn(f64) -> Result<f64, E>) -> Result<Limit, E> {
    let kind = match &limit.kind {
        Some(Kind::AtLeast(bound)) => Some(Kind::AtLeast(convert(*bound)?)),
        Some(Kind::AtMost(bound)) => Some(Kind::AtMost(convert(*bound)?)),
        Some(Kind::Between(range)) => Some(Kind::Between(Box::new(Range {
            low: convert(range.low)?,
            high: convert(range.high)?,
            ..(**range).clone()
        }))),
        None => None,
    };
    Ok(Limit {
        kind,
        ..limit.clone()
    })
}

impl Figure {
    /// The figure that `limit` checks: the value, or the bound that it
    /// checks (`bound`).
    pub fn checked(self, limit: &Limit) -> f64 {
        match self {
            Figure::Value(value) => value,
            Figure::Bounds { lower, upper } => bound(lower, upper, limit),
        }
    }
}

/// What a limit makes of several figures, every one of which it holds: the
/// one nearest failing, by its index, the figure that it checks of it, and
/// that figure's margins.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Measured {
    pub index: usize,
    pub value: f64,
    pub margins: Margins,
}

/// Of `figures`, every one of which `limit` holds, in its dimension's
/// normative unit (`measure_in`), the one nearest failing
/// (`order::nearer_failing`): the one of least margin, a margin that isn't
/// a number before any, the first of those that tie; None of none.
pub fn measure(figures: &[Figure], limit: &Limit) -> Option<Measured> {
    measure_in(figures, limit, 1.0)
}

/// As `measure`, of a limit in a unit in which one of its dimension's
/// normative unit is `one` (`margins_in`).
pub fn measure_in(figures: &[Figure], limit: &Limit, one: f64) -> Option<Measured> {
    let found: Vec<f64> = figures
        .iter()
        .map(|figure| margins(figure.checked(limit), limit).margin)
        .collect();
    let index = order::first_least(&found, |a, b| order::nearer_failing(*a, *b))?;
    let value = figures[index].checked(limit);
    Some(Measured {
        index,
        value,
        margins: margins_in(value, limit, one),
    })
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
