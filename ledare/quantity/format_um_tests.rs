// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `format_um`: zero, whole micrometres, trailing-zero stripping,
//! negative values, `i64::MIN`/`i64::MAX`, and precision beyond `f64`.

use super::format_um;

#[test]
fn formats_zero_and_whole_micrometres() {
    assert_eq!(format_um(0), "0");
    assert_eq!(format_um(1_000), "1");
    assert_eq!(format_um(5_000), "5");
    assert_eq!(format_um(-5_000), "-5");
    assert_eq!(format_um(1_000_000), "1000");
}

#[test]
fn strips_trailing_fractional_zeros_and_keeps_sign() {
    assert_eq!(format_um(500), "0.5");
    assert_eq!(format_um(50), "0.05");
    assert_eq!(format_um(5), "0.005");
    assert_eq!(format_um(1_500), "1.5");
    assert_eq!(format_um(1_050), "1.05");
    assert_eq!(format_um(5_001), "5.001");
    assert_eq!(format_um(5_005), "5.005");

    assert_eq!(format_um(-5), "-0.005");
    assert_eq!(format_um(-50), "-0.05");
    assert_eq!(format_um(-500), "-0.5");
    assert_eq!(format_um(-1_050), "-1.05");
    assert_eq!(format_um(-5_500), "-5.5");
}

#[test]
fn handles_i64_extremes_and_exact_large_values() {
    assert_eq!(format_um(i64::MAX), "9223372036854775.807");
    assert_eq!(format_um(i64::MIN), "-9223372036854775.808");
    assert_eq!(format_um(i64::MIN + 8), "-9223372036854775.8");
    assert_eq!(format_um(i64::MIN + 808), "-9223372036854775");
    // Past f64's 53-bit significand, where `(nm as f64) / 1000.0` would round.
    assert_eq!(format_um(10_000_000_000_000_001), "10000000000000.001");
}
