//! Python's `float` of a str, as CPython 3.12 reads one (`PyFloat_FromString`):
//! each of Unicode's decimal digits read as its ASCII one and each of its
//! spaces as a space, anything else outside ASCII refused; an underscore
//! only between two digits, which it then drops
//! (`_Py_string_to_number_with_underscores`); the spaces around stripped;
//! and what is left a decimal number, with an optional sign, point and
//! exponent, or "inf", "infinity" or "nan" in any case, with an optional
//! sign, whole (`_Py_dg_strtod`). A number past a double's range is an
//! infinity, and one below it nought, as CPython rounds them. A crate of its
//! own, of Python's digits and spaces (`python_digits`, `python_format`), at
//! the root, below every directory, for
//! the tests' judges that read a value of an argument (ledare/listing.rs) and
//! LVS's program, which reads the values that Magic writes
//! (signoff/lvs/lvs.rs).

/// `float(text)`, or None where Python refuses it, with "could not convert
/// string to float: <repr>" (`refusal`).
pub fn parse(text: &str) -> Option<f64> {
    let mut ascii = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            ascii.push(c);
        } else if let Some(digit) = python_digits::decimal(c) {
            ascii.push(char::from(b'0' + digit));
        } else if python_format::is_space(c) {
            ascii.push(' ');
        } else {
            return None;
        }
    }
    let ascii = if ascii.contains('_') {
        underscores(&ascii)?
    } else {
        ascii
    };
    let number = ascii.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\x0b');
    let body = number
        .strip_prefix(['+', '-'])
        .unwrap_or(number)
        .to_ascii_lowercase();
    if matches!(body.as_str(), "inf" | "infinity" | "nan") {
        return number.parse::<f64>().ok();
    }
    if !decimal(&body) {
        return None;
    }
    let negative = number.starts_with('-');
    Some(nearest(&body, negative))
}

/// The double nearest the decimal number `body`, of no sign, `negative`'s:
/// its digits and the point's place and the exponent made one exponent of
/// the number's leading digit, before any is bounded, so that digits past
/// the exponent's bound, as "1" and 655,360 noughts "e-655360", are read
/// whole, where Rust's parser bounds an explicit exponent at 2^16. Past a
/// double's range it is an infinity, and below half its least subnormal,
/// nought, each of the sign; else Rust's correctly rounded parse of the
/// digits as "0.<digits>e<exponent>", whose exponent is small.
fn nearest(body: &str, negative: bool) -> f64 {
    let (mantissa, exponent) = match body.find('e') {
        Some(at) => (&body[..at], &body[at + 1..]),
        None => (body, ""),
    };
    let point = mantissa.find('.').unwrap_or(mantissa.len());
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    // The explicit exponent, held at a bound far past any that a double's
    // range and a str's digits can need.
    let explicit: i128 = {
        let (sign, magnitude) = match exponent.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, exponent.strip_prefix('+').unwrap_or(exponent)),
        };
        let mut value: i128 = 0;
        for b in magnitude.bytes() {
            value = (value * 10 + i128::from(b - b'0')).min(1 << 80);
        }
        sign * value
    };
    let signed = |value: f64| if negative { -value } else { value };
    let Some(first) = digits.iter().position(|&d| d != b'0') else {
        return signed(0.0);
    };
    let last = digits
        .iter()
        .rposition(|&d| d != b'0')
        .expect("a digit that isn't nought");
    // The leading digit's place: the value is 0.<significant> * 10^lead.
    let lead = explicit + (point as i128) - (first as i128);
    if lead > 310 {
        return signed(f64::INFINITY);
    }
    if lead < -330 {
        return signed(0.0);
    }
    let significant = std::str::from_utf8(&digits[first..=last]).expect("ASCII digits");
    let sign = if negative { "-" } else { "" };
    format!("{sign}0.{significant}e{lead}")
        .parse::<f64>()
        .expect("a decimal number")
}

/// The digit that `c` is, of Unicode's decimal digits, as Python's `float`
/// and a regular expression's `\d` read them; None for any other
/// character.
pub fn digit(c: char) -> Option<u8> {
    python_digits::decimal(c)
}

/// The words of Python's refusal of `float(text)`.
pub fn refusal(text: &str) -> String {
    format!(
        "could not convert string to float: {}",
        python_format::repr(text)
    )
}

/// `text` without its underscores, each between two digits, as
/// `_Py_string_to_number_with_underscores` takes it; None where one isn't.
fn underscores(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut previous = '\0';
    for c in text.chars() {
        if c == '_' {
            if !previous.is_ascii_digit() {
                return None;
            }
        } else {
            if previous == '_' && !c.is_ascii_digit() {
                return None;
            }
            out.push(c);
        }
        previous = c;
    }
    (previous != '_').then_some(out)
}

/// Whether `body`, without its sign, is a decimal number as `_Py_dg_strtod`
/// reads one whole: digits with an optional point, at least one digit, and
/// an optional exponent of an optional sign and at least one digit.
fn decimal(body: &str) -> bool {
    let (mantissa, exponent) = match body.find('e') {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let mut points = 0;
    let mut digits = 0;
    for c in mantissa.chars() {
        match c {
            '0'..='9' => digits += 1,
            '.' => points += 1,
            _ => return false,
        }
    }
    if points > 1 || digits == 0 {
        return false;
    }
    match exponent {
        None => true,
        Some(exponent) => {
            let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            !unsigned.is_empty() && unsigned.chars().all(|c| c.is_ascii_digit())
        }
    }
}

#[cfg(test)]
#[path = "python_float_tests.rs"]
mod tests;
