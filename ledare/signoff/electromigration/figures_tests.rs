// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn matrix(values: &[f64], columns: usize) -> Matrix<'_> {
    Matrix {
        values,
        rows: values.len().checked_div(columns).unwrap_or(0),
        columns,
    }
}

/// A row each of `rows`, as the crate reads a matrix.
fn flat(rows: &[&[f64]]) -> (Vec<f64>, usize) {
    let columns = rows.first().map_or(0, |r| r.len());
    (
        rows.iter().flat_map(|r| r.iter().copied()).collect(),
        columns,
    )
}

/// A current's most and least.
fn peaks(current: &[f64]) -> (f64, f64) {
    let n = current.len();
    let Sums { top, bottom, .. } = sums(
        current,
        &vec![0.0; n],
        &vec![0.0; n.saturating_sub(1)],
        &vec![0.0; n.saturating_sub(1)],
    );
    (top, bottom)
}

/// A small generator of the tests' own, as NumPy's would be: a splitmix.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (u, v) = (self.next().max(1e-300), self.next());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

/// By the trapezoid rule, half of each step on either side of a time,
/// which add up to the period (moved from figures_test.py).
#[test]
fn each_time_s_weight_in_a_period_s_integral() {
    assert_eq!(trapezoid(&[0.0, 1.0, 3.0]), vec![0.5, 1.5, 1.0]);
    assert_eq!(trapezoid(&[2.0, 2.5]), vec![0.25, 0.25]);
}

/// The exact sum rounded once, to even where half-way, as CPython's `fsum`.
#[test]
fn fsum_rounds_the_exact_sum_once() {
    let tiny = 2f64.powi(-53);
    assert_eq!(fsum(&[1e100, 1.0, -1e100]), Some(1.0));
    assert_eq!(fsum(&[0.1; 10]), Some(1.0));
    assert_eq!(fsum(&[1.0, tiny]), Some(1.0));
    assert_eq!(fsum(&[1.0, tiny, tiny * tiny]), Some(1.0 + 2.0 * tiny));
    assert_eq!(fsum(&[1.0, tiny, -tiny * tiny]), Some(1.0));
    assert_eq!(fsum(&[]), Some(0.0));
    assert_eq!(fsum(&[0.0, -0.0]), Some(0.0));
}

/// Each time's exact sum, rounded to the nearest double; None where a
/// product is too small for its error to be a double (moved from
/// figures_test.py's `test_an_exact_sum_rounded_once`).
#[test]
fn an_exact_sum_rounded_once() {
    let mut random = Random(3);
    let coefficients: Vec<f64> = (0..12)
        .map(|_| random.normal() * 10f64.powi((random.next() * 22.0) as i32 - 20))
        .collect();
    let w: Vec<Vec<f64>> = (0..12)
        .map(|_| (0..10).map(|_| random.normal()).collect())
        .collect();
    let row = |k: usize| w[k].as_slice();
    let times: Vec<usize> = (0..10).collect();
    let found = rounded(&coefficients, &row, &times, 10).expect("within the bounds");
    for t in 0..10 {
        let exact: BigInt = (0..12).map(|k| product(coefficients[k], w[k][t])).sum();
        let distance = |v: f64| (scaled(v) - &exact).magnitude().clone();
        let here = distance(found[t]);
        assert!(here <= distance(found[t].next_up()), "time {t}");
        assert!(here <= distance(found[t].next_down()), "time {t}");
    }
    let tiny = [1e-300, 1.0];
    let w = [[1e-300], [1.0]];
    let row = |k: usize| &w[k][..];
    assert_eq!(rounded(&tiny, &row, &[0], 1), None);
}

/// Repeated periods are integrated once; periods differing by one float
/// in their currents or their times are their own (moved from
/// figures_test.py's counts of `_gram`).
#[test]
fn equal_periods_are_integrated_once() {
    let a: [f64; 3] = [0.0, 2.0, -1.0];
    let mut b = a;
    b[1] = b[1].next_up();
    let (w, regions_columns) = flat(&[&a, &a, &a]);
    let (v, _) = flat(&[&a, &b, &a]);
    let times = [0.0, 1.0, 2.0];
    let other_times = [0.0, 1.5, 2.0];
    // The repeated period's currents and times, copies allocated apart, so
    // that periods are alike by their values, not their addresses.
    let (w_again, times_again) = (w.clone(), times.to_vec());
    assert_ne!(w.as_ptr(), w_again.as_ptr());
    let response = [1.0, 2.0, 3.0, -1.0, 1.0, 0.0];
    let periods = [
        Period {
            w: matrix(&w, regions_columns),
            times: &times,
        },
        Period {
            w: matrix(&v, regions_columns),
            times: &times,
        },
        Period {
            w: matrix(&w, regions_columns),
            times: &other_times,
        },
        Period {
            w: matrix(&w_again, regions_columns),
            times: &times_again,
        },
    ];
    let mut seen = Seen::default();
    let found = over_periods_seen(matrix(&response, 3), &periods, &mut seen);
    assert_eq!(found.len(), 4);
    assert_eq!(found[0], found[3]);
    // The repeated period integrated once; one differing by one float in a
    // current, or in a time, apart.
    assert_eq!(seen.periods, 3);
    assert_ne!(found[0], found[1]);
    assert_ne!(found[0], found[2]);
}

/// The figures of a current over a period: its time average's size; its
/// average over the direction with the higher peak; its larger direction's
/// average; and its RMS, also where it changes sign within a step.
#[test]
fn the_figures_of_a_current_over_a_period() {
    let w = [0.0, 2.0, 0.0, -1.0, 0.0];
    let times = [0.0, 1.0, 2.0, 3.0, 4.0];
    let found = over_periods(
        matrix(&[1.0], 1),
        &[Period {
            w: matrix(&w, 5),
            times: &times,
        }],
    );
    let expected = [0.25, 0.5, 0.5, (5.0f64 / 6.0).sqrt()];
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), expected.len(), "{found:?}");
    for (f, e) in found[0].iter().zip(expected) {
        assert!((f - e).abs() <= 1e-15, "{f} {e}");
    }
}

/// Peaks further apart than the product's rounding compare as computed;
/// a row small beside the period's largest, or 0 throughout, is held to
/// its own terms' rounding at each time (moved from figures_test.py).
#[test]
fn peaks_apart_and_small_currents_take_no_exact_arithmetic() {
    let w = [[0.0, 2.0, 0.0], [0.0, 0.0, -1.0]];
    let row = |k: usize| &w[k][..];
    let mut seen = Seen::default();
    for (part, expected) in [([1.0, 1.0], true), ([1.0, -3.0], true)] {
        let current: Vec<f64> = (0..3)
            .map(|t| part[0] * w[0][t] + part[1] * w[1][t])
            .collect();
        assert_eq!(
            higher(&part, &row, &current, peaks(&current), 2.0, &mut seen),
            expected
        );
    }
    let times = 400;
    let mut big = vec![0.0; times];
    big[100] = 1.0;
    let mut small = vec![0.0; times];
    small[200] = 1e-9;
    small[300] = -2e-9;
    let still = vec![0.0; times];
    let w = [big, small, still];
    let row = |k: usize| w[k].as_slice();
    for (part, expected) in [
        ([0.0, 1.0, 0.0], false),
        ([0.0, 0.0, 1.0], true),
        ([0.0; 3], true),
    ] {
        let current: Vec<f64> = (0..times)
            .map(|t| (0..3).map(|k| part[k] * w[k][t]).sum())
            .collect();
        assert_eq!(
            higher(&part, &row, &current, peaks(&current), 1.0, &mut seen),
            expected
        );
    }
    assert_eq!((seen.rounded, seen.exact), (0, 0));
}

/// Rows whose terms cancel exactly at every time, and rows of a residue a
/// few roundings of their terms, compare as exact arithmetic does, from
/// exact sums rounded once, with no sum in integers (moved from
/// figures_test.py).
#[test]
fn cancelled_terms_and_residue_take_no_integers() {
    let times = 48;
    let x: Vec<f64> = (0..times)
        .map(|t| {
            let (a, b) = (3.0 * t as f64 / 47.0, 7.0 * t as f64 / 47.0);
            a.sin() - 0.25 * b.cos()
        })
        .collect();
    let w = [x.clone(), x, vec![0.0; times]];
    let row = |k: usize| w[k].as_slice();
    let mut random = Random(11);
    let mut seen = Seen::default();
    for i in 0..300 {
        let lost = (random.next() * 9.0).floor() * f64::EPSILON;
        let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
        let part = [0.7 * sign, -0.7 * (1.0 + lost) * sign, 0.0];
        let current: Vec<f64> = (0..times)
            .map(|t| (0..3).map(|k| part[k] * w[k][t]).sum())
            .collect();
        let exact: Vec<BigInt> = (0..times)
            .map(|t| (0..3).map(|k| product(part[k], w[k][t])).sum())
            .collect();
        let expected = exact.iter().max().unwrap() >= &-exact.iter().min().unwrap();
        assert_eq!(
            higher(&part, &row, &current, peaks(&current), 1.0, &mut seen),
            expected
        );
    }
    assert_eq!(seen.exact, 0);
    assert!(seen.rounded > 0);
}

/// Which way a current peaks higher is exact arithmetic's answer, whatever
/// the product rounds to within its error bound: the product perturbed by
/// up to the bound at each time, every way (moved from figures_test.py).
#[test]
fn nearly_equal_peaks_compare_as_exact_arithmetic_does() {
    let x: Vec<f64> = [0.0, 0.1, 0.0, 0.0, 0.0, 0.0]
        .iter()
        .map(|v| v / 128.0)
        .collect();
    let y: Vec<f64> = [0.0, 0.0, 0.0, -1.0, -1.0, 0.0]
        .iter()
        .map(|v| v / 128.0)
        .collect();
    let w = [x.clone(), y, x];
    let row = |k: usize| w[k].as_slice();
    let mut random = Random(7);
    let mut seen = Seen::default();
    let spacing = 0.08f64.next_up() - 0.08;
    for middle in [0.08, 0.08 - 4.0 * spacing, 0.08 + spacing] {
        for sign in [1.0, -1.0] {
            let part: Vec<f64> = [0.1, middle, 0.7]
                .iter()
                .map(|v| v * 4096.0 * sign)
                .collect();
            let exact: Vec<BigInt> = (0..6)
                .map(|t| (0..3).map(|k| product(part[k], w[k][t])).sum())
                .collect();
            let expected = exact.iter().max().unwrap() >= &-exact.iter().min().unwrap();
            let bound: Vec<f64> = (0..6)
                .map(|t| {
                    ROUNDING * 4.0 * (0..3).map(|k| part[k].abs() * w[k][t].abs()).sum::<f64>()
                })
                .collect();
            let rounded: Vec<f64> = (0..6)
                .map(|t| (0..3).map(|k| part[k] * w[k][t]).sum())
                .collect();
            // The period's largest entering current, y's 1/128.
            let largest = 1.0 / 128.0;
            for _ in 0..200 {
                let current: Vec<f64> = (0..6)
                    .map(|t| rounded[t] + (2.0 * random.next() - 1.0) * bound[t] / 2.0)
                    .collect();
                assert_eq!(
                    higher(&part, &row, &current, peaks(&current), largest, &mut seen),
                    expected,
                    "{middle} {sign}"
                );
            }
        }
    }
}

