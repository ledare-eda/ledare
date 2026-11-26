//! Python's arithmetic and words as matching_measures.py computed and wrote
//! its figures, for the crate's rules: its ints and floats compared exactly
//! (`Num`), its `sum` of floats, a float squared by the C library, a value
//! to three digits (matching_rules.py's `three_digits`) and a list in words
//! (`in_words`).
//!
//! `builtin_sum` is derived from CPython 3.12's Python/bltinmodule.c
//! (`builtin_sum_impl`), Copyright (c) 2001 Python Software Foundation; All
//! Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says.

use std::cmp::Ordering;

use num_bigint::BigUint;

/// A figure as matching_measures.py held it: an int, exact, or a float.
/// Its ints are differences and sums of edges, of 64 bits each, within
/// 128 bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    Int(i128),
    Float(f64),
}

impl Num {
    /// Python's `float()` of it: an int to the nearest float, ties to the
    /// even, as Rust's conversion rounds.
    pub fn float(self) -> f64 {
        match self {
            Num::Int(n) => n as f64,
            Num::Float(f) => f,
        }
    }

    /// Python's comparison of the two, exact between an int and a float,
    /// None where a float is NaN.
    pub fn compare(self, other: Num) -> Option<Ordering> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => Some(a.cmp(&b)),
            (Num::Float(a), Num::Float(b)) => a.partial_cmp(&b),
            (Num::Int(a), Num::Float(b)) => int_float(a, b),
            (Num::Float(a), Num::Int(b)) => int_float(b, a).map(Ordering::reverse),
        }
    }

    pub fn gt(self, other: Num) -> bool {
        self.compare(other) == Some(Ordering::Greater)
    }

    pub fn lt(self, other: Num) -> bool {
        self.compare(other) == Some(Ordering::Less)
    }

    pub fn le(self, other: Num) -> bool {
        matches!(self.compare(other), Some(Ordering::Less | Ordering::Equal))
    }

    /// `self - other`, an int of two ints, else a float.
    pub fn minus(self, other: Num) -> Num {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => Num::Int(a - b),
            _ => Num::Float(self.float() - other.float()),
        }
    }

    pub fn negated(self) -> Num {
        match self {
            Num::Int(n) => Num::Int(-n),
            Num::Float(f) => Num::Float(-f),
        }
    }

    /// `self / 1000`, Python's true division: of an int, the float nearest
    /// the quotient.
    pub fn thousandth(self) -> f64 {
        match self {
            Num::Int(n) => python_format::true_divide_wide(n, 1000),
            Num::Float(f) => f / 1000.0,
        }
    }
}

/// How the int `i` compares with the float `f`, exactly, as Python
/// compares them; None where `f` is NaN.
fn int_float(i: i128, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    // From 2^127 up, or below -2^127, every i128 is on one side of it.
    let edge = 2f64.powi(127);
    if f >= edge {
        return Some(Ordering::Less);
    }
    if f < -edge {
        return Some(Ordering::Greater);
    }
    let whole = f.trunc();
    match i.cmp(&(whole as i128)) {
        Ordering::Equal => (0.0).partial_cmp(&(f - whole)),
        other => Some(other),
    }
}

/// Python's `max` of `values`: the first of the greatest, a later one
/// replacing it only where it is greater; None of none.
pub fn python_max(values: impl IntoIterator<Item = Num>) -> Option<Num> {
    values
        .into_iter()
        .reduce(|best, next| if next.gt(best) { next } else { best })
}

/// Python's `min` of `values`: the first of the least.
pub fn python_min(values: impl IntoIterator<Item = Num>) -> Option<Num> {
    values
        .into_iter()
        .reduce(|best, next| if next.lt(best) { next } else { best })
}

/// Python's `max` of floats.
pub fn max_float(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    values
        .into_iter()
        .reduce(|best, next| if next > best { next } else { best })
}

/// Python's `min` of floats.
pub fn min_float(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    values
        .into_iter()
        .reduce(|best, next| if next < best { next } else { best })
}

/// Python's `sum` of `values`, floats, from its start, the int 0, since
/// 3.12: the first added to 0, then each of the rest with Neumaier's
/// compensation, added at the end where it is finite and not 0 (CPython's
/// `builtin_sum_impl`), as mos_capacitors.rs's `builtin_sum` adds them;
/// None of none, where Python's is the int 0.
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

unsafe extern "C" {
    /// pow(3), from the C library that the standard library links, which
    /// CPython's float `**` calls.
    #[link_name = "pow"]
    fn c_pow(x: f64, y: f64) -> f64;
}

/// `x ** 2` as CPython raises a float: the C library's `pow`, which may
/// round otherwise than `x * x` where the square is halfway between two
/// floats; through `black_box`, as fill_exclusion.rs's `python_pow`, so
/// that LLVM, which knows a call to `pow`, doesn't make it `x * x`. Of the
/// rules' finite figures, which CPython's special cases pass to `pow`
/// unchanged but for a negative base, whose square `pow` gives alike.
pub fn square(x: f64) -> f64 {
    let pow: unsafe extern "C" fn(f64, f64) -> f64 = std::hint::black_box(c_pow);
    // SAFETY: pow(3) reads its two doubles alone and returns one.
    unsafe { pow(x, 2.0) }
}

/// Python's `float` of an int past 128 bits: the sums of areas.
pub fn big_float(n: &BigUint) -> f64 {
    signoff_exact::to_f64(n)
}

/// matching_rules.py's `three_digits`: `value` to three significant
/// digits, without an exponent or trailing zeros.
pub fn three_digits(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return python_format::format_g(value);
    }
    let digits = (2 - value.abs().log10().floor() as i64).max(0);
    let text = python_format::format_fixed(value, digits as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// nm as um, to three digits, as the Python's rules wrote them.
pub fn um(nm: Num) -> String {
    format!("{} um", three_digits(nm.thousandth()))
}

/// matching_rules.py's `in_words`: "a", "a and b", "a, b and c".
pub fn in_words<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", rest.join(", "), last.as_ref())
        }
    }
}
