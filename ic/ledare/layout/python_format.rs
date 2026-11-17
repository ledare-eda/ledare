//! Python's own formats and divisions, as Ledare's Rust writes the words
//! and computes the floats that its Python did: a float as the formats "g",
//! ".{precision}g" and "f" write it, a str as `repr` writes it, and an int
//! divided by an int as Python's `/` divides them, correctly rounded.

/// `value` as Python's format of it with "g" writes it: six significant
/// digits, without trailing zeros, in an exponent's form below 1e-4 or from
/// 1e6 (`format_general`).
pub fn format_g(value: f64) -> String {
    format_general(value, 6)
}

/// The most significant digits that `format_general` writes.
pub const GENERAL_DIGITS: usize = 100;

/// `value` as Python's format of it with ".{precision}g" writes it:
/// `precision` significant digits, one where it is 0, correctly rounded,
/// ties to the even of the exact binary value, without trailing zeros, in
/// an exponent's form where the rounded value's exponent is below -4 or
/// from `precision`. A precision past `GENERAL_DIGITS` panics, as Python's
/// doesn't: no word of Ledare's asks for more than six.
pub fn format_general(value: f64, precision: usize) -> String {
    assert!(
        precision <= GENERAL_DIGITS,
        "a precision of {precision} digits, past python_format's {GENERAL_DIGITS}"
    );
    let precision = precision.max(1);
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    // The significant digits, correctly rounded, as Python's are.
    let scientific = format!("{value:.*e}", precision - 1);
    let (mantissa, exponent) = scientific.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a whole exponent");
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(mantissa) => ("-", mantissa),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = match digits.trim_end_matches('0') {
        "" => "0",
        digits => digits,
    };
    if (-4..i32::try_from(precision).unwrap_or(i32::MAX)).contains(&exponent) {
        if exponent < 0 {
            let zeros = "0".repeat((-exponent - 1) as usize);
            return format!("{sign}0.{zeros}{digits}");
        }
        let whole = exponent as usize + 1;
        if digits.len() <= whole {
            return format!("{sign}{digits}{}", "0".repeat(whole - digits.len()));
        }
        return format!("{sign}{}.{}", &digits[..whole], &digits[whole..]);
    }
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() { "" } else { "." };
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!(
        "{sign}{first}{point}{rest}e{exponent_sign}{:02}",
        exponent.unsigned_abs()
    )
}

/// `value` as Python's format of it with ".{digits}f" writes it: the
/// decimal of `digits` places nearest its exact value, ties to the even, as
/// Rust's own fixed format rounds too; "inf", "-inf" and "nan" as Python
/// writes them.
pub fn format_fixed(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    format!("{value:.digits$}")
}

/// `text` as Python's repr of a str writes it, for the names in errors: in
/// single quotes, or double where it holds a single quote and no double
/// one, with backslashes, its quote, and the characters that Python doesn't
/// print (`printable`) escaped, as `\xhh`, `\uhhhh` or `\Uhhhhhhhh`.
pub fn repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut written = String::with_capacity(text.len() + 2);
    written.push(quote);
    for c in text.chars() {
        match c {
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            c if c == quote => {
                written.push('\\');
                written.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                written.push_str(&format!("\\x{:02x}", c as u32));
            }
            c if c.is_ascii() || printable::printable(c) => written.push(c),
            c if (c as u32) < 0x100 => written.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) < 0x10000 => written.push_str(&format!("\\u{:04x}", c as u32)),
            c => written.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    written.push(quote);
    written
}

/// `n / d` as Python divides two ints: the float nearest the exact
/// quotient, ties to the even, for any `n` and any `d` but 0, where `n as
/// f64 / d as f64` rounds twice where `n` or `d` is past 2^53.
pub fn true_divide(n: i64, d: i64) -> f64 {
    assert!(d != 0, "division by zero");
    let negative = (n < 0) != (d < 0);
    let (a, b) = (u128::from(n.unsigned_abs()), u128::from(d.unsigned_abs()));
    const EXACT: u128 = 1 << 53;
    let magnitude = if a == 0 {
        0.0
    } else if a <= EXACT && b <= EXACT {
        // Both are floats exactly, and one division rounds once.
        a as f64 / b as f64
    } else {
        // `a` scaled up to 127 bits, so that the quotient keeps 63 or more
        // of them, and whether any more past them are set: rounded to 53
        // by hand, to the nearest, ties to the even.
        let scale = 127 - (128 - a.leading_zeros());
        let wide = a << scale;
        let (q, sticky) = (wide / b, wide % b != 0);
        let shift = (128 - q.leading_zeros()) - 53;
        let kept = q >> shift;
        let rest = q & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        let up = rest > half || (rest == half && (sticky || kept & 1 == 1));
        // Exact: a whole number of 54 bits at most, times a power of 2.
        (kept + u128::from(up)) as f64 * 2f64.powi(shift as i32 - scale as i32)
    };
    if negative { -magnitude } else { magnitude }
}