/// What a net carries over a period: at each time the larger of what its
/// regions let in and what they draw, averaged, and its most; none without
/// regions.
#[test]
fn what_a_net_carries_over_a_period() {
    let times = [0.0, 1.0, 2.0];
    let (balanced, columns) = flat(&[&[1.0, 1.0, 1.0], &[-1.0, -1.0, -1.0]]);
    assert_eq!(
        period_carried(&times, matrix(&balanced, columns)),
        (1.0, 1.0)
    );
    let (uneven, columns) = flat(&[&[2.0, 0.0, 0.0], &[0.0, 0.0, -1.0]]);
    assert_eq!(
        period_carried(&times, matrix(&uneven, columns)),
        (0.75, 2.0)
    );
    assert_eq!(period_carried(&times, matrix(&[], 3)), (0.0, 0.0));
}

/// A row's average, its averages in each direction, of its size less what
/// the trapezoid rule overstates where its current changes sign within a
/// step, its RMS, and its peaks, NaN where any is: here of weights in
/// seconds, of a period of 4 s.
#[test]
fn a_row_s_sums_in_one_pass() {
    let times = [0.0, 1.0, 2.0, 3.0, 4.0];
    let weights = trapezoid(&times);
    let (steps, thirds) = ([1.0; 4], [1.0; 4]);
    let got = sums(&[0.0, 2.0, 0.0, -1.0, 0.0], &weights, &steps, &thirds);
    let expected = Sums {
        mean: 1.0,
        up: 2.0,
        down: 1.0,
        rms: 10f64.sqrt(),
        top: 2.0,
        bottom: -1.0,
    };
    assert_eq!(got, expected);
    let got = sums(&[1.0, -1.0], &trapezoid(&[0.0, 1.0]), &[1.0], &[1.0 / 3.0]);
    let found = (got.mean, got.up, got.down, got.top, got.bottom);
    assert_eq!(found, (0.0, 0.25, 0.25, 1.0, -1.0));
    let got = sums(&[1.0, f64::NAN], &[0.5, 0.5], &[1.0], &[1.0 / 3.0]);
    assert!(got.top.is_nan() && got.bottom.is_nan());
}

/// A row's sums are the same bits compiled for AVX2 and not, in the same
/// fixed order of running sums, at any scale.
#[test]
fn a_row_s_sums_are_every_processor_s() {
    let mut random = Random(11);
    for n in [1, 2, 3, 5, 8, 13, 100] {
        for size in [1.0, 1e300, 1e-310] {
            let current: Vec<f64> = (0..n).map(|_| (random.next() * 2.0 - 1.0) * size).collect();
            let times: Vec<f64> = (0..n).map(|t| t as f64 * 0.37).collect();
            let weights = trapezoid(&times);
            let steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
            let thirds: Vec<f64> = steps.iter().map(|s| s / 3.0).collect();
            let bits = |s: Sums| [s.mean, s.up, s.down, s.rms, s.top, s.bottom].map(f64::to_bits);
            let got = sums(&current, &weights, &steps, &thirds);
            let plain = sums_of(&current, &weights, &steps, &thirds);
            assert_eq!(bits(got), bits(plain));
        }
    }
}

/// The tile's sums are the same bits however the processor computes them:
/// compiled for AVX2 where it has it, and not, each product rounded and
/// then added in the regions' order, as a row's sum in turn gives them.
#[test]
fn the_tile_s_bits_are_every_processor_s() {
    let mut random = Random(5);
    let (regions, times) = (7, 21);
    let w: Vec<Vec<f64>> = (0..regions)
        .map(|_| (0..times).map(|_| random.normal() * 1e-3).collect())
        .collect();
    let values: Vec<f64> = w.concat();
    let coefficients: Vec<[f64; LANES]> = (0..regions)
        .map(|_| std::array::from_fn(|_| random.normal()))
        .collect();
    let adding: Vec<usize> = (0..regions).collect();
    let mut dispatched = vec![vec![0.0; times]; LANES];
    let mut plain = vec![vec![0.0; times]; LANES];
    tile(
        &mut dispatched,
        LANES,
        &adding,
        &coefficients,
        &values,
        times,
    );
    tile_of(&mut plain, LANES, &adding, &coefficients, &values, times);
    for lane in 0..LANES {
        for t in 0..times {
            let mut sum = 0.0f64;
            for &k in &adding {
                sum += coefficients[k][lane] * w[k][t];
            }
            assert_eq!(dispatched[lane][t].to_bits(), sum.to_bits(), "{lane} {t}");
            assert_eq!(plain[lane][t].to_bits(), sum.to_bits(), "{lane} {t}");
        }
    }
}

/// A row whose regions' currents cancel exactly at every time carries
/// nothing: each of its figures exactly nought, as base's were, the group
/// of noughts held to nought (commit 3ffc6dce8).
#[test]
fn a_row_that_cancels_exactly_is_nought() {
    let w = [1.0, 0.25, 3.0, 0.75];
    let times = [0.0, 0.1];
    let found = over_periods(
        matrix(&[3.0, -1.0], 2),
        &[Period {
            w: matrix(&w, 2),
            times: &times,
        }],
    );
    assert_eq!(found[0], vec![0.0; 4]);
}

/// An exact sum whose partials overflow on the way is no rounding of it:
/// `fsum` refuses it, and the direction is the integers', where the exact
/// current at the first time is -2^970 against +2^969 after.
#[test]
fn an_overflowing_sum_takes_the_integers() {
    let small = 2f64.powi(969);
    assert_eq!(fsum(&[-f64::MAX, -small, -small, f64::MAX]), None);
    let unit = 2f64.powi(512);
    let part = [unit; 4];
    let w = [
        [-f64::MAX / unit, small / unit, 0.0],
        [-small / unit, 0.0, 0.0],
        [-small / unit, 0.0, 0.0],
        [f64::MAX / unit, 0.0, 0.0],
    ];
    let row = |k: usize| &w[k][..];
    let current: Vec<f64> = (0..3)
        .map(|t| (0..4).fold(0.0, |sum, k| sum + part[k] * w[k][t]))
        .collect();
    let mut seen = Seen::default();
    let largest = f64::MAX / unit;
    assert!(!higher(
        &part,
        &row,
        &current,
        peaks(&current),
        largest,
        &mut seen
    ));
}

/// Products that underflow are no exact samples: a current of -1.25 times
/// the least subnormal, which rounds to -1, peaks higher than +1, as the
/// integers say (base's own error, fixed).
#[test]
fn products_that_underflow_compare_exactly() {
    let u = f64::from_bits(1);
    let part = [1.0, 0.25];
    let w = [[u, -u, -u], [0.0, -u, 0.0]];
    let row = |k: usize| &w[k][..];
    let current: Vec<f64> = (0..3)
        .map(|t| (0..2).fold(0.0, |sum, k| sum + part[k] * w[k][t]))
        .collect();
    let mut seen = Seen::default();
    assert!(!higher(
        &part,
        &row,
        &current,
        peaks(&current),
        u,
        &mut seen
    ));
}

/// The figures of one region's current, `w`, at `times`, for an ampere.
fn one_region(w: &[f64], times: &[f64]) -> Vec<f64> {
    let found = over_periods(
        matrix(&[1.0], 1),
        &[Period {
            w: matrix(w, w.len()),
            times,
        }],
    );
    found[0].clone()
}

/// Whether each figure is within a few roundings of `expected`.
fn near(found: &[f64], expected: [f64; 4]) -> bool {
    found
        .iter()
        .zip(expected)
        .all(|(f, e)| (f - e).abs() <= e.abs() * 4.0 * f64::EPSILON)
}

/// A current whose square, or the sum of its step's three, is past a
/// double, has its RMS, and its averages over steps longer than the
/// period's unit: each sample is scaled to near 1 before it's squared.
#[test]
fn large_currents_square_without_overflowing() {
    let found = one_region(&[1e154, 1e154], &[0.0, 0.1]);
    assert!(near(&found, [1e154; 4]), "{found:?}");
    let found = one_region(&[f64::MAX, f64::MAX], &[0.0, 4.0]);
    assert!(near(&found, [f64::MAX; 4]), "{found:?}");
    let found = one_region(&[f64::MAX, -f64::MAX], &[0.0, 1.0]);
    assert!(
        near(
            &found,
            [0.0, f64::MAX / 4.0, f64::MAX / 4.0, f64::MAX / 3f64.sqrt()]
        ),
        "{found:?}"
    );
}

/// A period too short for a third of its step, or half of it, to be a
/// double has its figures: each step's weight is its share of the period.
#[test]
fn a_period_of_the_least_step_has_its_figures() {
    let least = f64::from_bits(1);
    let found = one_region(&[2.0, 2.0], &[0.0, least]);
    assert!(near(&found, [2.0; 4]), "{found:?}");
    let found = one_region(&[2.0, 2.0, 2.0], &[0.0, least, 2.0 * least]);
    assert!(near(&found, [2.0; 4]), "{found:?}");
    let found = one_region(&[least, least], &[0.0, 1.0]);
    assert_eq!(found, vec![least; 4]);
}

// What figures_test.py held figures.py's `over_period`, `over_periods` and
// `period_carried` to through the extension, which went with figures.py
// (proposals/done/layout_in_rust.md, step 16j). Its `figure_limits` case is
// measuring_tests.rs's, where the crate's are.

/// figures_test.py's `_integrated`: the `FIGURES` of each row of
/// `current`, a row of `times.len()` each, linear between `times`, over
/// their period, integrated step by step: a reference for `over_periods`.
fn integrated(current: &[f64], times: &[f64]) -> Vec<f64> {
    let n = times.len();
    let period = times[n - 1] - times[0];
    let mut found = Vec::new();
    for row in current.chunks(n) {
        let (mut mean, mut size, mut square) = (0.0, 0.0, 0.0);
        for k in 0..n - 1 {
            let (a, b, step) = (row[k], row[k + 1], times[k + 1] - times[k]);
            mean += (a + b) / 2.0 * step;
            square += (a * a + a * b + b * b) / 3.0 * step;
            if a * b < 0.0 {
                size += (a * a + b * b) / (2.0 * (a.abs() + b.abs())) * step;
            } else {
                size += (a.abs() + b.abs()) / 2.0 * step;
            }
        }
        let (mean, size, square) = (mean / period, size / period, square / period);
        let up = ((size + mean) / 2.0).max(0.0);
        let down = ((size - mean) / 2.0).max(0.0);
        let most = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let least = row.iter().copied().fold(f64::INFINITY, f64::min);
        let higher = most >= -least;
        found.extend([
            mean.abs(),
            if higher { up } else { down },
            up.max(down),
            square.max(0.0).sqrt(),
        ]);
    }
    found
}

