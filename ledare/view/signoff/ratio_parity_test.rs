// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Parity tests holding `signoff_view::model::format_ratio` to
//! `signoff_table::words::ratio` across a dense sweep of values including
//! exact `.x5` ties, plus negative, zero, NaN, infinite, and exact-1 inputs
//! and the sign-off view's two intentional page departures (extra digits just
//! past 1 on failing items; scientific notation outside `1e-4..1e7`).
//!
//! This test target alone links `//ledare/signoff/table:signoff_table_rust`;
//! the `signoff_view` renderer and `signoff_view_library` link no judging crate.

use signoff_table::words::ratio as table_ratio;
use signoff_view::model::format_ratio;
use view_common::display;

#[test]
fn plain_two_sig_fig_matches_table_ratio_across_dense_sweep_and_ties() {
    let mut values: Vec<f64> = vec![
        0.0,
        -0.0,
        1.0,
        10.0,
        100.0,
        1000.0,
        1e-4,
        1e-3,
        1e-2,
        1e-1,
        1e4,
        1e5,
        1e6,
        0.995,
        0.99949,
        1.04,
        1.15,
        2.45,
        4.35,
        0.125,
        0.135,
        0.25,
        2.25,
        2.35,
        0.95,
        9.95,
        99.5,
        -0.0771,
        -1.15,
        -2.45,
        -4.35,
        -12.5,
        -0.0003,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];

    // Sweep every 0.05 step from 0.05 to 10.0 (hits every 2-sig-fig tie in [0.1, 10)).
    for k in 1..=200 {
        let v = f64::from(k) * 0.05;
        values.push(v);
        values.push(-v);
    }
    // Sweep every 0.005 step in [0.005, 1.0] (hits sub-1 ties).
    for k in 1..=200 {
        values.push(f64::from(k) * 0.005);
    }
    // Sweep every 0.5 step in [10, 100] and every 5 step in [100, 1000].
    for k in 20..=200 {
        values.push(f64::from(k) * 0.5);
    }
    for k in 20..=200 {
        values.push(f64::from(k) * 5.0);
    }
    // Fine sweep across decades within fixed-point range [1e-4, 9.9e6].
    for exp in -4i32..=6 {
        let base = 10_f64.powi(exp);
        for m in 100..995 {
            let v = (f64::from(m) / 100.0) * base;
            // Skip values whose two-sig-fig rounding crosses 1e7 (scientific departure).
            if v < 9.9e6 {
                values.push(v);
            }
        }
    }

    for v in values {
        let expected = display::number(&table_ratio(v).unwrap_or_else(|e| panic!("{v}: {e}")));
        let got = format_ratio(v, false);
        assert_eq!(
            got, expected,
            "mismatch at {v:?} (exact: {v:.17e}): view={got:?} vs table={expected:?}"
        );
    }
}

#[test]
fn special_values_and_intentional_page_departures() {
    // NaN renders empty; exact 1.0 stays "1.0" even if over is true; negative
    // values use Unicode minus and never trigger the over-1 extra-digit rule.
    assert_eq!(format_ratio(f64::NAN, false), "");
    assert_eq!(format_ratio(f64::NAN, true), "");
    assert_eq!(format_ratio(1.0, false), "1.0");
    assert_eq!(format_ratio(1.0, true), "1.0");
    assert_eq!(format_ratio(-1.004, true), "\u{2212}1.0");
    assert_eq!(format_ratio(-1.15, false), "\u{2212}1.1");
    assert_eq!(format_ratio(-2.45, false), "\u{2212}2.5");

    // Departure 1: extra decimal digits just past 1 when `over` is true so a
    // failing share never reads "1.0".
    assert_eq!(format_ratio(1.04, true), "1.04");
    assert_eq!(format_ratio(1.004, true), "1.004");
    assert_eq!(format_ratio(1.0004, true), "1.0004");
    assert_eq!(format_ratio(1.00001, true), "> 1.0");
    // Same values when NOT over (e.g. within analysis tolerance) round to "1.0".
    assert_eq!(format_ratio(1.016, false), "1.0");
    assert_eq!(format_ratio(1.004, false), "1.0");

    // Departure 2: scientific notation outside 1e-4..1e7 so tiny/huge shares
    // fit cleanly in a narrow table column.
    assert_eq!(format_ratio(8.782e-5, false), "8.8e\u{2212}5");
    assert_eq!(format_ratio(2.674e-15, false), "2.7e\u{2212}15");
    assert_eq!(format_ratio(-8.782e-5, false), "\u{2212}8.8e\u{2212}5");
    assert_eq!(format_ratio(1.23e7, true), "1.2e7");
    assert_eq!(format_ratio(9.96e6, true), "1.0e7");
}
