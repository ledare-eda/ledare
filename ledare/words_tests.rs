// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A float in Ledare's words at each turn of its layout; python_format_test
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