/// `response`, a row each of `regions`, times `w`, a row each of
/// `samples`: each row's current at each time.
fn currents_at(response: &[f64], regions: usize, w: &[f64], samples: usize) -> Vec<f64> {
    let mut found = Vec::new();
    for row in response.chunks(regions.max(1)) {
        for t in 0..samples {
            found.push((0..regions).map(|r| row[r] * w[r * samples + t]).sum());
        }
    }
    found
}

/// Whether `found` is `expected`, each within `atol` + `rtol` of its own
/// size, as NumPy's `assert_allclose` holds it.
fn allclose(found: &[f64], expected: &[f64], rtol: f64, atol: f64) -> bool {
    found.len() == expected.len()
        && found
            .iter()
            .zip(expected)
            .all(|(f, e)| (f - e).abs() <= atol + rtol * e.abs())
}

/// A period of `w`, a row each of its regions, at `times`.
fn period_of<'a>(w: &'a [f64], times: &'a [f64]) -> Period<'a> {
    Period {
        w: matrix(w, times.len()),
        times,
    }
}

/// figures_test.py's `test_the_figures_of_a_current_over_a_period`, but its
/// first figures, `the_figures_of_a_current_over_a_period`'s: a current
/// that changes sign at the middle of its one step; a tall short pulse one
/// way and a long low current the other, whose higher peak, not its larger
/// average, chooses the direction; and two regions' currents, a wire
/// carrying their difference.
#[test]
fn the_figures_of_currents_over_their_periods() {
    let one = [1.0];
    let found = over_periods(matrix(&one, 1), &[period_of(&[1.0, -1.0], &[0.0, 1.0])]);
    assert!(
        allclose(
            &found[0],
            &[0.0, 0.25, 0.25, (1.0f64 / 3.0).sqrt()],
            1e-7,
            1e-15
        ),
        "{found:?}"
    );
    let w = [0.0, 4.0, 0.0, -1.0, -1.0, -1.0, 0.0];
    let times = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0];
    let found = over_periods(matrix(&one, 1), &[period_of(&w, &times)]);
    assert!(
        allclose(&found[0][..3], &[0.2, 0.4, 0.6], 1e-7, 0.0),
        "{found:?}"
    );
    let response = [1.0, -1.0, 2.0, 0.0];
    let w = [1.0, 1.0, 1.0, 1.0];
    let found = over_periods(matrix(&response, 2), &[period_of(&w, &[0.0, 1.0])]);
    assert!(
        allclose(
            &found[0],
            &[0.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0],
            1e-7,
            0.0
        ),
        "{found:?}"
    );
}

/// Over several periods together, each period's figures are those that
/// integrating each row's current step by step gives, from its values at
/// either end of each step: of 40 rows of the currents of 3 regions, over
/// periods of their own times, one with a step of no length, currents that
/// change sign within steps; and each the figures of its period alone
/// (`test_the_figures_over_several_periods`, its draws this generator's).
#[test]
fn the_figures_over_several_periods() {
    let mut random = Random(7);
    let response: Vec<f64> = (0..40 * 3).map(|_| random.normal()).collect();
    let mut drawn: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    for length in [9usize, 14, 2] {
        let mut times = Vec::new();
        let mut at = 0.0;
        for _ in 0..length {
            at += 0.5 + random.next();
            times.push(at);
        }
        if length > 2 {
            times[4] = times[3];
        }
        let w: Vec<f64> = (0..3 * length).map(|_| random.normal()).collect();
        drawn.push((w, times));
    }
    let periods: Vec<Period<'_>> = drawn.iter().map(|(w, t)| period_of(w, t)).collect();
    let found = over_periods(matrix(&response, 3), &periods);
    assert_eq!(found.len(), 3);
    for (k, ((w, times), figures)) in drawn.iter().zip(&found).enumerate() {
        let expected = integrated(&currents_at(&response, 3, w, times.len()), times);
        assert!(allclose(figures, &expected, 1e-12, 1e-15), "period {k}");
        let alone = over_periods(matrix(&response, 3), &[period_of(w, times)]);
        assert!(
            allclose(&alone[0], figures, 1e-12, 1e-15),
            "period {k} alone"
        );
    }
}

/// Repeated current histories and repeated periods give each period's
/// figures in the given order, those of its own integral
/// (`test_duplicate_regions_and_periods_are_integrated_once`; that the
/// crate integrates each distinct period once is
/// `equal_periods_are_integrated_once`'s).
#[test]
fn repeated_regions_and_periods_keep_their_order() {
    let mut random = Random(17);
    let response: Vec<f64> = (0..7 * 5).map(|_| random.normal()).collect();
    let regions = [0, 1, 0, 2, 0];
    let pick = |rows: &[f64], samples: usize| -> Vec<f64> {
        regions
            .iter()
            .flat_map(|&r| rows[r * samples..(r + 1) * samples].to_vec())
            .collect()
    };
    let a_rows: Vec<f64> = (0..3 * 9).map(|_| random.normal()).collect();
    let b_rows: Vec<f64> = (0..3 * 6).map(|_| random.normal()).collect();
    let (a, b) = (pick(&a_rows, 9), pick(&b_rows, 6));
    let ta: Vec<f64> = (0..9).map(f64::from).collect();
    let tb: Vec<f64> = (0..6).map(f64::from).collect();
    // The repeated periods' currents and times, copies allocated apart, as
    // base's were.
    let (a_again, ta_again, b_again, tb_again) = (a.clone(), ta.clone(), b.clone(), tb.clone());
    let periods = [
        period_of(&a, &ta),
        period_of(&b, &tb),
        period_of(&a_again, &ta_again),
        period_of(&b_again, &tb_again),
    ];
    let found = over_periods(matrix(&response, 5), &periods);
    assert_eq!(found.len(), periods.len());
    for (k, (period, figures)) in periods.iter().zip(&found).enumerate() {
        let samples = period.times.len();
        let expected = integrated(
            &currents_at(&response, 5, period.w.values, samples),
            period.times,
        );
        assert!(allclose(figures, &expected, 1e-12, 1e-15), "period {k}");
    }
}

/// Regions that match in one period but differ by even one float in
/// another don't share their response coefficients
/// (`test_regions_must_match_exactly_at_every_period`).
#[test]
fn regions_must_match_exactly_at_every_period() {
    let row = [0.0, 2.0, -1.0];
    let a: Vec<f64> = row.repeat(3);
    let mut b = a.clone();
    b[3 + 1] = b[3 + 1].next_up();
    let response = [1.0, 2.0, 3.0, -1.0, 1.0, 0.0];
    let times = [0.0, 1.0, 2.0];
    let periods = [period_of(&a, &times), period_of(&b, &times)];
    let found = over_periods(matrix(&response, 3), &periods);
    for (k, (period, figures)) in periods.iter().zip(&found).enumerate() {
        let expected = integrated(&currents_at(&response, 3, period.w.values, 3), &times);
        assert!(allclose(figures, &expected, 1e-12, 1e-15), "period {k}");
    }
}

/// Regrouping coefficients can turn unequal peaks into a tie, but the two
/// directions' averages can differ enough to hide a failure: the original
/// peak comparison is kept, for either sign and either direction having
/// the larger peak. The figures that don't depend on the direction are
/// held to the reference, and the bidirectional figure to exact
/// arithmetic's direction; against gf180mcuD's m1 limits at 125 °C, 0.67
/// mA per um steady and 1.0 bidirectional, which measuring_tests.rs's
/// `the_limits_that_each_pdk_holds_a_current_to` holds
/// (`test_grouping_preserves_the_direction_of_nearly_equal_peaks`).
#[test]
fn grouping_preserves_the_direction_of_nearly_equal_peaks() {
    let x: Vec<f64> = [0.0, 0.1, 0.0, 0.0, 0.0, 0.0]
        .iter()
        .map(|v| v / 128.0)
        .collect();
    let y: Vec<f64> = [0.0, 0.0, 0.0, -1.0, -1.0, 0.0]
        .iter()
        .map(|v| v / 128.0)
        .collect();
    let w: Vec<f64> = [x.clone(), y, x].concat();
    let times: Vec<f64> = [0.0, 1.0, 2.0, 2.5, 4.0, 4.5]
        .iter()
        .map(|t| t * 1e-9)
        .collect();
    let (steady, bidirectional_limit) = (0.67, 1.0);
    let spacing = 0.08f64.next_up() - 0.08;
    for (middle, bidirectional) in [
        (0.08, 1.1377777777777778),
        (0.08 - 4.0 * spacing, 0.5688888888888889),
    ] {
        for sign in [1.0, -1.0] {
            let response: Vec<f64> = [0.1, middle, 0.7]
                .iter()
                .map(|r| r * 4096.0 * sign)
                .collect();
            let found = over_periods(
                matrix(&response, 3),
                &[period_of(&w, &times), period_of(&w, &times)],
            );
            let expected = integrated(&currents_at(&response, 3, &w, times.len()), &times);
            for figures in &found {
                for k in [0, 2, 3] {
                    assert!(
                        allclose(&[figures[k]], &[expected[k]], 1e-12, 0.0),
                        "{middle} {sign}: figure {k}"
                    );
                }
                // To seven places, as `assertAlmostEqual` held it.
                assert!(
                    (figures[1] - bidirectional).abs() < 5e-8,
                    "{middle} {sign}: {}",
                    figures[1]
                );
                let ratio = (figures[0] / steady).max(figures[1] / bidirectional_limit);
                assert_eq!(ratio > 1.0, middle == 0.08, "{middle} {sign}");
            }
        }
    }
}

/// Peaks that tie in exact arithmetic, though the computed ones don't: the
/// direction is the positive one, whose average is 1.375, not the computed
/// negative one's 0.875, which would pass gf180mcuD's m1 bidirectional limit
/// of 1.0 where the steady figure, 0.5, is within its 0.67 (commit 7f988ccf8).
#[test]
fn peaks_tied_exactly_take_the_positive_direction() {
    let h = 2f64.powi(-53);
    let w = [1.0, 1.0, -h, h, h, -h, h, h, -1.0];
    let times = [0.0, 0.125, 1.0];
    let found = over_periods(matrix(&[4.0, 4.0, 4.0], 3), &[period_of(&w, &times)]);
    assert_eq!(found[0].len(), 4, "{found:?}");
    let (steady, bidirectional) = (found[0][0], found[0][1]);
    assert!(
        (steady - 0.5).abs() < 1e-12 && (bidirectional - 1.375).abs() < 1e-12,
        "{found:?}"
    );
    assert!((steady / 0.67).max(bidirectional / 1.0) > 1.0);
}

