// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tian's combination held to a circuit's own nodal matrix: the bilateral
//! loop of the proposal's known answer (proposals/done/loops_inside_blocks.md,
//! "Holding the arithmetic to a known answer"), whose two runs are solved
//! here from the probed circuit's equations, apart from the formula's
//! derivation, so that the signs of the probe's current and of its
//! injection are the test's.

use super::{Complex, Parts, Runs, loop_gain, loop_gains};

/// The bilateral loop across a break: between bx, the device's side, by,
/// the net's side, and an internal node n, conductances and capacitances to
/// ground, a capacitance across the break, a forward path bx → n → by with
/// a pole of its own at n, and a reverse transconductance by → bx.
const GX: f64 = 1.0 / 10e3;
const CX: f64 = 1e-12;
const GY: f64 = 1.0 / 20e3;
const CY: f64 = 2e-12;
const CC: f64 = 0.5e-12;
const GN: f64 = 1.0 / 100e3;
const CN: f64 = 100e-12;
/// gm1 v(bx) leaves n; gm2 v(n) enters by; g3 v(by) enters bx.
const GM1: f64 = 1e-3;
const GM2: f64 = 1e-4;
const G3: f64 = 50e-6;

/// The rest of the circuit's nodal matrix at `hz`, of the nodes bx, by and
/// n: the currents that it takes from outside into each node.
fn nodal(hz: f64) -> [[Complex; 3]; 3] {
    let s = Complex::new(0.0, 2.0 * std::f64::consts::PI * hz);
    let g = Complex::real;
    let zero = g(0.0);
    let mut y = [[zero; 3]; 3];
    y[0][0] = g(GX) + s * g(CX) + s * g(CC);
    y[1][1] = g(GY) + s * g(CY) + s * g(CC);
    y[2][2] = g(GN) + s * g(CN);
    y[0][1] = zero - s * g(CC) - g(G3);
    y[1][0] = zero - s * g(CC);
    y[2][0] = g(GM1);
    y[1][2] = zero - g(GM2);
    y
}

/// The rest of the circuit reduced to the break, y11, y12, y21 and y22 of
/// bx and by: its nodal matrix with n eliminated.
fn two_port(hz: f64) -> [[Complex; 2]; 2] {
    let y = nodal(hz);
    let mut reduced = [[y[0][0], y[0][1]], [y[1][0], y[1][1]]];
    for (row, out) in reduced.iter_mut().enumerate() {
        for (column, value) in out.iter_mut().enumerate() {
            *value = *value - y[row][2] * y[2][column] / y[2][2];
        }
    }
    reduced
}

/// The matrix's own loop gain at the break, (y12 + y21) / (y11 + y22).
fn matrix_gain(hz: f64) -> Complex {
    let y = two_port(hz);
    (y[0][1] + y[1][0]) / (y[0][0] + y[1][1])
}

/// `a x = b` by Gaussian elimination with partial pivoting.
fn solved<const N: usize>(mut a: [[Complex; N]; N], mut b: [Complex; N]) -> [Complex; N] {
    for column in 0..N {
        let pivot = (column..N)
            .max_by(|&p, &q| a[p][column].abs().total_cmp(&a[q][column].abs()))
            .unwrap();
        a.swap(column, pivot);
        b.swap(column, pivot);
        let pivot_row = a[column];
        let pivot_value = b[column];
        for (row, value) in a.iter_mut().zip(b.iter_mut()).skip(column + 1) {
            let factor = row[column] / pivot_row[column];
            for (entry, above) in row.iter_mut().zip(pivot_row.iter()).skip(column) {
                *entry = *entry - factor * *above;
            }
            *value = *value - factor * pivot_value;
        }
    }
    let mut x = [Complex::real(0.0); N];
    for row in (0..N).rev() {
        let mut sum = b[row];
        for (entry, found) in a[row].iter().zip(x.iter()).skip(row + 1) {
            sum = sum - *entry * *found;
        }
        x[row] = sum / a[row][row];
    }
    x
}

/// x's voltage and the series source's current of the probed circuit at
/// `hz`, its series source at `v` and its shunt source at `i`: the
/// unknowns v(bx), v(by), v(n) and i, the source's current from bx through
/// it to by, of KCL at each node, the rest taking `Y v` and the probe
/// giving bx `i_inj − i` and by `i`, and v(bx) − v(by) = `v`.
fn probed(hz: f64, v: f64, i: f64) -> (Complex, Complex) {
    let y = nodal(hz);
    let g = Complex::real;
    let zero = g(0.0);
    let a = [
        [y[0][0], y[0][1], y[0][2], g(1.0)],
        [y[1][0], y[1][1], y[1][2], g(-1.0)],
        [y[2][0], y[2][1], y[2][2], zero],
        [g(1.0), g(-1.0), zero, zero],
    ];
    let x = solved(a, [g(i), zero, zero, g(v)]);
    (x[0], x[3])
}

fn runs(hz: f64) -> Runs {
    let (series_voltage, series_current) = probed(hz, 1.0, 0.0);
    let (shunt_voltage, shunt_current) = probed(hz, 0.0, 1.0);
    Runs {
        series_voltage,
        series_current,
        shunt_voltage,
        shunt_current,
    }
}