#[path = "python_printable.rs"]
mod printable;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_float_formatting_keeps_six_significant_digits() {
        for (value, written) in [
            // Exact integer: keep 85, strip fractional zeros.
            (85.0, "85"),
            // Exact integer: keep the positional zero in 130.
            (130.0, "130"),
            // Exact signed integer: keep the minus and positional zero.
            (-40.0, "-40"),
            // 55/2 is exact: keep its three significant digits.
            (27.5, "27.5"),
            // Zero has one digit, without a fractional part.
            (0.0, "0"),
            // IEEE negative zero retains its sign when zeros are stripped.
            (-0.0, "-0"),
            // Exponent -3 is within the fixed interval [-4, 6).
            (0.001, "0.001"),
            // Exponent -4 is the included lower boundary of fixed notation.
            (0.0001, "0.0001"),
            // Exponent -5 is below -4: one digit and a two-place exponent.
            (0.00001, "1e-05"),
            // Six integer digits fit exactly: exponent 5 < 6.
            (123456.0, "123456"),
            // The seventh digit 7 rounds 1.234567 to 1.23457; exponent 6 >= 6.
            (1234567.0, "1.23457e+06"),
            // At six digits the binary approximation rounds to 1.00000e100; strip zeros.
            (1e100, "1e+100"),
            // Two significant digits survive; exponent -7 needs a leading zero.
            (2.5e-7, "2.5e-07"),
            // The addition is within one binary ulp of 3/10, much less than
            // half a six-digit decimal ulp: round to 0.300000 and strip zeros.
            (0.1 + 0.2, "0.3"),
            // 999999.5 is an exact tie: 999999 is odd, 1000000 even.
            // The rounded exponent is 6, so switch to exponent notation.
            (999999.5, "1e+06"),
            // Python names positive infinity inf (without a plus).
            (f64::INFINITY, "inf"),
            // Python names negative infinity -inf.
            (f64::NEG_INFINITY, "-inf"),
            // Python spells a NaN nan.
            (f64::NAN, "nan"),
        ] {
            assert_eq!(format_g(value), written, "{value:?}");
        }
    }

    #[test]
    fn general_float_formatting_rounds_to_the_requested_precision() {
        // Python's f"{value:.{precision}g}": ties of the exact binary value
        // to the even, the exponent's form from the rounded exponent, and a
        // precision of 0 read as 1.
        for (value, precision, written) in [
            // 1/8 is exactly halfway between .12 and .13: even 12 wins.
            (0.125, 2, "0.12"),
            // 3/8 is exactly halfway between .37 and .38: even 38 wins.
            (0.375, 2, "0.38"),
            // 5/2 ties at one digit: even 2 wins.
            (2.5, 1, "2"),
            // 7/2 ties at one digit: even 4 wins.
            (3.5, 1, "4"),
            // 9.995 is represented below the decimal midpoint:
            // 9.995 - value = 11/(25*2^49), so 9.99 wins.
            (9.995, 3, "9.99"),
            // 99.95 is represented above the midpoint 99.95 by 1/(5*2^46);
            // round to 100, whose exponent 2 is still below precision 3.
            (99.95, 3, "100"),
            // 999.5 is exact: even 1000 beats odd 999, exponent 3 reaches precision 3.
            (999.5, 3, "1e+03"),
            // The fourth digit is 4: keep 123, then exponent 3 >= precision 3.
            (1234.0, 3, "1.23e+03"),
            // The fourth digit is 4: keep 123 in fixed notation, exponent 2 < 3.
            (123.456, 3, "123"),
            // Trailing significant zeros are stripped, but the position of 1 is kept.
            (100.0, 3, "100"),
            // The fourth digit 4 rounds down; exponent -4 is still fixed.
            (0.0001234, 3, "0.000123"),
            // The fourth digit 4 rounds down; exponent -5 selects exponent notation.
            (1.234e-05, 3, "1.23e-05"),
            // At precision 3, the midpoint is 0.00009995. The binary value is
            // above it by 20619/(78125*2^66), so the rounded exponent is -4: fixed.
            (9.995e-05, 3, "0.0001"),
            // Exponent -5 selects exponent notation; strip fractional zeros.
            (1e-05, 3, "1e-05"),
            // The fourth significant digit is 3: round down to 33.3.
            (33.333333333333336, 3, "33.3"),
            // The fourth significant digit is 6: round up to 66.7.
            (66.66666666666667, 3, "66.7"),
            // Precision zero means one significant digit; 1/2 is exact.
            (0.5, 0, "0.5"),
            // Precision zero means one: 15 ties between 10 and even 20, exponent 1 >= 1.
            (15.0, 0, "2e+01"),
            // One exact digit, with exponent 0 < precision 1.
            (1.0, 1, "1"),
            // Zero strips its fractional zeros at every precision.
            (0.0, 3, "0"),
            // Zero strips its fractional zeros, keeping the IEEE sign.
            (-0.0, 3, "-0"),
            // The fourth significant digit is 4: magnitude rounds to 12.3; keep minus.
            (-12.345, 3, "-12.3"),
            // This integer fits in 53 bits exactly; 17 digits introduce no fraction.
            (123456789.0, 17, "123456789"),
            // Binary64 0.1 = 3602879701896397/2^55
            // = 0.1000000000000000055511151231257827021181583404541015625.
            // The 18th significant digit is 5 with more nonzero digits: round up.
            (0.1, 17, "0.10000000000000001"),
            // 10^22 = 2384185791015625*2^22 is exactly representable; exponent 22 >= 3.
            (1e22, 3, "1e+22"),
            // 2.675 = 107/40 - 1/(5*2^50), below midpoint 2.675: round to 2.67.
            (2.675, 3, "2.67"),
            // 1.0005 = 2001/2000 - 31/(125*2^52), below midpoint: 1.000 -> 1.
            (1.0005, 4, "1"),
            // 45.5 is an exact tie: even 46 wins.
            (45.5, 2, "46"),
            // Exponent -3 is fixed; strip fractional zeros after rounding.
            (0.001, 3, "0.001"),
            // Python spells positive infinity inf at every precision.
            (f64::INFINITY, 3, "inf"),
            // Python spells NaN nan at every precision.
            (f64::NAN, 3, "nan"),
            // The exact expansion of 3602879701896397/2^55 above terminates
            // after 55 decimal places; precision 100 adds only zeros, which g strips.
            (
                0.1,
                100,
                "0.1000000000000000055511151231257827021181583404541015625",
            ),
        ] {
            assert_eq!(
                format_general(value, precision),
                written,
                "{value:?} at {precision}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "a precision of 101 digits, past python_format's 100")]
    fn a_precision_past_the_limit_panics() {
        format_general(0.1, 101);
    }

    #[test]
    fn fixed_float_formatting_rounds_ties_to_even() {
        // Python's f"{value:.{digits}f}", ties to the even of the exact
        // binary value.
        for (value, digits, written) in [
            // 1/8 ties at two decimal places: even 12 wins.
            (0.125, 2, "0.12"),
            // 3/8 ties at two decimal places: even 38 wins.
            (0.375, 2, "0.38"),
            // 5/2 ties at zero decimal places: even 2 wins.
            (2.5, 0, "2"),
            // 7/2 ties at zero decimal places: even 4 wins.
            (3.5, 0, "4"),
            // 1.0005 = 2001/2000 - 31/(125*2^52), below the .0005 midpoint.
            (1.0005, 3, "1.000"),
            // 2.675 = 107/40 - 1/(5*2^50), below the .005 midpoint.
            (2.675, 2, "2.67"),
            // This literal lies in (15.2845,15.2855): three places give 15.285.
            (15.284999999999998, 3, "15.285"),
            // Magnitude .0004 < .0005: round to zero, retaining the negative sign.
            (-0.0004, 3, "-0.000"),
            // The fourth decimal digit 6 rounds 12.345 up to 12.346.
            (12.3456789, 3, "12.346"),
            // The binary approximation is within half a binary ulp of .76,
            // well inside (.755,.765): two places give .76.
            (0.76, 2, "0.76"),
            // 10^22 = 2384185791015625*2^22 exactly; fixed notation appends three zeros.
            (1e22, 3, "10000000000000000000000.000"),
            // Python spells infinity inf, without decimal places.
            (f64::INFINITY, 3, "inf"),
            // Negative infinity keeps its minus sign, without decimal places.
            (f64::NEG_INFINITY, 2, "-inf"),
            // Python spells NaN nan, without decimal places.
            (f64::NAN, 3, "nan"),
        ] {
            assert_eq!(format_fixed(value, digits), written, "{value:?}");
        }
    }

    #[test]
    fn names_choose_quotes_and_escape_nonprinting_code_points() {
        assert_eq!(repr("m9"), "'m9'");
        assert_eq!(repr(""), "''");
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("'\""), "'\\'\"'");
        assert_eq!(repr("a\\b\n\t\u{1}"), "'a\\\\b\\n\\t\\x01'");
        assert_eq!(repr("µm"), "'µm'");
        // What Python doesn't print, by its code point's size: a C1 control,
        // a no-break space, a format character, a line separator, and one
        // unassigned beyond the basic plane.
        assert_eq!(
            repr("\u{85}\u{a0}\u{200b}\u{2028}\u{e0080}"),
            "'\\x85\\xa0\\u200b\\u2028\\U000e0080'"
        );
        assert_eq!(repr("\u{3000}x\u{1f600}"), "'\\u3000x\u{1f600}'");
    }

    #[test]
    fn integer_quotients_round_once_before_float_formatting() {
        // Python's `n / 1000` and `n / d`, correctly rounded where a
        // division of their floats rounds twice.
        // -1500/1000 = -3/2 exactly.
        assert_eq!(true_divide(-1500, 1000), -1.5);
        // 2345/1000 = 469/200, whose nearest binary64 is the literal 2.345.
        assert_eq!(true_divide(2345, 1000), 2.345);
        // Zero divided by a positive number is positive zero: exponent,
        // fraction AND sign bits are zero. Float equality would accept -0.0.
        assert_eq!(true_divide(0, 7).to_bits(), 0);
        // (2^63-1)/1000 = 9223372036854775.807: spacing 2, nearest even integer 4776.
        assert_eq!(true_divide(i64::MAX, 1000), 9223372036854776.0);
        // -2^63/1000 = -9223372036854775.808: spacing 2, nearest is -4776 at the tail.
        assert_eq!(true_divide(i64::MIN, 1000), -9223372036854776.0);
        // At 2^53 spacing is 2: 2^53+1 ties to the even significand 2^52.
        assert_eq!(true_divide((1 << 53) + 1, 1), 9007199254740992.0);
        // 2^53+3 ties to the even significand 2^52+2: value 2^53+4.
        assert_eq!(true_divide((1 << 53) + 3, 1), 9007199254740996.0);
        // The exact quotient is 2^53+1.001, just above the midpoint: up to 2^53+2.
        assert_eq!(true_divide(9007199254740993001, 1000), 9007199254740994.0);
        // The numerator is (2^53+1)*1000-1: quotient 2^53+0.999 is below
        // the midpoint, so round DOWN to 2^53. Casting the numerator first
        // instead rounds to 9007199254740993024 (ulp 1024), giving a
        // quotient 2^53+1.024, which rounds UP to 2^53+2.
        assert_eq!(true_divide(9007199254740992999, 1000), 9007199254740992.0);
        // (2^63-1)/(-2^63) = -1+2^-63, nearer -1 than its neighbour (-1+2^-53).
        assert_eq!(true_divide(i64::MAX, i64::MIN), -1.0);
        // 1/(-2^63) = -2^-63 exactly (the decimal literal encodes that power).
        assert_eq!(true_divide(1, i64::MIN), -1.0842021724855044e-19);
        // At U=2^-114, 3/(2^63-1)/U = 3*2^51 + 3*2^51/(2^63-1);
        // the remainder is below 1/2, so the result is 3*2^-63.
        assert_eq!(true_divide(3, i64::MAX), 3.2526065174565133e-19);
        // 2^53/(2^63-1) = 2^-10/(1-2^-63), within half an ulp of 2^-10.
        assert_eq!(true_divide(1 << 53, i64::MAX), 0.0009765625);
        // 3/(-2) = -3/2 exactly; the sign is the operands' XOR.
        assert_eq!(true_divide(3, -2), -1.5);
    }
}