/// Periods are alike only where both their currents and their times are
/// (`test_periods_must_match_both_currents_and_time_samples`).
#[test]
fn periods_must_match_both_currents_and_time_samples() {
    let a = [0.0_f64, 2.0, 1.0];
    let mut b = a;
    b[1] = b[1].next_up();
    let (ta, tb) = ([0.0, 0.25, 1.0], [0.0, 0.75, 1.0]);
    let periods = [
        period_of(&a, &ta),
        period_of(&a, &tb),
        period_of(&b, &ta),
        period_of(&a, &ta),
    ];
    let found = over_periods(matrix(&[1.0], 1), &periods);
    for (k, (period, figures)) in periods.iter().zip(&found).enumerate() {
        let expected = integrated(period.w.values, period.times);
        assert!(allclose(figures, &expected, 1e-12, 1e-15), "period {k}");
    }
    assert_ne!(found[0][0], found[1][0]);
}

/// No cross-section or cut gives each period no figure, whatever its
/// currents and times; no period, none; and regions that carry nothing,
/// each row's figures nought (`test_no_cross_sections_or_cuts`,
/// `test_no_rows_and_times_of_another_rank`'s first, `test_no_periods`,
/// `test_no_regions_carrying_current`).
#[test]
fn no_rows_no_periods_and_no_regions() {
    let none = Matrix {
        values: &[],
        rows: 0,
        columns: 2,
    };
    let found = over_periods(none, &[period_of(&[1.0; 6], &[0.0, 1.0, 2.0])]);
    assert_eq!(found, [Vec::<f64>::new()]);
    let none = Matrix {
        values: &[],
        rows: 0,
        columns: 1,
    };
    let found = over_periods(
        none,
        &[Period {
            w: Matrix {
                values: &[],
                rows: 1,
                columns: 0,
            },
            times: &[],
        }],
    );
    assert_eq!(found, [Vec::<f64>::new()]);
    assert!(over_periods(matrix(&[1.0; 6], 3), &[]).is_empty());
    let unconnected = Matrix {
        values: &[],
        rows: 2,
        columns: 0,
    };
    let empty = |samples: usize| Matrix {
        values: &[],
        rows: 0,
        columns: samples,
    };
    let (t3, t4) = ([0.0, 1.0, 2.0], [0.0, 1.0, 2.0, 3.0]);
    let found = over_periods(
        unconnected,
        &[
            Period {
                w: empty(3),
                times: &t3,
            },
            Period {
                w: empty(4),
                times: &t4,
            },
            Period {
                w: empty(3),
                times: &t3,
            },
        ],
    );
    assert_eq!(found.len(), 3);
    for figures in &found {
        assert_eq!(figures, &vec![0.0; 2 * 4]);
    }
}

/// The single-period fast path skips bit-key deduplication while producing the
/// exact same figures and `Seen` counts as multi-period integration.
#[test]
fn single_period_fast_path_matches_multi_period_bit_for_bit() {
    let w = [0.0, 2.0, -1.5, 0.5, 1.0, -2.0, 0.25, 0.0];
    let times = [0.0, 1.0, 2.0, 3.0];
    let response = [1.0, -0.5, 0.25, 2.0, -1.0, 0.75, 0.0, 1.0, 0.5, -0.25];
    let p = period_of(&w, &times);
    let mut seen_single = Seen::default();
    let single = over_periods_seen(matrix(&response, 2), &[p], &mut seen_single);
    let mut seen_dup = Seen::default();
    let dup = over_periods_seen(matrix(&response, 2), &[p, p], &mut seen_dup);
    assert_eq!(seen_single, seen_dup);
    assert_eq!(seen_single.periods, 1);
    assert_eq!(single.len(), 1);
    assert_eq!(
        single[0].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        dup[0].iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
}

/// Weighted `period_carried_weighted` matches `period_carried` on expanded
/// repeated rows across power-of-two and odd multiplicities, handles zero
/// multiplicities without `0 * inf -> NaN`, and preserves empty/NaN behavior.
#[test]
fn period_carried_weighted_matches_repeated_rows() {
    let times = [0.0, 1.0, 3.0, 4.0];
    let g0 = [1.25, -0.5, 2.0, -1.0];
    let g1 = [-0.75, 1.5, -0.25, 0.5];
    let g2 = [0.0, 0.0, 0.0, 0.0];
    let mults = [4usize, 3, 2];
    let mut expanded = Vec::new();
    for (row, &m) in [g0, g1, g2].iter().zip(&mults) {
        for _ in 0..m {
            expanded.extend_from_slice(row);
        }
    }
    let compact: Vec<f64> = [g0, g1, g2].into_iter().flatten().collect();
    let expected = period_carried(&times, matrix(&expanded, times.len()));
    let got = period_carried_weighted(&times, matrix(&compact, times.len()), &mults);
    assert!(
        allclose(&[got.0, got.1], &[expected.0, expected.1], 1e-14, 0.0),
        "weighted={got:?} expected={expected:?}"
    );

    // Multiplicity 0 skips rows cleanly even when a row holds infinity, and
    // NaN samples are ignored just as `period_carried` ignores them.
    let with_special = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        1.0,
        2.0,
        -3.0,
        f64::NAN,
        4.0,
    ];
    let got_special = period_carried_weighted(&times, matrix(&with_special, times.len()), &[0, 2]);
    let exp_special = period_carried(
        &times,
        matrix(
            &[2.0, -3.0, f64::NAN, 4.0, 2.0, -3.0, f64::NAN, 4.0],
            times.len(),
        ),
    );
    assert_eq!(got_special.0.to_bits(), exp_special.0.to_bits());
    assert_eq!(got_special.1.to_bits(), exp_special.1.to_bits());
    assert_eq!(
        period_carried_weighted(&times, matrix(&[], times.len()), &[]),
        (0.0, 0.0)
    );
    assert_eq!(
        period_carried_weighted(&times, matrix(&g0, times.len()), &[0]),
        (0.0, 0.0)
    );

    // Exact-order `period_carried_indexed` matches `period_carried` bit-for-bit
    // even at the 1 pA cutoff where `6.0 * v` rounds below 1e-12 while six
    // sequential additions reach 1e-12.
    let v = 1.666_666_666_666_666_5e-13_f64;
    let t2 = [0.0, 1.0];
    let rep = [v, v];
    let six_expanded = [v; 12];
    let seq = period_carried(&t2, matrix(&six_expanded, 2));
    let weighted = period_carried_weighted(&t2, matrix(&rep, 2), &[6]);
    let indexed = period_carried_indexed(&t2, matrix(&rep, 2), &[0; 6]);
    assert!(
        seq.1 >= 1e-12 && weighted.1 < 1e-12,
        "seq={seq:?} weighted={weighted:?}"
    );
    assert_eq!(indexed.0.to_bits(), seq.0.to_bits());
    assert_eq!(indexed.1.to_bits(), seq.1.to_bits());
}

#[test]
fn over_periods_checked_flags_near_tie_and_certifies_clear_or_symmetric_rows() {
    // Grouped coefficient 5000.0 vs singleton 1e6/600 with opposing waveforms
    // `[1, 1, 0, 0, 0]` and `[0, 0, -3, -3, 0]`: nearly tied peaks with
    // distinct directional averages must be flagged uncertain, while a clear
    // asymmetric row and a row without a bidirectional limit stay certified.
    let times = [0.0, 5.0, 6.0, 8.0, 10.0];
    let w = [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.0, -3.0, 0.0];
    let r = 1e6 / 600.0;
    let resp = [
        5000.0, r, // row 0: near-tie peak with distinct up vs down -> uncertain
        6000.0, r, // row 1: clear positive peak -> certified
        5000.0, r, // row 2: no bidirectional limit (None) -> skipped / certified
    ];
    let certs = [
        Some(PeakCert {
            row_scale: 4.0 * r,
            bi_limit: 1.0,
        }),
        Some(PeakCert {
            row_scale: 4.0 * r,
            bi_limit: 1.0,
        }),
        None,
    ];
    let mut uncertain = [false; 3];
    let _ = over_periods_checked(
        matrix(&resp, 2),
        &[period_of(&w, &times)],
        &certs,
        &mut uncertain,
    );
    assert_eq!(uncertain, [true, false, false]);

    // Large-scale cancellation case: huge `row_scale * largest` (1e13) must
    // NOT mask an `up = 1.3125 > 1.0` vs `down = 0.8125 < 1.0` limit crossing!
    let scale = 0.5e-3;
    let w_cancel = [
        scale,
        scale,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -3.0 * scale,
        -3.0 * scale,
        0.0,
    ];
    let resp_cancel = [5000.0, r];
    let certs_cancel = [Some(PeakCert {
        row_scale: 1e16, // huge scale relative to `up - down = 0.5`
        bi_limit: 1.0,
    })];
    let mut uncertain_cancel = [false; 1];
    let _ = over_periods_checked(
        matrix(&resp_cancel, 2),
        &[period_of(&w_cancel, &times)],
        &certs_cancel,
        &mut uncertain_cancel,
    );
    assert_eq!(
        uncertain_cancel,
        [true],
        "large cancellation scale must never skip peak-direction fallback"
    );
}

/// Naive unfused reference for `sums_of` using the exact same `RUNNING = 4`
/// accumulation order so tests can verify bit-exactness of the unipolar fast
/// path and chunk-level crossing branch hoisting across all edge cases.
fn reference_sums(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    let joined = |v: [f64; RUNNING]| (v[0] + v[1]) + (v[2] + v[3]);
    let (mut top, mut bottom) = ([f64::NEG_INFINITY; RUNNING], [f64::INFINITY; RUNNING]);
    let mut nan = [false; RUNNING];
    for (t, &c) in current.iter().enumerate() {
        let k = t % RUNNING;
        top[k] = if c > top[k] { c } else { top[k] };
        bottom[k] = if c < bottom[k] { c } else { bottom[k] };
        nan[k] |= c.is_nan();
    }
    let (top, bottom) = if nan.iter().any(|&n| n) {
        (f64::NAN, f64::NAN)
    } else {
        (
            top.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            bottom.iter().copied().fold(f64::INFINITY, f64::min),
        )
    };
    let (shrink, grow) = scale(maximum(top, -bottom));
    let (mut size, mut mean, mut squares, mut over) = (
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
    );
    for (t, (&c, &w)) in current.iter().zip(weights).enumerate() {
        let k = t % RUNNING;
        let s = c * shrink;
        size[k] += s.abs() * w;
        mean[k] += s * w;
    }
    for (s, (&step, &third)) in steps.iter().zip(thirds).enumerate() {
        let k = s % RUNNING;
        let a = current[s] * shrink;
        let b = current[s + 1] * shrink;
        squares[k] += (a * a + a * b + b * b) * third;
        let across = -(a * b);
        over[k] += if across > 0.0 {
            across / (a.abs() + b.abs()) * step
        } else {
            0.0
        };
    }
    let (size, scaled) = (joined(size) - joined(over), joined(mean));
    Sums {
        mean: scaled * grow,
        up: maximum((size + scaled) / 2.0, 0.0) * grow,
        down: maximum((size - scaled) / 2.0, 0.0) * grow,
        rms: maximum(joined(squares), 0.0).sqrt() * grow,
        top,
        bottom,
    }
}

