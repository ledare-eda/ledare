// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Limits, margins and the bound that a limit checks, as spec.py computed
//! them: the cases that spec_test.py checked through `expect`, and those at
//! the edges of IEEE's arithmetic that it doesn't reach.

use super::*;

fn range_of(limit: &Limit) -> (f64, f64) {
    match &limit.kind {
        Some(Kind::Between(range)) => (range.low, range.high),
        kind => panic!("{kind:?} isn't a range"),
    }
}

fn made(limit: Result<Limit, Error>) -> Limit {
    limit.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_limit_of_each_kind() {
    assert_eq!(at_least(1.5).kind, Some(Kind::AtLeast(1.5)));
    assert_eq!(at_most(-2.0).kind, Some(Kind::AtMost(-2.0)));
    // A bound of 0 is a bound, which the oneof keeps.
    assert_eq!(at_least(0.0).kind, Some(Kind::AtLeast(0.0)));
    assert_eq!(range_of(&made(between(0.5, 1.5))), (0.5, 1.5));
    // A range of one value is no empty one.
    assert_eq!(range_of(&made(between(1.0, 1.0))), (1.0, 1.0));
    assert_eq!(
        range_of(&made(between(f64::NEG_INFINITY, f64::INFINITY))),
        (f64::NEG_INFINITY, f64::INFINITY)
    );
    let signed = range_of(&made(between(-0.0, 0.0)));
    assert!(signed.0.is_sign_negative() && signed.1.is_sign_positive());
}

#[test]
fn a_band_is_its_target_less_and_plus_its_tolerance() {
    assert_eq!(range_of(&made(absolute(1.0, 0.25))), (0.75, 1.25));
    // 0.1 + 0.2 rounds as Python's does.
    assert_eq!(range_of(&made(absolute(0.1, 0.2))), (0.1 - 0.2, 0.1 + 0.2));
    // A relative tolerance is of the target's size: -2 within 10 %.
    let (low, high) = range_of(&made(relative(-2.0, 0.1)));
    let tolerance = 2.0 * 0.1;
    assert_eq!((low, high), (-2.0 - tolerance, -2.0 + tolerance));
}

#[test]
fn a_factors_band_is_its_target_over_and_times_it() {
    // About 100, a factor of 1.1 accepts 90.91 to 110, and a fraction of
    // 0.1 accepts 90 to 110: two contracts.
    assert_eq!(
        range_of(&made(factor(100.0, 1.1))),
        (100.0 / 1.1, 100.0 * 1.1)
    );
    assert_eq!(range_of(&made(relative(100.0, 0.1))), (90.0, 110.0));
    assert_eq!(range_of(&made(factor(2.0, 1.0))), (2.0, 2.0));
    // A lower edge that underflows to 0 would accept a value of none.
    assert_eq!(
        factor(1e-300, 1e100).unwrap_err().to_string(),
        "a band from 0.0 to 1e-200 about a positive target has a lower edge of 0, as the target \
         over its factor underflows"
    );
    // One that comes out subnormal is a band still.
    assert!(factor(1e-300, 1e10).is_ok());
}

#[test]
fn an_empty_range_is_refused_in_pythons_words() {
    for (made, words) in [
        (between(0.5, 0.4), "empty range [0.5, 0.4]"),
        (between(2.0, 1e-05), "empty range [2.0, 1e-05]"),
        (between(f64::NAN, 1.0), "empty range [nan, 1.0]"),
        (between(0.0, f64::NAN), "empty range [0.0, nan]"),
        (between(f64::INFINITY, -1e16), "empty range [inf, -1e+16]"),
        (absolute(1.0, -0.5), "empty range [1.5, 0.5]"),
        (relative(4.0, -0.25), "empty range [5.0, 3.0]"),
    ] {
        assert_eq!(made.unwrap_err().to_string(), words);
    }
}

#[test]
fn a_band_with_an_infinite_edge_is_refused() {
    for (made, words) in [
        (
            absolute(f64::INFINITY, 1.0),
            "a band from inf to inf has an infinite edge",
        ),
        (
            absolute(1.0, f64::INFINITY),
            "a band from -inf to inf has an infinite edge",
        ),
        (
            absolute(-f64::MAX, f64::MAX),
            "a band from -inf to 0.0 has an infinite edge",
        ),
        (
            factor(f64::MAX, 2.0),
            "a band from 8.988465674311579e+307 to inf has an infinite edge",
        ),
    ] {
        assert_eq!(made.unwrap_err().to_string(), words);
    }
    // A range that a range's bounds state may still be open.
    assert!(between(f64::NEG_INFINITY, 1.0).is_ok());
}

#[test]
fn a_margin_is_the_distance_to_the_bound_that_applies() {
    let m = margins(1.1, &at_least(1.0));
    assert_eq!((m.margin, m.relative), (1.1 - 1.0, (1.1 - 1.0) / 1.0));
    assert!(m.passed());
    let m = margins(1.1, &at_most(1.0));
    assert_eq!((m.margin, m.relative), (1.0 - 1.1, (1.0 - 1.1) / 1.0));
    assert!(!m.passed());
    // Relative to a bound's size, a negative one's too.
    let m = margins(-3.0, &at_most(-2.0));
    assert_eq!((m.margin, m.relative), (1.0, 0.5));
    // Of a range, the nearer end, relative to its half width.
    let m = margins(1.3, &made(between(0.5, 1.5)));
    assert_eq!((m.margin, m.relative), (1.5 - 1.3, (1.5 - 1.3) / 0.5));
    let m = margins(0.6, &made(between(0.5, 1.5)));
    assert_eq!(m.margin, 0.6 - 0.5);
}

#[test]
fn a_limit_of_no_size_is_relative_to_one() {
    let m = margins(0.25, &at_least(0.0));
    assert_eq!((m.margin, m.relative), (0.25, 0.25));
    let m = margins(0.25, &at_most(-0.0));
    assert_eq!((m.margin, m.relative), (-0.25, -0.25));
    let m = margins(1.0, &made(between(1.0, 1.0)));
    assert_eq!((m.margin, m.relative), (0.0, 0.0));
}

#[test]
fn a_margin_keeps_its_signed_zero() {
    // -0 at a bound of 0: the subtraction's -0, which passes.
    let m = margins(-0.0, &at_least(0.0));
    assert!(m.margin == 0.0 && m.margin.is_sign_negative());
    assert!(m.relative.is_sign_negative());
    assert!(m.passed());
    let m = margins(0.0, &at_least(0.0));
    assert!(m.margin == 0.0 && m.margin.is_sign_positive());
}

#[test]
fn a_value_at_an_infinite_bound_has_a_margin_of_zero() {
    for (value, limit) in [
        (f64::NEG_INFINITY, at_least(f64::NEG_INFINITY)),
        (f64::INFINITY, at_most(f64::INFINITY)),
        (f64::NEG_INFINITY, made(between(f64::NEG_INFINITY, 0.0))),
    ] {
        let m = margins(value, &limit);
        assert!(m.margin == 0.0 && m.margin.is_sign_positive(), "{limit:?}");
        assert!(m.passed());
    }
    // Infinities of two signs are as far apart as they are.
    let m = margins(f64::NEG_INFINITY, &at_least(f64::INFINITY));
    assert_eq!(m.margin, f64::NEG_INFINITY);
    assert!(m.relative.is_nan());
}

#[test]
fn an_open_range_is_relative_to_its_finite_end() {
    let open = made(between(0.0, f64::INFINITY));
    let m = margins(2.0, &open);
    // Relative to 0, as at_least(0) is: over 1.
    assert_eq!((m.margin, m.relative), (2.0, 2.0));
    let m = margins(-0.1, &open);
    assert_eq!((m.margin, m.relative), (-0.1, -0.1));
    let m = margins(1.0, &made(between(f64::NEG_INFINITY, 4.0)));
    assert_eq!((m.margin, m.relative), (3.0, 0.75));
    // Both ends infinite: half of an infinite width.
    let m = margins(1.0, &made(between(f64::NEG_INFINITY, f64::INFINITY)));
    assert_eq!(m.margin, f64::INFINITY);
    assert!(m.relative.is_nan());
}

#[test]
fn a_value_that_isnt_a_number_fails() {
    for limit in [at_least(1.0), at_most(1.0), made(between(0.0, 1.0))] {
        let m = margins(f64::NAN, &limit);
        assert!(m.margin.is_nan() && m.relative.is_nan());
        assert!(!m.passed());
    }
}

#[test]
fn a_ranges_margin_is_the_first_of_its_ends_unless_the_second_is_less() {
    // A range that no `between` makes, as a message may hold it: its low
    // end isn't a number, so neither is the margin from it, which Python's
    // `min` keeps, as it is first, where `f64::min` would give the other.
    let unmade = Limit {
        kind: Some(Kind::Between(Box::new(Range {
            low: f64::NAN,
            high: 1.0,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert!(margins(0.5, &unmade).margin.is_nan());
    // Of two zeros, the first: 0 from the low end before -0 from the high.
    let zeros = made(between(0.0, -0.0));
    let m = margins(0.0, &zeros);
    assert!(m.margin == 0.0 && m.margin.is_sign_positive());
    let m = margins(-0.0, &made(between(0.0, 0.0)));
    assert!(m.margin == 0.0 && m.margin.is_sign_negative());
}

#[test]
fn an_unset_limit_is_the_range_from_zero_to_zero() {
    let unset = Limit::default();
    let m = margins(0.5, &unset);
    assert_eq!((m.margin, m.relative), (-0.5, -0.5));
}

#[test]
fn a_statistic_is_checked_by_its_bound_towards_the_limit() {
    assert_eq!(bound(0.8, 1.3, &at_most(1.2)), 1.3);
    assert_eq!(bound(0.8, 1.3, &at_least(0.7)), 0.8);
    // A range's nearer end: the lower bound 0.3 above 0.5, the upper 0.2
    // below 1.5.
    assert_eq!(bound(0.8, 1.3, &made(between(0.5, 1.5))), 1.3);
    assert_eq!(bound(0.6, 1.3, &made(between(0.5, 1.5))), 0.6);
    // A tie is the upper's.
    assert_eq!(bound(0.75, 1.25, &made(between(0.5, 1.5))), 1.25);
    // With an infinite end: the upper bound at the open end has a margin of
    // 0, and the lower, below the range, fails, so it is checked.
    let open = made(between(1e290, f64::INFINITY));
    assert_eq!(bound(1e287, f64::INFINITY, &open), 1e287);
    // A bound that isn't a number is nearer failing than any.
    assert!(bound(f64::NAN, 1.3, &made(between(0.5, 1.5))).is_nan());
    assert!(bound(0.8, f64::NAN, &made(between(0.5, 1.5))).is_nan());
}

#[test]
fn of_several_the_one_nearest_failing_is_measured() {
    let values = |xs: &[f64]| xs.iter().map(|x| Figure::Value(*x)).collect::<Vec<_>>();
    let figures = values(&[1.0, 3.0, 2.0, 3.0, 0.5]);
    let most = measure(&figures, &at_most(4.0)).unwrap();
    // The first of the two 3s.
    assert_eq!((most.index, most.value), (1, 3.0));
    assert_eq!(most.margins.margin, 1.0);
    let least = measure(&figures, &at_least(1.0)).unwrap();
    assert_eq!((least.index, least.value), (4, 0.5));
    assert!(!least.margins.passed());
    // 3 is 0.2 below the range's top, 0.5 is 0.5 above its bottom.
    let range = measure(&figures, &made(between(0.0, 3.2))).unwrap();
    assert_eq!(range.index, 1);
    // A value that isn't a number before any, -inf too.
    let nan = measure(
        &values(&[1.0, f64::NEG_INFINITY, f64::NAN, f64::NAN]),
        &at_least(0.0),
    )
    .unwrap();
    assert_eq!(nan.index, 2);
    assert!(nan.value.is_nan() && !nan.margins.passed());
    assert_eq!(measure(&[], &at_least(0.0)), None);
}

#[test]
fn statistics_are_measured_by_the_bounds_that_the_limit_checks() {
    let figures = [
        Figure::Bounds {
            lower: 0.8,
            upper: 1.3,
        },
        Figure::Bounds {
            lower: 0.9,
            upper: 1.25,
        },
    ];
    let upper = measure(&figures, &at_most(1.2)).unwrap();
    assert_eq!((upper.index, upper.value), (0, 1.3));
    let lower = measure(&figures, &at_least(0.85)).unwrap();
    assert_eq!((lower.index, lower.value), (0, 0.8));
    assert_eq!(lower.margins, margins(0.8, &at_least(0.85)));
}
