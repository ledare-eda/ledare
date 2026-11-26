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
            w: matrix(&w, regions_columns),
            times: &times,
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
/// of noughts held to nought (the review of !1338).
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