#[test]
fn sums_unipolar_and_bipolar_vectorized_match_reference_bit_for_bit() {
    let bits = |s: Sums| [s.mean, s.up, s.down, s.rms, s.top, s.bottom].map(f64::to_bits);
    let check = |label: &str, current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]| {
        let got = sums(current, weights, steps, thirds);
        let expected = reference_sums(current, weights, steps, thirds);
        assert_eq!(
            bits(got),
            bits(expected),
            "{label}: got={got:?} expected={expected:?}"
        );
    };

    let mut random = Random(99);
    for n in [0usize, 1, 2, 3, 4, 5, 7, 8, 9, 17, 65] {
        let times: Vec<f64> = (0..n).map(|t| t as f64 * 0.25).collect();
        let steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
        let thirds: Vec<f64> = steps.iter().map(|s| s / 3.0).collect();
        let weights = if n == 0 {
            Vec::new()
        } else {
            trapezoid(&times)
        };

        for scale_v in [1.0, 1e300, 1e-310] {
            let pos: Vec<f64> = (0..n)
                .map(|i| {
                    if i % 5 == 0 {
                        0.0
                    } else {
                        random.next() * scale_v
                    }
                })
                .collect();
            check("pos", &pos, &weights, &steps, &thirds);

            let neg: Vec<f64> = (0..n)
                .map(|i| {
                    if i % 5 == 0 {
                        -0.0
                    } else {
                        -random.next() * scale_v
                    }
                })
                .collect();
            check("neg", &neg, &weights, &steps, &thirds);

            let bip: Vec<f64> = (0..n)
                .map(|_| (random.next() * 2.0 - 1.0) * scale_v)
                .collect();
            check("bipolar", &bip, &weights, &steps, &thirds);
        }

        // Single crossing in every lane position (0..4).
        if n >= 6 {
            for flip_at in 0..4 {
                let mut cur = vec![1.0; n];
                cur[flip_at + 1] = -2.0;
                check("single_cross", &cur, &weights, &steps, &thirds);
            }
        }
    }

    // Signed zeros, negative weights, Inf, and NaN edge cases.
    check(
        "neg_zeros",
        &[-0.0; 6],
        &[0.2; 6],
        &[0.2; 5],
        &[0.2 / 3.0; 5],
    );
    check(
        "neg_weights_unipolar",
        &[-1.0, -2.0, -3.0, -4.0, -5.0],
        &[1.0, -0.5, 0.25, -0.125, 0.5],
        &[1.0; 4],
        &[1.0 / 3.0; 4],
    );
    check(
        "inf_sample",
        &[1.0, f64::INFINITY, 2.0, 3.0, 4.0],
        &[0.2; 5],
        &[0.25; 4],
        &[0.25 / 3.0; 4],
    );
    check(
        "nan_sample",
        &[1.0, 2.0, f64::NAN, 3.0, 4.0],
        &[0.2; 5],
        &[0.25; 4],
        &[0.25 / 3.0; 4],
    );
    check(
        "nan_weights_unipolar",
        &[1.0, 2.0, 3.0, 4.0, 5.0],
        &[0.2, f64::NAN, 0.2, 0.2, 0.2],
        &[0.25; 4],
        &[0.25 / 3.0; 4],
    );
}

