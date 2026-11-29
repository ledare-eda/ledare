// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Each value, places and what Python 3.12's `round` gives, as `repr`
/// writes it, or its OverflowError.
#[test]
fn it_rounds_as_python_does() {
    let cases: &[(f64, i64, Result<f64, &str>)] = &[
        // Ties of the exact binary value to the even digit.
        (0.125, 2, Ok(0.12)),
        (0.375, 2, Ok(0.38)),
        (2.5, 0, Ok(2.0)),
        (3.5, 0, Ok(4.0)),
        (25.0, -1, Ok(20.0)),
        (35.0, -1, Ok(40.0)),
        // Not a tie: 2.675 is a little below it.
        (2.675, 2, Ok(2.67)),
        (0.99949, 1, Ok(1.0)),
        (0.8812, 2, Ok(0.88)),
        (123.0, -1, Ok(120.0)),
        (950.0, -2, Ok(1000.0)),
        (999.9, -1, Ok(1000.0)),
        (-0.0771, 3, Ok(-0.077)),
        // A zero keeps its sign.
        (-0.0001, 2, Ok(-0.0)),
        (0.0, 5, Ok(0.0)),
        // Below half of the place, and half of it, round to 0.
        (0.04, 1, Ok(0.0)),
        (0.05, 1, Ok(0.1)),
        (0.5, 0, Ok(0.0)),
        (5.0, -1, Ok(0.0)),
        // Subnormals.
        (5e-324, 323, Ok(0.0)),
        (5e-324, 324, Ok(5e-324)),
        (1e-323, 323, Ok(1e-323)),
        (2.2250738585072014e-308, 309, Ok(2.2e-308)),
        // Past the places that change a double, and before those that leave
        // any.
        (0.1, 400, Ok(0.1)),
        (1e300, -309, Ok(0.0)),
        (-1e300, -309, Ok(-0.0)),
        (1e300, -300, Ok(1e300)),
        (
            1.7976931348623157e308,
            -308,
            Err("rounded value too large to represent"),
        ),
        (
            1.7976931348623157e308,
            -307,
            Err("rounded value too large to represent"),
        ),
        (1.7976931348623157e308, -300, Ok(1.79769313e308)),
        // 9.5e307 is a little below the tie.
        (9.5e307, -307, Ok(9e307)),
    ];
    for &(value, ndigits, expected) in cases {
        let got = round(value, ndigits);
        match expected {
            Ok(want) => {
                let got = got.unwrap_or_else(|e| panic!("round({value}, {ndigits}): {e}"));
                assert_eq!(
                    got.to_bits(),
                    want.to_bits(),
                    "round({value:e}, {ndigits}) = {got:e}, not {want:e}"
                );
            }
            Err(words) => assert_eq!(got, Err(words.to_string()), "round({value:e}, {ndigits})"),
        }
    }
}

#[test]
fn nan_and_infinities_round_to_themselves() {
    assert!(round(f64::NAN, 2).unwrap().is_nan());
    assert_eq!(round(f64::INFINITY, -400), Ok(f64::INFINITY));
    assert_eq!(round(f64::NEG_INFINITY, 3), Ok(f64::NEG_INFINITY));
}
