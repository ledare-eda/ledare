// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ledare's formats of its words, which no toolchain's version changes
//! (decisions/layout_library.md, "Ledare spells a float and quotes a name
//! by formats of its own, ..."): a float (`float`), in every message,
//! golden, deck and textproto of Ledare's. A crate of its own at the root,
//! below every directory, as the circuit, the deck compiler, the layout,
//! sign-off and the spec write it.
//!
//! A float is the shortest decimal that reads back as the same double, the
//! nearest of those, a tie to the even last digit, laid out from a ten
//! thousandth to below ten to the sixteenth with a point and a digit after
//! it, and else with an exponent of its sign and two digits at least: the
//! spelling of Python's `repr`, which CPython's `_Py_dg_dtoa` gives in its
//! mode 0, laid out as `format_float_short` in pystrtod.c lays it with
//! `'r'` and `Py_DTSF_ADD_DOT_0`, and which every word, golden, textproto
//! and deck had when the format became Ledare's
//! (proposals/cpython_shaped_helpers.md, Decided 1). Rust's formats give
//! only digits that they define exactly: how many the shortest that reads
//! back has, and the value correctly rounded to that many.

/// `value` in Ledare's words: "0.5", "100.0", "-0.0", "1e-05", "1e+16",
/// "1.5e+300", "inf", "-inf" and "nan", whatever the sign of a NaN.
pub fn float(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let (sign, digits, exponent) = shortest(value);
    // Where the decimal point falls in the digits: 0.d1d2... times 10 to it.
    let point = exponent + 1;
    if point <= -4 || point > 16 {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!(
            "{sign}{first}{dot}{rest}e{exponent_sign}{:02}",
            exponent.unsigned_abs()
        );
    }
    if point <= 0 {
        let zeros = "0".repeat(point.unsigned_abs() as usize);
        return format!("{sign}0.{zeros}{digits}");
    }
    let whole = point as usize;
    if digits.len() <= whole {
        let zeros = "0".repeat(whole - digits.len());
        return format!("{sign}{digits}{zeros}.0");
    }
    format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
}

/// The sign, the digits and the decimal exponent of the shortest decimal
/// that reads back as `value`, a finite double, `d.ddd` times 10 to the
/// exponent: ("-", "125", -7) of -1.25e-7, ("", "0", 0) of 0. Rust's
/// shortest form finds how many digits it takes, but of two that tie, it
/// rounds up, as 2227192530308166.3 of ...166.25, where Python's is the
/// even, ...166.2: so the digits are those of `value` correctly rounded to
/// that many, ties to the even, as Rust's exact form rounds them, wherever
/// those read back as `value`, which the shortest form's do where the
/// nearest don't, beside a power of two.
fn shortest(value: f64) -> (&'static str, String, i32) {
    let found = format!("{value:e}");
    let count = mantissa_digits(&found).len();
    let nearest = format!("{value:.*e}", count - 1);
    let written = match nearest.parse::<f64>() {
        Ok(read) if read.to_bits() == value.to_bits() => nearest,
        _ => found,
    };
    let (mantissa, exponent) = written.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a whole exponent");
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits = mantissa_digits(&written);
    let digits = match digits.trim_end_matches('0') {
        "" => "0".to_string(),
        kept => kept.to_string(),
    };
    (sign, digits, exponent)
}

/// The digits of the mantissa of `written`, a float in Rust's exponent's
/// form, without its sign and point.
fn mantissa_digits(written: &str) -> String {
    let (mantissa, _) = written.split_once('e').expect("an exponent");
    mantissa.chars().filter(char::is_ascii_digit).collect()
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
