// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Python's `round` of a float to a number of decimal places, positive or
//! negative, as table.py's `ratio` rounds a ratio (`round(value, n)`), by
//! the rules of CPython 3.12's `float.__round__` (Objects/floatobject.c,
//! `float___round___impl` and `double_round`), written anew, with Rust's own
//! exact conversions: a NaN or an infinity as it is; past `NDIGITS_MAX`
//! places the value as it is, and before `NDIGITS_MIN` a zero of its sign;
//! else the value's exact decimal rounded at the place, a tie to the even
//! digit, as `_Py_dg_dtoa` rounds in its mode 3, read back as the nearest
//! double, as `_Py_dg_strtod` reads it, and refused where that overflows,
//! in the words of Python's OverflowError. No crate gives it: Rust's own
//! formats round to a number of places after the point alone, and nothing
//! reads the rounded decimal back. A test holds it to Python's answers.

#[cfg(test)]
#[path = "python_round_tests.rs"]
mod tests;

/// The most places that rounding can change a double at: CPython's
/// `NDIGITS_MAX`, `(int)((DBL_MANT_DIG - DBL_MIN_EXP) * 0.30103)`; past it
/// a value rounds to itself.
pub const NDIGITS_MAX: i64 = 323;

/// The fewest places, negative, that leave any double other than a zero:
/// CPython's `NDIGITS_MIN`, `-(int)((DBL_MAX_EXP + 1) * 0.30103)`; before
/// it a value rounds to a zero of its sign.
pub const NDIGITS_MIN: i64 = -308;

/// Every significant digit of a double's exact decimal, and more: the
/// longest has 767.
const EXACT_DIGITS: usize = 800;

/// `value` rounded to `ndigits` decimal places, as Python's `round(value,
/// ndigits)` of a float gives it; the words of its OverflowError where the
/// rounded value is too large for a double, as the largest double's,
/// 1.7976931348623157e308, rounded to -308 places, 2e308.
pub fn round(value: f64, ndigits: i64) -> Result<f64, String> {
    if !value.is_finite() || ndigits > NDIGITS_MAX {
        return Ok(value);
    }
    if ndigits < NDIGITS_MIN {
        return Ok(0.0 * value);
    }
    // The exact decimal of |value|: d.ddd... times 10 to `exponent`, the
    // digits zero past the last significant one.
    let exact = format!("{:.*e}", EXACT_DIGITS, value.abs());
    let (mantissa, exponent) = exact.split_once('e').expect("an exponent");
    let exponent: i64 = exponent.parse().expect("a whole exponent");
    let digits: Vec<u8> = mantissa.bytes().filter(|b| b.is_ascii_digit()).collect();
    // The digit at index i stands for 10 to `exponent - i`; the place
    // `ndigits` after the point keeps the digits down to 10 to `-ndigits`.
    let kept = exponent + ndigits + 1;
    let mut rounded: Vec<u8> = Vec::new();
    if kept >= 0 {
        let kept = usize::try_from(kept).expect("a count that fits");
        let kept = kept.min(digits.len());
        rounded.extend_from_slice(&digits[..kept]);
        let next = digits.get(kept).copied().unwrap_or(b'0');
        let rest = digits.get(kept + 1..).unwrap_or(&[]);
        let odd = rounded.last().is_some_and(|d| (d - b'0') % 2 == 1);
        let up = next > b'5' || (next == b'5' && (rest.iter().any(|&d| d != b'0') || odd));
        if up {
            let mut carry = true;
            for digit in rounded.iter_mut().rev() {
                if *digit == b'9' {
                    *digit = b'0';
                } else {
                    *digit += 1;
                    carry = false;
                    break;
                }
            }
            if carry {
                rounded.insert(0, b'1');
            }
        }
    }
    // As CPython writes it for `_Py_dg_strtod`: the sign, "0", the digits
    // and the exponent of the last.
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let written = format!(
        "{sign}0{}e{}",
        String::from_utf8(rounded).expect("ASCII digits"),
        -ndigits
    );
    let read: f64 = written.parse().expect("a decimal that Rust reads");
    if read.is_infinite() {
        return Err("rounded value too large to represent".to_string());
    }
    Ok(read)
}