/// 20 points a decade from 1 kHz to 100 GHz, as the proposal swept it.
fn frequencies() -> Vec<f64> {
    (0..=160)
        .map(|k| 1e3 * 10f64.powf(f64::from(k) / 20.0))
        .collect()
}

fn relative(found: Complex, expected: Complex) -> f64 {
    (found - expected).abs() / expected.abs()
}

#[test]
fn the_two_runs_give_the_matrix_loop_gain() {
    let worst = frequencies()
        .into_iter()
        .map(|hz| relative(loop_gain(runs(hz)), matrix_gain(hz)))
        .fold(0.0, f64::max);
    assert!(worst < 1e-12, "largest relative difference {worst:e}");
}

#[test]
fn the_reverse_transmission_is_not_small() {
    // The circuit's reverse transmission is up to 1.25 of its forward one
    // over the sweep, so a reading that ignores it misses T.
    let largest = frequencies()
        .into_iter()
        .map(|hz| {
            let y = two_port(hz);
            (y[0][1] / y[1][0]).abs()
        })
        .fold(0.0, f64::max);
    assert!(
        (1.2..1.3).contains(&largest),
        "largest |y12 / y21| {largest}"
    );
}

/// A loop gain's figures as the library's types read them of a sweep
/// (library/gain.py's `figures`): its magnitude in decibels at the lowest
/// frequency, where it falls through 0 dB, interpolated in decibels against
/// the frequency's logarithm, and 180° plus its phase there, unwrapped along
/// the sweep and interpolated so.
fn figures(gain: impl Fn(f64) -> Complex) -> (f64, f64, f64) {
    let swept = frequencies();
    let gains: Vec<Complex> = swept.iter().map(|&hz| gain(hz)).collect();
    let db: Vec<f64> = gains.iter().map(|g| 20.0 * g.abs().log10()).collect();
    let mut phase: Vec<f64> = Vec::with_capacity(gains.len());
    for g in &gains {
        let mut found = g.arg().to_degrees();
        if let Some(&last) = phase.last() {
            found += 360.0 * ((last - found) / 360.0).round();
        }
        phase.push(found);
    }
    let k = (1..db.len())
        .find(|&k| db[k - 1] >= 0.0 && db[k] < 0.0)
        .expect("the gain falls through 0 dB");
    let (low, high) = (swept[k - 1].log10(), swept[k].log10());
    let at = (0.0 - db[k - 1]) / (db[k] - db[k - 1]);
    let crossing = low + at * (high - low);
    let margin = 180.0 + phase[k - 1] + at * (phase[k] - phase[k - 1]);
    (db[0], 10f64.powf(crossing), margin)
}

#[test]
fn the_known_answer() {
    // The proposal's figures of T, as a type reads them of the sweep:
    // 36.42 dB at 1 kHz, 1.156 MHz and 60.66°.
    let (dc, crossover, margin) = figures(|hz| loop_gain(runs(hz)));
    assert!((dc - 36.42).abs() < 0.005, "{dc} dB");
    assert!((crossover / 1.156e6 - 1.0).abs() < 5e-4, "{crossover} Hz");
    assert!((margin - 60.66).abs() < 0.005, "{margin} degrees");
    // What two readings that miss it read: the normal return ratio,
    // y21 / (y11 + y22), 80.68°, and Middlebrook's single injection,
    // −v(by) / v(bx) of the series run, 108.7°.
    let (_, _, margin) = figures(|hz| {
        let y = two_port(hz);
        y[1][0] / (y[0][0] + y[1][1])
    });
    assert!((margin - 80.68).abs() < 0.005, "{margin} degrees");
    let (_, _, margin) = figures(|hz| {
        let (bx, _) = probed(hz, 1.0, 0.0);
        let by = bx - Complex::real(1.0);
        Complex::real(0.0) - by / bx
    });
    assert!((margin - 108.7).abs() < 0.05, "{margin} degrees");
}

#[test]
fn loop_gains_of_series_of_one_length() {
    let hz = 1e6;
    let found = runs(hz);
    let one = |value: Complex| Parts {
        real: vec![value.re],
        imaginary: vec![value.im],
    };
    let gains = loop_gains(
        &one(found.series_voltage),
        &one(found.series_current),
        &one(found.shunt_voltage),
        &one(found.shunt_current),
    )
    .unwrap();
    let expected = loop_gain(found);
    assert_eq!(gains.real, vec![expected.re]);
    assert_eq!(gains.imaginary, vec![expected.im]);
    let short = Parts {
        real: vec![],
        imaginary: vec![],
    };
    assert_eq!(
        loop_gains(
            &one(found.series_voltage),
            &one(found.series_current),
            &short,
            &one(found.shunt_current),
        ),
        Err(
            "the shunt run's voltage has 0 real and 0 imaginary parts, where the series run's \
             voltage has 1 points"
                .to_string()
        )
    );
}

#[test]
fn division_keeps_a_quotient_whose_parts_square_past_the_largest_float() {
    let big = Complex::new(1e200, 1e200);
    let quotient = big / Complex::new(1e200, -1e200);
    assert!((quotient.re).abs() < 1e-15 && (quotient.im - 1.0).abs() < 1e-15);
}
