// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A float as Ledare's literal at each turn of its layout; python_format_test
//! holds it to Python's `repr`, which spells a float alike, on many
//! doubles, and text_format_python_test on random reports.

use super::*;

#[test]
fn fixed_between_a_ten_thousandth_and_ten_to_the_sixteenth() {
    for (value, written) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (100.0, "100.0"),
        (-40.0, "-40.0"),
        (0.5, "0.5"),
        (0.4, "0.4"),
        (0.1 + 0.2, "0.30000000000000004"),
        (123.456, "123.456"),
        (0.0001, "0.0001"),
        (0.00012, "0.00012"),
        (1e15, "1000000000000000.0"),
        (9999999999999998.0, "9999999999999998.0"),
        // ...456.75, a tie of .7 and .8 that the even takes.
        (1234567890123456.0 + 0.75, "1234567890123456.8"),
    ] {
        assert_eq!(float(value), written, "{value:?}");
    }
}

#[test]
fn an_exponent_below_a_ten_thousandth_and_from_ten_to_the_sixteenth() {
    for (value, written) in [
        (0.00001, "1e-05"),
        (-0.000012, "-1.2e-05"),
        (1e16, "1e+16"),
        (1.5e16, "1.5e+16"),
        (1e100, "1e+100"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (5e-324, "5e-324"),
        (-1e-300, "-1e-300"),
    ] {
        assert_eq!(float(value), written, "{value:?}");
    }
}

#[test]
fn of_two_shortest_that_tie_the_even() {
    // ...166.25 is as near ...166.2 as ...166.3, both of which read back
    // as it: the even is written, where Rust's shortest form rounds up.
    assert_eq!(
        format!("{:e}", 2227192530308166.0 + 0.25),
        "2.2271925303081663e15"
    );
    assert_eq!(float(2227192530308166.0 + 0.25), "2227192530308166.2");
    assert_eq!(float(2227192530308166.0 + 0.75), "2227192530308166.8");
    assert_eq!(float(-(2227192530308166.0 + 0.25)), "-2227192530308166.2");
    // 2**-25: ...3125 is as near ...312 as ...313, in an exponent's form.
    assert_eq!(format!("{:e}", 2f64.powi(-25)), "2.9802322387695313e-8");
    assert_eq!(float(2f64.powi(-25)), "2.9802322387695312e-08");
}

#[test]
fn infinities_and_nan_by_their_names() {
    assert_eq!(float(f64::INFINITY), "inf");
    assert_eq!(float(f64::NEG_INFINITY), "-inf");
    assert_eq!(float(f64::NAN), "nan");
    // No sign of a NaN.
    assert_eq!(float(-f64::NAN), "nan");
}

/// The cases of python_format.rs's `repr` of a str, which quoted a name as
/// Python did until proposals/cpython_shaped_helpers.md's step 4b, each
/// with its text and its quoting now: the same where Python's was single
/// quotes with nothing that its table counted unprintable, and else the
/// text as it is, in single quotes.
#[test]
fn a_name_is_quoted_in_single_quotes_with_its_controls_escaped() {
    for (text, written) in [
        ("m9", "'m9'"),
        ("", "''"),
        // Python's was "\"it's\"", in double quotes.
        ("it's", "'it\\'s'"),
        ("'\"", "'\\'\"'"),
        ("a\\b\n\t\u{1}", "'a\\\\b\\n\\t\\x01'"),
        ("µm", "'µm'"),
        // Python's was "'\\x85\\xa0\\u200b\\u2028\\U000e0080'": a C1
        // control, a no-break space, a format character, a line separator
        // and one unassigned beyond the basic plane, as they are.
        (
            "\u{85}\u{a0}\u{200b}\u{2028}\u{e0080}",
            "'\u{85}\u{a0}\u{200b}\u{2028}\u{e0080}'",
        ),
        // Python's was "'\\u3000x\u{1f600}'".
        ("\u{3000}x\u{1f600}", "'\u{3000}x\u{1f600}'"),
        // placement_extension_test.py's case, which Python quoted alike.
        ("it's \"µ\"\n", "'it\\'s \"µ\"\\n'"),
        ("\r\u{0}\u{1b}\u{1f} \u{7f}", "'\\r\\x00\\x1b\\x1f \\x7f'"),
    ] {
        assert_eq!(quoted(text), written, "{text:?}");
    }
}

/// Every character but the surrogates, which no `str` holds, as
/// placement_extension_test.py's `test_repr_is_pythons` took them: a
/// backslash before `\` and `'`, `\n`, `\r` and `\t` by their letters, the
/// other ASCII controls and DEL as `\xNN`, and every other character as it
/// is, between single quotes.
#[test]
fn every_character_is_quoted_by_the_rule() {
    let mut escaped = 0;
    for c in (0..0x11_0000).filter_map(char::from_u32) {
        let expected = match c {
            '\\' | '\'' => format!("'\\{c}'"),
            '\n' => "'\\n'".to_string(),
            '\r' => "'\\r'".to_string(),
            '\t' => "'\\t'".to_string(),
            '\u{0}'..='\u{1f}' | '\u{7f}' => format!("'\\x{:02x}'", u32::from(c)),
            c => format!("'{c}'"),
        };
        if expected.len() > c.len_utf8() + 2 {
            escaped += 1;
        }
        assert_eq!(quoted(&c.to_string()), expected, "{c:?}");
    }
    // Backslash and quote, the 32 ASCII controls and DEL.
    assert_eq!(escaped, 35);
}
