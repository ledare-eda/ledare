// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation

//! CPython-compatible compensated summation of floats.
//!
//! `builtin_sum` is derived from CPython 3.12's Python/bltinmodule.c
//! (`builtin_sum_impl`), Copyright (c) 2001 Python Software Foundation; All
//! Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says.
//!
//! `fsum` is derived from CPython 3.12's Modules/mathmodule.c (`math_fsum`),
//! Copyright (c) 2001 Python Software Foundation; All Rights Reserved; under
//! the PSF License Agreement, as third_party/licenses/README.md says.

/// Python's `sum` of `values`, floats, from its start, the int 0, since
/// 3.12: the first added to 0, then each of the rest with Neumaier's
/// compensation, added at the end where it is finite and not 0 (CPython's
/// `builtin_sum_impl`), with an iterator of floats. Returns None for an empty iterator.
pub fn builtin_sum(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut values = values.into_iter();
    let mut total = 0.0 + values.next()?;
    let mut compensation = 0.0;
    for value in values {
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
    Some(total)
}

/// CPython's `math.fsum` of finite doubles: their exact sum, rounded once
/// to the nearest double, ties to even (Shewchuk's partials); None where a
/// partial overflows on the way, where CPython raised OverflowError, so
/// that the caller sums in integers.
pub fn fsum(values: &[f64]) -> Option<f64> {
    let mut partials: Vec<f64> = Vec::new();
    for &value in values {
        let mut x = value;
        let mut i = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            if !hi.is_finite() {
                return None;
            }
            let lo = y - (hi - x);
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        partials.truncate(i);
        // As CPython's: a partial of 0 is none.
        if x != 0.0 {
            partials.push(x);
        }
    }
    let mut n = partials.len();
    if n == 0 {
        return Some(0.0);
    }
    n -= 1;
    let mut hi = partials[n];
    let mut lo = 0.0;
    while n > 0 {
        let x = hi;
        n -= 1;
        let y = partials[n];
        hi = x + y;
        if !hi.is_finite() {
            return None;
        }
        let yr = hi - x;
        lo = y - yr;
        if lo != 0.0 {
            break;
        }
    }
    // Half-way between two doubles: to even, as the partials below say.
    if n > 0 && ((lo < 0.0 && partials[n - 1] < 0.0) || (lo > 0.0 && partials[n - 1] > 0.0)) {
        let y = lo * 2.0;
        let x = hi + y;
        let yr = x - hi;
        if y == yr && x.is_finite() {
            hi = x;
        }
    }
    Some(hi)
}
