// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The order in which a value, or a measurement, is the one nearest failing
//! (decisions/specs.md, "A test holds several values to one limit by
//! stating it of every one of them (`every`), ..." and "A margin is the
//! signed distance from the value to the bound that applies, ..."): of
//! several values that an expectation holds to its limit, the one of least
//! margin; of a label's measurements, its worst, which a summary and a
//! merge record. Each order puts a figure that isn't a number before any,
//! an infinite one too, and keeps the first of those that tie, as Python's
//! `min` with spec.py's and reports.py's keys did.

use std::borrow::Borrow;

use measurement_rust_proto::ledare::Measurement;

/// Python's `min(a, b)` of two floats: `b` where it is less than `a`, else
/// `a`, so that of a NaN and a number it is the first, and of 0 and -0 the
/// first, where `f64::min` would give the number and either zero.
pub(crate) fn python_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// The index of the first of `items` before which `before` puts none,
/// as Python's `min` finds it, keeping the first of those that tie; None
/// of none.
pub fn first_least<T>(items: &[T], before: impl Fn(&T, &T) -> bool) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let mut least = 0;
    for (index, item) in items.iter().enumerate().skip(1) {
        if before(item, &items[least]) {
            least = index;
        }
    }
    Some(least)
}

/// Whether the margin `a` is nearer failing than `b`, strictly: a margin
/// that isn't a number is before any, -inf too, and ties with another;
/// else the less, 0 and -0 tying (spec.py's `(False, 0.0)` of NaN and
/// `(True, margin)` of any other, as tuples compare).
pub fn nearer_failing(a: f64, b: f64) -> bool {
    match (a.is_nan(), b.is_nan()) {
        (true, false) => true,
        (false, false) => a < b,
        _ => false,
    }
}

/// Whether measurements of one label are ranked by margin: where any of
/// them records no relative margin (`no_relative_margin`), as their
/// margins are in the label's one unit; else by relative margin.
pub fn by_margin<M: Borrow<Measurement>>(measurements: &[M]) -> bool {
    measurements.iter().any(|m| m.borrow().no_relative_margin)
}

/// Whether measurement `a` is worse than `b`, strictly, by their margins or
/// relative margins, `by_margin`: one whose figure isn't a number before
/// any, an infinite one too; then one that failed before any that passed,
/// though their figures tie, as a failing -0 and a passing +0 do; then the
/// less (reports.py's `(False, False, 0.0)` of NaN and `(True, passed,
/// figure)` of any other, as tuples compare).
fn worse(a: &Measurement, b: &Measurement, by_margin: bool) -> bool {
    let figure = |m: &Measurement| {
        if by_margin {
            m.margin
        } else {
            m.relative_margin
        }
    };
    let (x, y) = (figure(a), figure(b));
    match (x.is_nan(), y.is_nan()) {
        (true, false) => true,
        (false, false) if a.passed != b.passed => !a.passed,
        (false, false) => x < y,
        _ => false,
    }
}

/// The index of the worst of `measurements`, ranked by margin where
/// `by_margin`, else by relative margin (`worse`), the first of those that
/// tie; None of none. A merge picks the worst of its shards' worsts so,
/// each ranked alike.
pub fn least<M: Borrow<Measurement>>(measurements: &[M], by_margin: bool) -> Option<usize> {
    first_least(measurements, |a, b| {
        worse(a.borrow(), b.borrow(), by_margin)
    })
}

/// The index of the worst of `measurements`, of one label: the one of least
/// relative margin, or of least margin where any records none
/// (`by_margin`), as `least` ranks them; None of none.
pub fn worst<M: Borrow<Measurement>>(measurements: &[M]) -> Option<usize> {
    least(measurements, by_margin(measurements))
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