/// `PreparedResponse` deduplicates bit-identical rows, skips all-zero rows and
/// period-inactive regions, preserves exact `Seen` counts (`accurate`, `rounded`,
/// `exact`) and `PeakCert` flags on duplicate/zero rows, and falls back to dense
/// evaluation on non-finite responses or periods.
#[test]
fn prepared_response_dedup_tiles_and_fallback_match_dense_bit_for_bit() {
    let times: Vec<f64> = (0..25).map(|t| t as f64 * 0.1).collect();
    let mut random = Random(17);
    let r0: Vec<f64> = (0..25).map(|_| random.normal()).collect();
    let r1 = vec![0.0; 25]; // inactive in period 0
    let r2: Vec<f64> = (0..25).map(|_| random.next() * 2.0).collect(); // unipolar
    let r3 = r0.clone(); // identical to r0 for exact cancellation rows
    let w0: Vec<f64> = [&r0, &r1, &r2, &r3]
        .into_iter()
        .flatten()
        .copied()
        .collect();
    let w1: Vec<f64> = [&r1, &r2, &r0, &r1]
        .into_iter()
        .flatten()
        .copied()
        .collect();

    // 9 rows: 2 zero rows, 3 duplicate single-region rows, 2 duplicate exact-
    // cancellation rows, and 2 distinct multi-region rows.
    let resp: Vec<f64> = [
        [0.0, 0.0, 0.0, 0.0],     // row 0: zero
        [1.25, 0.0, 0.0, 0.0],    // row 1: single region 0
        [0.0, 0.0, 0.0, 0.0],     // row 2: zero
        [1.25, 0.0, 0.0, 0.0],    // row 3: dup of row 1
        [0.7, 0.0, 0.0, -0.7],    // row 4: exact cancellation (accurate + rounded)
        [0.7, 0.0, 0.0, -0.7],    // row 5: dup of row 4
        [0.0, 3.0, 0.0, 0.0],     // row 6: inactive in period 0, active in period 1
        [0.5, -0.25, 2.0, 0.125], // row 7: dense
        [1.25, 0.0, 0.0, 0.0],    // row 8: dup of row 1
    ]
    .into_iter()
    .flatten()
    .collect();
    let mat = matrix(&resp, 4);
    let prepared = PreparedResponse::new(mat);
    assert_eq!(prepared.unique_nonzero_rows(), 4);

    let periods = [period_of(&w0, &times), period_of(&w1, &times)];
    let mut seen_prep = Seen::default();
    let got = prepared.over_periods_core(&periods, &mut seen_prep, None);

    // Compare bit-for-bit against `integrated_dense_period` (including `Seen`).
    let mut seen_dense = Seen::default();
    for (p_idx, period) in periods.iter().enumerate() {
        seen_dense.periods += 1;
        let prep = PeriodPrep::of(period, 4, true);
        let dense = integrated_dense_period(
            mat,
            period,
            &prep.weights,
            &prep.steps,
            &prep.thirds,
            prep.largest,
            &prep.largest_of,
            &prep.finite,
            &mut seen_dense,
            None,
        );
        let got_bits: Vec<u64> = got[p_idx].iter().map(|v| v.to_bits()).collect();
        let dense_bits: Vec<u64> = dense.iter().map(|v| v.to_bits()).collect();
        assert_eq!(got_bits, dense_bits, "period {p_idx} mismatch");
    }
    assert_eq!(seen_prep, seen_dense, "Seen counts must match dense");

    // PeakCert on duplicate rows with DIFFERENT per-row certs must certify each
    // original row independently!
    let certs = [
        Some(PeakCert {
            row_scale: 1e16,
            bi_limit: 1.0,
        }), // row 0 (zero, huge scale) -> uncertain
        Some(PeakCert {
            row_scale: 1e16,
            bi_limit: 1.0,
        }), // row 1 (dup) -> uncertain
        Some(PeakCert {
            row_scale: 1.0,
            bi_limit: 1.0,
        }), // row 2 (zero, small scale) -> certified
        Some(PeakCert {
            row_scale: 1.0,
            bi_limit: 1.0,
        }), // row 3 (dup of row 1, small scale)
        None,
        None,
        Some(PeakCert {
            row_scale: 1e16,
            bi_limit: 1.0,
        }), // row 6 (inactive in p0, huge scale)
        None,
        None,
    ];
    let mut unc_prep = vec![false; 9];
    let _ = prepared.over_periods_checked(&periods, &certs, &mut unc_prep);
    let mut unc_dense = vec![false; 9];
    for period in &periods {
        let prep = PeriodPrep::of(period, 4, true);
        let _ = integrated_dense_period(
            mat,
            period,
            &prep.weights,
            &prep.steps,
            &prep.thirds,
            prep.largest,
            &prep.largest_of,
            &prep.finite,
            &mut Seen::default(),
            Some((&certs, &mut unc_dense)),
        );
    }
    assert_eq!(
        unc_prep, unc_dense,
        "PeakCert flags must match dense per original row"
    );

    // Non-finite response, non-finite period, and non-monotonic period all fall
    // back cleanly to dense evaluation.
    let mut nan_resp = resp.clone();
    nan_resp[4] = f64::NAN;
    let nan_mat = matrix(&nan_resp, 4);
    let nan_got = PreparedResponse::new(nan_mat).over_period(periods[0]);
    let prep0 = PeriodPrep::of(&periods[0], 4, false);
    let nan_dense = integrated_dense_period(
        nan_mat,
        &periods[0],
        &prep0.weights,
        &prep0.steps,
        &prep0.thirds,
        prep0.largest,
        &prep0.largest_of,
        &prep0.finite,
        &mut Seen::default(),
        None,
    );
    assert_eq!(
        nan_got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        nan_dense.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );

    let mut nan_w = w0.clone();
    nan_w[7] = f64::NAN;
    let nan_period = period_of(&nan_w, &times);
    let nan_p_got = prepared.over_period(nan_period);
    let prep_nan = PeriodPrep::of(&nan_period, 4, true);
    let nan_p_dense = integrated_dense_period(
        mat,
        &nan_period,
        &prep_nan.weights,
        &prep_nan.steps,
        &prep_nan.thirds,
        prep_nan.largest,
        &prep_nan.largest_of,
        &prep_nan.finite,
        &mut Seen::default(),
        None,
    );
    assert_eq!(
        nan_p_got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        nan_p_dense.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );

    let mut nonmono_times = times.clone();
    nonmono_times.swap(4, 5);
    let nonmono_period = period_of(&w0, &nonmono_times);
    let nonmono_got = prepared.over_period(nonmono_period);
    let prep_nm = PeriodPrep::of(&nonmono_period, 4, true);
    assert!(!prep_nm.well_formed);
    let nonmono_dense = integrated_dense_period(
        mat,
        &nonmono_period,
        &prep_nm.weights,
        &prep_nm.steps,
        &prep_nm.thirds,
        prep_nm.largest,
        &prep_nm.largest_of,
        &prep_nm.finite,
        &mut Seen::default(),
        None,
    );
    assert_eq!(
        nonmono_got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        nonmono_dense
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
}

/// `PreparedResponse::over_period_pruned` seeds per-layer winners on period 0,
/// prunes strictly dominated interior rows, retains over-limit rows and
/// earliest active rows for `by_layer` ordering, and matches unpruned figures
/// bit-for-bit on every surviving row.
#[test]
fn over_period_pruned_seeds_prunes_and_preserves_over_limit_and_ordering() {
    let times = [0.0, 1.0, 2.0, 3.0, 4.0];
    let w = [
        0.0, 2.0, 0.0, -1.0, 0.0, // region 0
        0.0, -0.5, 1.0, 0.0, 0.0, // region 1
    ];
    let period = period_of(&w, &times);
    // 8 rows on 2 layers (layer 0: rows 0..5, layer 1: rows 5..8):
    // - row 0: tiny positive current (earliest active row of layer 0 -> kept!)
    // - row 1: tiny dominated row (after row 0 -> PRUNED!)
    // - row 2: over-limit row (1.5x limit, below layer worst 10x -> kept!)
    // - row 3: layer 0 worst (10x limit -> seeded & kept!)
    // - row 4: zero row (PRUNED!)
    // - row 5: layer 1 worst (seeded & kept!)
    // - row 6: layer 1 dominated row (PRUNED!)
    // - row 7: layer 1 near-tie with row 5 (within PRUNE_MARGIN -> kept!)
    let resp: Vec<f64> = [
        [0.01, 0.0],
        [0.01, 0.0],
        [4.0, 0.0],
        [20.0, 0.0],
        [0.0, 0.0],
        [0.0, 10.0],
        [0.0, 0.1],
        [0.0, 9.9995],
    ]
    .into_iter()
    .flatten()
    .collect();
    let row_layer = [0u32, 0, 0, 0, 0, 1, 1, 1];
    let row_limits: Vec<f64> = [1.0, 1.0, 1.0, 1.0].repeat(8);
    let spec = PruneTileSpec {
        global_row_start: 0,
        n_sec_in_tile: 8,
        row_layer: &row_layer,
        row_limits: &row_limits,
        row_scales: None,
    };
    let mat = matrix(&resp, 2);
    let prepared = PreparedResponse::new(mat);
    let dense = prepared.over_period(period);
    let mut bounds = PruneBounds::new(2);
    let pruned = prepared.over_period_pruned(period, &spec, &mut bounds, None);
    let PrunedPeriod::Sparse { rows, values } = pruned else {
        panic!("well-formed period must use sparse pruned output");
    };
    let kept_indices: std::collections::HashSet<usize> = rows.iter().map(|&r| r as usize).collect();
    assert!(
        kept_indices.contains(&0),
        "earliest active row 0 must be kept"
    );
    assert!(kept_indices.contains(&2), "over-limit row 2 must be kept");
    assert!(
        kept_indices.contains(&3),
        "layer 0 worst row 3 must be kept"
    );
    assert!(
        kept_indices.contains(&5),
        "layer 1 worst row 5 must be kept"
    );
    assert!(
        kept_indices.contains(&7),
        "layer 1 near-tie row 7 must be kept"
    );
    assert!(!kept_indices.contains(&4), "zero row 4 should be pruned");
    assert!(
        !kept_indices.contains(&6),
        "dominated row 6 should be pruned"
    );
    assert!(bounds.layer_pruned[0] && bounds.layer_pruned[1]);
    assert_eq!(bounds.layer_earliest_active, [0, 5]);
    // Every evaluated row matches dense bit-for-bit.
    for (&r, figs) in rows.iter().zip(values) {
        let r = r as usize;
        let off = r * FIGURES;
        assert_eq!(
            figs.map(f64::to_bits),
            [
                dense[off].to_bits(),
                dense[off + 1].to_bits(),
                dense[off + 2].to_bits(),
                dense[off + 3].to_bits(),
            ],
            "row {r} mismatch"
        );
    }
    // Second identical period can now also prune row 1 (since layer 0 earliest
    // active is 0 and layer_best_key is already high!).
    let pruned2 = prepared.over_period_pruned(period, &spec, &mut bounds, None);
    let PrunedPeriod::Sparse { rows: rows2, .. } = pruned2 else {
        panic!("expected sparse");
    };
    let kept2: std::collections::HashSet<usize> = rows2.iter().map(|&r| r as usize).collect();
    assert!(
        !kept2.contains(&1),
        "dominated row 1 should be pruned once row 0 is active"
    );

    // Dense fallback on an ill-formed (non-monotonic finite times) grouped
    // period must NOT tighten `PruneBounds` from raw uncertified grouped figures.
    let nonmono_times = [0.0, 2.0, 1.0, 3.0, 4.0];
    let nonmono_p = period_of(&w, &nonmono_times);
    let scales = vec![100.0; 8];
    let certs: Vec<Option<PeakCert>> = (0..8)
        .map(|_| {
            Some(PeakCert {
                row_scale: 100.0,
                bi_limit: 1.0,
            })
        })
        .collect();
    let grouped_spec = PruneTileSpec {
        global_row_start: 0,
        n_sec_in_tile: 8,
        row_layer: &row_layer,
        row_limits: &row_limits,
        row_scales: Some(&scales),
    };
    let mut grouped_bounds = PruneBounds::new(2);
    let mut unc = vec![false; 8];
    let res_nm = prepared.over_period_pruned(
        nonmono_p,
        &grouped_spec,
        &mut grouped_bounds,
        Some((&certs, &mut unc)),
    );
    assert!(matches!(res_nm, PrunedPeriod::Dense(_)));
    assert_eq!(
        grouped_bounds.layer_best_key,
        [0.0, 0.0],
        "ill-formed grouped period must not raise pruning lower bounds"
    );
    assert_eq!(grouped_bounds.store_max_val, [0.0, 0.0]);
    assert_eq!(
        grouped_bounds.layer_earliest_active,
        [usize::MAX, usize::MAX]
    );

    // Dense unique CSR construction must pre-reserve exact `total_nnz` so
    // `PreparedResponse::allocated_bytes()` stays strictly within its budgeted
    // `rows * PreparedResponse::extra_bytes_per_row(regions)` envelope.
    let (dense_rows, dense_regs) = (5_000usize, 200usize);
    let dense_vals: Vec<f64> = (0..dense_rows * dense_regs)
        .map(|k| (k as f64 + 1.0) * 1e-3)
        .collect();
    let dense_prep = PreparedResponse::new(matrix(&dense_vals, dense_regs));
    assert_eq!(dense_prep.unique_nonzero_rows(), dense_rows);
    let budgeted = dense_rows * PreparedResponse::extra_bytes_per_row(dense_regs);
    assert!(
        dense_prep.allocated_bytes() <= budgeted,
        "CSR allocated {} bytes exceeds budgeted {} bytes",
        dense_prep.allocated_bytes(),
        budgeted
    );
}

#[test]
fn superposed_period_matches_direct_certifies_and_compacts() {
    // 6 rows × 2 regions, 5 single-node exits (e0=g0, e1=g0 dup, e2, e3, e4):
    //   r0: zero base row with nonzero u on e2..e4
    //   r1: strong winner row (sets layer 0 best key ~ 5.0)
    //   r2: dominated interior-convexity row (pruned across all exits)
    //   r3: peak-tie uncertified row (equal opposite peaks, up != down)
    //   r4: near-limit uncertified row (key within 1e-5 of 1.0 on e2)
    //   r5: catastrophic-cancellation winner (I^(0) cancels +100 and -100 to 0
    //       on e0 while u * w_tot = 1e-5 wins layer 3 on e2 -> >10^4x scale/fig)
    let rows = 6usize;
    let regs = 3usize;
    let base_resp: Vec<f64> = vec![
        0.0, 0.0, 0.0, // r0: zero base
        5.0, 0.0, 0.0, // r1: strong winner
        0.001, 0.0, 0.0, // r2: dominated
        0.0, 1.0, 0.0, // r3: peak-tie driven by reg 1
        0.0, 0.0, 0.0, // r4: driven purely by u * w_tot to hit 1.000001
        100.0, 0.0, -100.0, // r5: cancels reg0 and reg2 on e0 (part_l1_0 = 200)
    ];
    let prep = PreparedResponse::new(matrix(&base_resp, regs));
    let times = vec![0.0, 1e-9, 1.1e-9, 2e-9];
    // reg 0: +1.0 A; reg 1: asymmetric equal-peak; reg 2: +1.0 A (cancels reg 0 on r5)
    let w_vals = vec![
        1.0, 1.0, 1.0, 1.0, 1e-2, 1e-2, -1e-2, 1e-2, 1.0, 1.0, 1.0, 1.0,
    ];
    let period = Period {
        w: matrix(&w_vals, times.len()),
        times: &times,
    };
    let col_total_shares = [1.0, 0.0, 0.0];
    let col_group_sizes = [1usize, 1usize, 1usize];
    // 3 distinct non-g0 targets: d0 (e2), d1 (e3: noise cluster near d0), d2 (e4: interior)
    let num_targets = 3usize;
    let exit_target = [None, None, Some(0), Some(1), Some(2)];
    let mut u_table = vec![0.0f64; rows * num_targets];
    // r0: strong u on e2 & noise-clustered e3, interior on e4
    u_table[0] = 2.0;
    u_table[1] = 2.0 + 1e-13;
    u_table[2] = 0.5;
    // r1: u=0 across all exits (stub winner)
    // r2: tiny u (dominated by r1 on layer 0)
    u_table[2 * num_targets] = 0.002;
    u_table[2 * num_targets + 1] = -0.002;
    u_table[2 * num_targets + 2] = 0.0005;
    // r3: u=1e-9 on e2..e4 keeps peak separation (2e-9) inside 1e-5 * peak (1e-7)
    //     so check_super=true triggers peak-tie uncertainty.
    u_table[3 * num_targets] = 1e-9;
    u_table[3 * num_targets + 1] = 1e-9;
    u_table[3 * num_targets + 2] = 1e-9;
    // r4: u=1.000001 on e2 against limit 1.0 -> near-limit uncertain
    u_table[4 * num_targets] = 1.000001;
    // r5: u=1e-5 on e2 wins layer 3 against cancelled I^(0)=0 with part_l1_0=200
    //     (1e-10 * 200 = 2e-8 > 1e-6 * 1e-5 = 1e-11 -> uncertain).
    u_table[5 * num_targets] = 1e-5;

    let mut u_bounds = vec![(0.0f64, 0.0f64); rows];
    for r in 0..rows {
        let mut lo = 0.0f64;
        let mut hi = 0.0f64;
        for d in 0..num_targets {
            let u = u_table[r * num_targets + d];
            lo = lo.min(u);
            hi = hi.max(u);
        }
        u_bounds[r] = (lo, hi);
    }

    // Put r0..r2 on layer 0, r3 on layer 1, r4 on layer 2, r5 on layer 3 so
    // r3/r4/r5 survive pruning and exercise certification directly.
    let row_layer = [0u32, 0, 0, 1, 2, 3];
    let mut row_limits = Vec::with_capacity(rows * FIGURES);
    for r in 0..rows {
        let bi_lim = if r == 3 { 1e-3 } else { 1.0 };
        row_limits.extend_from_slice(&[1.0, bi_lim, f64::NAN, f64::NAN]);
    }
    let bi_limits: Vec<f64> = (0..rows).map(|r| row_limits[r * FIGURES + 1]).collect();
    let row_units = vec![1.0f64; rows];
    let prune_spec = PruneTileSpec {
        global_row_start: 0,
        n_sec_in_tile: rows,
        row_layer: &row_layer,
        row_limits: &row_limits,
        row_scales: None,
    };
    let row_pot_factor = vec![0.0f64; rows];
    let super_spec = SuperPeriodSpec {
        prune: &prune_spec,
        col_total_shares: &col_total_shares,
        col_share_l1: &col_total_shares,
        col_group_sizes: &col_group_sizes,
        u_table: &u_table,
        num_targets,
        u_bounds: &u_bounds,
        exit_target: &exit_target,
        row_units: &row_units,
        row_pot_factor: &row_pot_factor,
        bi_limits: &bi_limits,
        grouped: false,
    };

    let mut bounds = PruneBounds::with_rows(4, rows);
    let mut records = Vec::new();
    let mut unc_exits: Vec<Vec<u32>> = (0..exit_target.len()).map(|_| Vec::new()).collect();
    let mut pending_unc = HashSet::new();
    let mut sink = SuperPeriodSink {
        period: 0,
        records: &mut records,
        max_records: 1024,
        uncertain_exits: &mut unc_exits,
        pending_uncertain_rows: &mut pending_unc,
        uncertain_count: 0,
        max_uncertain: 1024,
    };
    let status = prep.eval_superposed_period(period, &super_spec, &mut bounds, &mut sink);
    assert_eq!(status, SuperPeriodStatus::Ok);

    // r0 (zero base, u=2.0 on e2 and 2.0+1e-13 on e3) must emit BOTH distinct
    // surviving exits e2 and e3 (preserving exact `Names` tie-breaking against
    // earlier exits) while pruning dominated interior exit e4 (u=0.5).
    let r0_recs: Vec<&SuperRecord> = records.iter().filter(|rec| rec.row == 0).collect();
    assert!(
        r0_recs
            .iter()
            .any(|rec| rec.exit == 2 && (rec.figs[0] - 2.0).abs() < 1e-12),
        "r0 should emit e2 with avg=2.0: {r0_recs:?}"
    );
    assert!(
        r0_recs
            .iter()
            .any(|rec| rec.exit == 3 && (rec.figs[0] - (2.0 + 1e-13)).abs() < 1e-12),
        "r0 should emit distinct surviving exit e3 without collapsing: {r0_recs:?}"
    );
    assert!(
        !r0_recs.iter().any(|rec| rec.exit == 4),
        "r0 dominated interior exit e4 should still be pruned"
    );
    // r1 (u=0 stub) should emit exit 0 once with avg == 5.0 (not duplicate e1..e4).
    let r1_recs: Vec<&SuperRecord> = records.iter().filter(|rec| rec.row == 1).collect();
    assert_eq!(r1_recs.len(), 1);
    assert_eq!(r1_recs[0].exit, 0);
    assert!((r1_recs[0].figs[0] - 5.0).abs() < 1e-12);
    // r2 (dominated on layer 0) must be pruned completely across all exits.
    assert!(records.iter().all(|rec| rec.row != 2));
    assert!(unc_exits.iter().all(|u| !u.contains(&2)));
    // r3 (peak-tie), r4 (near-limit 1.000001), r5 (1e6x cancellation) must be
    // flagged uncertain on exit 2 rather than emitted directly.
    assert!(
        unc_exits[2].contains(&3),
        "r3 peak-tie must be uncertified on e2"
    );
    assert!(
        unc_exits[2].contains(&4),
        "r4 near-limit must be uncertified on e2"
    );
    assert!(
        unc_exits[2].contains(&5),
        "r5 cancellation must be uncertified on e2"
    );
    assert!(records.iter().all(|rec| !(rec.row == 4 && rec.exit == 2)));
    assert!(records.iter().all(|rec| !(rec.row == 5 && rec.exit == 2)));

    // Non-monotonic times must trigger `FallbackAll`.
    let bad_times = vec![0.0, 2e-9, 1e-9, 3e-9];
    let bad_period = Period {
        w: matrix(&w_vals, bad_times.len()),
        times: &bad_times,
    };
    let mut sink2 = SuperPeriodSink {
        period: 1,
        records: &mut records,
        max_records: 1024,
        uncertain_exits: &mut unc_exits,
        pending_uncertain_rows: &mut pending_unc,
        uncertain_count: 0,
        max_uncertain: 1024,
    };
    assert_eq!(
        prep.eval_superposed_period(bad_period, &super_spec, &mut bounds, &mut sink2),
        SuperPeriodStatus::FallbackAll
    );

    // `compact_super_records` drops obsolete quieter periods while keeping
    // `{first, max_val, 1e-5 band around max_key}` for each `(row, exit)`.
    let mut comp_recs = vec![
        SuperRecord {
            row: 1,
            period: 0,
            exit: 0,
            figs: [0.5, 0.5, 0.5, 0.5],
        },
        SuperRecord {
            row: 1,
            period: 1,
            exit: 0,
            figs: [2.0, 2.0, 2.0, 2.0],
        },
        SuperRecord {
            row: 1,
            period: 2,
            exit: 0,
            figs: [4.99999, 4.99999, 4.99999, 4.99999],
        },
        SuperRecord {
            row: 1,
            period: 3,
            exit: 0,
            figs: [5.0, 5.0, 5.0, 5.0],
        },
        SuperRecord {
            row: 1,
            period: 4,
            exit: 0,
            figs: [1.0, 1.0, 1.0, 1.0],
        },
    ];
    let mut comp_bounds = PruneBounds::with_rows(4, rows);
    compact_super_records(&mut comp_recs, &prune_spec, &mut comp_bounds, None);
    let kept_periods: Vec<u32> = comp_recs.iter().map(|r| r.period).collect();
    assert_eq!(kept_periods, vec![0, 2, 3]);
}

#[test]
fn superposed_uncertified_peak_compaction_staircase_and_noise_cluster_naming() {
    // 1. Uncertified peak direction must NOT be pruned using the smaller
    //    selected `bi` figure before checking `is_superposed_uncertain`: when
    //    `s.top >= -s.bottom` by a tiny margin, `s.up` is tiny while `s.down`
    //    exceeds `bi_limit = 1.0`.
    {
        let rows = 2usize;
        let regs = 2usize;
        let base_resp = vec![
            5.0, 0.0, // r0: strong layer-0 winner (sets l_key = 5.0)
            0.0, 1.0, // r1: driven by near-tied asymmetric waveform on reg 1
        ];
        let prep = PreparedResponse::new(matrix(&base_resp, regs));
        // Piecewise-linear on [0, 1e-9]: reg 1 spikes to +2.000001 briefly
        // (small `up`) and stays at -2.0 for almost the entire period (`down`
        // ~ 1.998 > bi_limit = 1.0), with `top - (-bottom) = 1e-6 < 1e-5 * 2`.
        let times = vec![0.0, 1e-12, 2e-12, 1e-9];
        let w_vals = vec![
            1.0, 1.0, 1.0, 1.0, // reg 0: constant +1.0 A
            0.0, 2.000_001, -2.0, -2.0, // reg 1: near-tied peaks, huge `down`
        ];
        let period = Period {
            w: matrix(&w_vals, times.len()),
            times: &times,
        };
        let col_total_shares = [1.0, 0.0];
        let col_group_sizes = [1usize, 1usize];
        let exit_target = [None, Some(0)];
        // r0 has u=0; r1 has tiny u=1e-12 on exit 1 (keeps near-tied peaks).
        let u_table = vec![0.0, 1e-12];
        let u_bounds = vec![(0.0, 0.0), (0.0, 1e-12)];
        let row_layer = [0u32, 0u32];
        // Only `bi` (index 1) has a limit (`1.0`); `avg`, `uni`, `rms` are NaN.
        let row_limits = [
            f64::NAN,
            1.0,
            f64::NAN,
            f64::NAN,
            f64::NAN,
            1.0,
            f64::NAN,
            f64::NAN,
        ];
        let bi_limits = [1.0, 1.0];
        let row_units = [1.0, 1.0];
        let prune_spec = PruneTileSpec {
            global_row_start: 0,
            n_sec_in_tile: rows,
            row_layer: &row_layer,
            row_limits: &row_limits,
            row_scales: None,
        };
        let row_pot_factor = [0.0, 0.0];
        let super_spec = SuperPeriodSpec {
            prune: &prune_spec,
            col_total_shares: &col_total_shares,
            col_share_l1: &col_total_shares,
            col_group_sizes: &col_group_sizes,
            u_table: &u_table,
            num_targets: 1,
            u_bounds: &u_bounds,
            exit_target: &exit_target,
            row_units: &row_units,
            row_pot_factor: &row_pot_factor,
            bi_limits: &bi_limits,
            grouped: false,
        };
        let mut bounds = PruneBounds::with_rows(1, rows);
        let mut records = Vec::new();
        let mut unc_exits = vec![Vec::new(), Vec::new()];
        let mut pending_unc = HashSet::new();
        let mut sink = SuperPeriodSink {
            period: 0,
            records: &mut records,
            max_records: 1024,
            uncertain_exits: &mut unc_exits,
            pending_uncertain_rows: &mut pending_unc,
            uncertain_count: 0,
            max_uncertain: 1024,
        };
        assert_eq!(
            prep.eval_superposed_period(period, &super_spec, &mut bounds, &mut sink),
            SuperPeriodStatus::Ok
        );
        assert!(
            unc_exits[1].contains(&1),
            "uncertified near-tied peak on r1/e1 must not be pruned before refinement"
        );
    }

    // 2. `compact_super_records` must preserve sequential `ROUNDING` staircases
    //    spanning `1e-5` (never flipping an `over()` verdict).
    {
        let n_steps = 13_337usize;
        let denom = 1.0 + ((n_steps - 1) as f64) * 0.75e-9;
        let orig: Vec<SuperRecord> = (0..n_steps)
            .map(|i| {
                let k = ((1.0 + (i as f64) * 0.75e-9) / denom) * 1.000_000_000_3;
                SuperRecord {
                    row: 0,
                    period: i as u32,
                    exit: 0,
                    figs: [k, 0.0, 0.0, 0.0],
                }
            })
            .collect();
        let row_layer = [0u32];
        let row_limits = [1.0, f64::NAN, f64::NAN, f64::NAN];
        let prune_spec = PruneTileSpec {
            global_row_start: 0,
            n_sec_in_tile: 1,
            row_layer: &row_layer,
            row_limits: &row_limits,
            row_scales: None,
        };
        let mut bounds = PruneBounds::with_rows(1, 1);
        let mut compacted = orig.clone();
        compact_super_records(&mut compacted, &prune_spec, &mut bounds, None);
        assert_eq!(
            compacted.len(),
            orig.len(),
            "contiguous 0.75e-9 staircase has no >2*ROUNDING gap and must not drop records"
        );

        // Also test withholding periods 3..=5 (simulating deferred Phase 1b
        // refinement on row 0): because row 0 is in `pending_uncertain_rows`,
        // compaction preserves periods 1..=2 so restoring periods 3..=5 before
        // replay produces the exact same `over()` verdict and `kept.key`.
        let mut pending = HashSet::new();
        pending.insert(0u32);
        let mut withheld: Vec<SuperRecord> = orig
            .iter()
            .copied()
            .filter(|rec| !(3..=5).contains(&rec.period))
            .collect();
        compact_super_records(&mut withheld, &prune_spec, &mut bounds, Some(&pending));
        withheld.extend(orig[3..=5].iter().copied());
        withheld.sort_unstable_by_key(|rec| (rec.exit, rec.period));

        let replay = |recs: &[SuperRecord]| -> (f64, bool, Option<worst::Named>) {
            let mut key = f64::NEG_INFINITY;
            let mut val = 0.0;
            let mut lim = 0.0;
            let mut by = -1i64;
            let mut names = worst::Names::new(1).expect("names");
            for rec in recs {
                worst::record_row(
                    worst::RowKept {
                        key: &mut key,
                        value: &mut val,
                        limit: &mut lim,
                        by: &mut by,
                    },
                    &mut names,
                    0,
                    &rec.figs,
                    &row_limits,
                    (rec.period as i64) * (FIGURES as i64),
                )
                .expect("record_row");
            }
            let over = worst::over(key, lim);
            let named = names.named(0, names.zero(), over);
            (key, over, named)
        };
        let (k_orig, over_orig, named_orig) = replay(&orig);
        let (k_comp, over_comp, named_comp) = replay(&compacted);
        let (k_withheld, over_withheld, named_withheld) = replay(&withheld);
        assert!(over_orig, "uncompacted staircase must be over limit");
        assert_eq!(over_comp, over_orig);
        assert_eq!(k_comp.to_bits(), k_orig.to_bits());
        assert_eq!(named_comp, named_orig);
        assert_eq!(over_withheld, over_orig);
        assert_eq!(k_withheld.to_bits(), k_orig.to_bits());
        assert_eq!(named_withheld, named_orig);
    }

    // 3. Surviving `u_span > 0` noise clusters must not collapse higher exits
    //    away when an earlier exit sits just inside `TIES` of the lower cluster
    //    member (`1.999998000001` vs `2.0` vs `2.00000000001`).
    {
        let rows = 1usize;
        let regs = 1usize;
        let base_resp = vec![1.999_998_000_001];
        let prep = PreparedResponse::new(matrix(&base_resp, regs));
        let times = vec![0.0, 1e-9];
        let w_vals = vec![1.0, 1.0];
        let period = Period {
            w: matrix(&w_vals, times.len()),
            times: &times,
        };
        let col_total_shares = [1.0];
        let col_group_sizes = [1usize];
        let exit_target = [None, Some(0), Some(1)];
        // e0: 1.999998000001 (u=0); e1: 2.0; e2: 2.00000000001 (u_span=1e-11).
        let u1 = 2.0 - 1.999_998_000_001;
        let u2 = 2.000_000_000_01 - 1.999_998_000_001;
        let u_table = vec![u1, u2];
        let u_bounds = vec![(0.0, u2)];
        let row_layer = [0u32];
        let row_limits = [1.0, f64::NAN, f64::NAN, f64::NAN];
        let bi_limits = [f64::NAN];
        let row_units = [1.0];
        let prune_spec = PruneTileSpec {
            global_row_start: 0,
            n_sec_in_tile: rows,
            row_layer: &row_layer,
            row_limits: &row_limits,
            row_scales: None,
        };
        let row_pot_factor = [0.0];
        let super_spec = SuperPeriodSpec {
            prune: &prune_spec,
            col_total_shares: &col_total_shares,
            col_share_l1: &col_total_shares,
            col_group_sizes: &col_group_sizes,
            u_table: &u_table,
            num_targets: 2,
            u_bounds: &u_bounds,
            exit_target: &exit_target,
            row_units: &row_units,
            row_pot_factor: &row_pot_factor,
            bi_limits: &bi_limits,
            grouped: false,
        };
        let mut bounds = PruneBounds::with_rows(1, rows);
        let mut records = Vec::new();
        let mut unc_exits = vec![Vec::new(); 3];
        let mut pending_unc = HashSet::new();
        let mut sink = SuperPeriodSink {
            period: 0,
            records: &mut records,
            max_records: 1024,
            uncertain_exits: &mut unc_exits,
            pending_uncertain_rows: &mut pending_unc,
            uncertain_count: 0,
            max_uncertain: 1024,
        };
        assert_eq!(
            prep.eval_superposed_period(period, &super_spec, &mut bounds, &mut sink),
            SuperPeriodStatus::Ok
        );
        records.sort_unstable_by_key(|rec| (rec.exit, rec.period));
        assert!(
            records.iter().any(|rec| rec.exit == 2),
            "cluster maximum exit e2 must be emitted: {records:?}"
        );

        let mut key = f64::NEG_INFINITY;
        let mut val = 0.0;
        let mut lim = 0.0;
        let mut by = -1i64;
        let mut names = worst::Names::new(1).expect("names");
        for rec in &records {
            worst::record_row(
                worst::RowKept {
                    key: &mut key,
                    value: &mut val,
                    limit: &mut lim,
                    by: &mut by,
                },
                &mut names,
                0,
                &rec.figs,
                &row_limits,
                (rec.exit as i64) * (FIGURES as i64),
            )
            .expect("record_row");
        }
        let named = names
            .named(0, names.zero(), worst::over(key, lim))
            .expect("named");
        assert_eq!(
            named.by / (FIGURES as i64),
            1,
            "e2=2.00000000001 must evict e0=1.999998000001 from TIES band, naming e1"
        );
    }

    // 4. Signed zero `-0.0` from negating an exact zero readout must be
    //    canonicalized to `+0.0` before sorting so a winning zero-shift group
    //    with shifts `[+0.0, -0.0, -1.0]` emits chronological exit 0 (not 1).
    {
        let rows = 1usize;
        let regs = 1usize;
        let base_resp = vec![2.0];
        let prep = PreparedResponse::new(matrix(&base_resp, regs));
        let times = vec![0.0, 1e-9];
        let w_vals = vec![1.0, 1.0];
        let period = Period {
            w: matrix(&w_vals, times.len()),
            times: &times,
        };
        let col_total_shares = [1.0];
        let col_group_sizes = [1usize];
        let exit_target = [None, Some(0), Some(1)];
        let u_table = vec![-0.0, -1.0];
        let u_bounds = vec![(-1.0, -0.0)];
        let row_layer = [0u32];
        let row_limits = [1.0, f64::NAN, f64::NAN, f64::NAN];
        let bi_limits = [f64::NAN];
        let row_units = [1.0];
        let prune_spec = PruneTileSpec {
            global_row_start: 0,
            n_sec_in_tile: rows,
            row_layer: &row_layer,
            row_limits: &row_limits,
            row_scales: None,
        };
        let row_pot_factor = [0.0];
        let super_spec = SuperPeriodSpec {
            prune: &prune_spec,
            col_total_shares: &col_total_shares,
            col_share_l1: &col_total_shares,
            col_group_sizes: &col_group_sizes,
            u_table: &u_table,
            num_targets: 2,
            u_bounds: &u_bounds,
            exit_target: &exit_target,
            row_units: &row_units,
            row_pot_factor: &row_pot_factor,
            bi_limits: &bi_limits,
            grouped: false,
        };
        let mut bounds = PruneBounds::with_rows(1, rows);
        let mut records = Vec::new();
        let mut unc_exits = vec![Vec::new(); 3];
        let mut pending_unc = HashSet::new();
        let mut sink = SuperPeriodSink {
            period: 0,
            records: &mut records,
            max_records: 1024,
            uncertain_exits: &mut unc_exits,
            pending_uncertain_rows: &mut pending_unc,
            uncertain_count: 0,
            max_uncertain: 1024,
        };
        assert_eq!(
            prep.eval_superposed_period(period, &super_spec, &mut bounds, &mut sink),
            SuperPeriodStatus::Ok
        );
        let zero_group_exits: Vec<u16> = records
            .iter()
            .filter(|rec| (rec.figs[0] - 2.0).abs() < 1e-12)
            .map(|rec| rec.exit)
            .collect();
        assert_eq!(
            zero_group_exits,
            vec![0],
            "canonicalized [+0.0, -0.0] group must emit earliest chronological exit 0"
        );
    }

    // 5. Direct-solve potential-subtraction cancellation (`u == 0.0`, strong
    //    edge next to weak `2^-26` exit edge, feed share `p = 1027 / 2^28`,
    //    limit `p * 1.0005`): `row_pot_factor * period_feed_l1` must prevent
    //    pruning and route exit 1 to direct refinement.
    {
        let p = 1027.0 / ((1u64 << 28) as f64);
        let lim = p * 1.0005;
        let rows = 2usize;
        let regs = 1usize;
        // r0: strong layer-0 winner so pruning would trigger without pot_scale_r;
        // r1: strong edge carrying `p` with `u == 0.0`.
        let base_resp = vec![1.0, p];
        let prep = PreparedResponse::new(matrix(&base_resp, regs));
        let times = vec![0.0, 1e-9];
        let w_vals = vec![1.0, 1.0];
        let period = Period {
            w: matrix(&w_vals, times.len()),
            times: &times,
        };
        let col_total_shares = [1.0];
        let col_share_l1 = [1.0];
        let col_group_sizes = [1usize];
        let exit_target = [None, Some(0)];
        let u_table = vec![0.0, 0.0];
        let u_bounds = vec![(0.0, 0.0), (0.0, 0.0)];
        let row_layer = [0u32, 0u32];
        let row_limits = [
            1.0,
            f64::NAN,
            f64::NAN,
            f64::NAN,
            lim,
            f64::NAN,
            f64::NAN,
            f64::NAN,
        ];
        let bi_limits = [f64::NAN, f64::NAN];
        let row_units = [1.0, 1.0];
        let r_eff_max = (1u64 << 26) as f64;
        let row_pot_factor = [0.0, (16.0 * f64::EPSILON) * r_eff_max];
        let prune_spec = PruneTileSpec {
            global_row_start: 0,
            n_sec_in_tile: rows,
            row_layer: &row_layer,
            row_limits: &row_limits,
            row_scales: None,
        };
        let super_spec = SuperPeriodSpec {
            prune: &prune_spec,
            col_total_shares: &col_total_shares,
            col_share_l1: &col_share_l1,
            col_group_sizes: &col_group_sizes,
            u_table: &u_table,
            num_targets: 1,
            u_bounds: &u_bounds,
            exit_target: &exit_target,
            row_units: &row_units,
            row_pot_factor: &row_pot_factor,
            bi_limits: &bi_limits,
            grouped: false,
        };
        let mut bounds = PruneBounds::with_rows(1, rows);
        let mut records = Vec::new();
        let mut unc_exits = vec![Vec::new(), Vec::new()];
        let mut pending_unc = HashSet::new();
        let mut sink = SuperPeriodSink {
            period: 0,
            records: &mut records,
            max_records: 1024,
            uncertain_exits: &mut unc_exits,
            pending_uncertain_rows: &mut pending_unc,
            uncertain_count: 0,
            max_uncertain: 1024,
        };
        assert_eq!(
            prep.eval_superposed_period(period, &super_spec, &mut bounds, &mut sink),
            SuperPeriodStatus::Ok
        );
        assert!(
            unc_exits[1].contains(&1),
            "potential-subtraction cancellation on r1/e1 must not be pruned and must trigger direct refinement"
        );
    }
}
