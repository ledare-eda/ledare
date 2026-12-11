// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The loop gain at a break, by Tian's method (decisions/netlists_and_simulation.md,
//! "A break moves a device's terminal onto a node of its own, ..."): the
//! loop-based two-port algorithm of Tian, Visvanathan, Hantgan and Kundert,
//! "Striving for small-signal stability", IEEE Circuits and Devices Magazine
//! 17(1), January 2001, pp. 31-41, in the terms of the two runs that a
//! simulation of a break makes, derived on its own, its code Ledare's
//! (proposals/done/loops_inside_blocks.md, "The loop gain at a break").
//!
//! The device's terminal is on a node of its own, x, the device's side; its
//! net, y, the net's side. A voltage source V from y to x, x its positive
//! end, carries a current i from x through it to y, ngspice's `i(V)`, and a
//! current source I drives a current into x. The first run, the series
//! one, has V = 1 and I = 0; the second, the shunt one, V = 0 and I = 1;
//! every other source's AC value is 0 in both. Of the rest of the circuit's
//! two-port at the break, its admittances y11, y12, y21 and y22 of x and y,
//! and Δ = y11 + y12 + y21 + y22, the runs read
//!
//! ```text
//! v_V = (y12 + y22) / Δ      i_V = (y12 y21 − y11 y22) / Δ
//! v_I = 1 / Δ                i_I = (y21 + y22) / Δ
//! ```
//!
//! of x's voltage and V's current, and the loop gain is
//!
//! ```text
//! S = v_V + i_I + 2 (i_V v_I − v_V i_I) = (y12 + y21) / Δ
//! T = S / (1 − S)                       = (y12 + y21) / (y11 + y22),
//! ```
//!
//! the paper's true return ratio (its Eqs. 20 and 30, with its A = −i_I,
//! B = −i_V, C = v_I and D = v_V): the transmission through the rest of the
//! circuit from one side of the break to the other, both ways round, over
//! the admittances that the two sides present to it.

use std::ops::{Add, Div, Mul, Sub};

/// A complex number, of its real and imaginary parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const fn new(re: f64, im: f64) -> Complex {
        Complex { re, im }
    }

    /// The real number `re`.
    pub const fn real(re: f64) -> Complex {
        Complex { re, im: 0.0 }
    }

    /// Its magnitude.
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// Its argument, in radians, in (−π, π].
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
}

impl Add for Complex {
    type Output = Complex;
    fn add(self, other: Complex) -> Complex {
        Complex::new(self.re + other.re, self.im + other.im)
    }
}

impl Sub for Complex {
    type Output = Complex;
    fn sub(self, other: Complex) -> Complex {
        Complex::new(self.re - other.re, self.im - other.im)
    }
}

impl Mul for Complex {
    type Output = Complex;
    fn mul(self, other: Complex) -> Complex {
        Complex::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }
}

impl Div for Complex {
    type Output = Complex;
    /// Smith's division, which scales by the divisor's larger part rather
    /// than squaring both, so that no part of a finite quotient overflows
    /// on its way.
    fn div(self, other: Complex) -> Complex {
        let Complex { re: a, im: b } = self;
        let Complex { re: c, im: d } = other;
        if c.abs() >= d.abs() {
            let ratio = d / c;
            let scale = c + d * ratio;
            Complex::new((a + b * ratio) / scale, (b - a * ratio) / scale)
        } else {
            let ratio = c / d;
            let scale = c * ratio + d;
            Complex::new((a * ratio + b) / scale, (b * ratio - a) / scale)
        }
    }
}

/// What the two runs read at one frequency: the device side's voltage and
/// the series source's current, of the series run (V = 1, I = 0) and of the
/// shunt run (V = 0, I = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runs {
    pub series_voltage: Complex,
    pub series_current: Complex,
    pub shunt_voltage: Complex,
    pub shunt_current: Complex,
}

/// The loop gain at the break, T = S / (1 − S), of what the two runs read at
/// one frequency. Where the rest of the circuit isn't a well-posed two-port
/// at the break, y11 + y22 = 0, 1 − S is 0, and T is not finite.
pub fn loop_gain(runs: Runs) -> Complex {
    let Runs {
        series_voltage: v_v,
        series_current: i_v,
        shunt_voltage: v_i,
        shunt_current: i_i,
    } = runs;
    let two = Complex::real(2.0);
    let s = v_v + i_i + two * (i_v * v_i - v_v * i_i);
    s / (Complex::real(1.0) - s)
}

/// A series of complex values, its real and its imaginary parts, of one
/// length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub real: Vec<f64>,
    pub imaginary: Vec<f64>,
}

/// The loop gain at the break at each point of the two runs, of the device
/// side's voltage and the series source's current of the series run and of
/// the shunt run, each a series of one length; or why they aren't, naming
/// the series whose length differs.
pub fn loop_gains(
    series_voltage: &Parts,
    series_current: &Parts,
    shunt_voltage: &Parts,
    shunt_current: &Parts,
) -> Result<Parts, String> {
    let named = [
        ("the series run's voltage", series_voltage),
        ("the series run's current", series_current),
        ("the shunt run's voltage", shunt_voltage),
        ("the shunt run's current", shunt_current),
    ];
    let points = series_voltage.real.len();
    for (what, parts) in named {
        if parts.real.len() != points || parts.imaginary.len() != points {
            return Err(format!(
                "{what} has {} real and {} imaginary parts, where the series run's voltage has \
                 {points} points",
                parts.real.len(),
                parts.imaginary.len()
            ));
        }
    }
    let at = |parts: &Parts, point: usize| Complex::new(parts.real[point], parts.imaginary[point]);
    let mut found = Parts {
        real: Vec::with_capacity(points),
        imaginary: Vec::with_capacity(points),
    };
    for point in 0..points {
        let gain = loop_gain(Runs {
            series_voltage: at(series_voltage, point),
            series_current: at(series_current, point),
            shunt_voltage: at(shunt_voltage, point),
            shunt_current: at(shunt_current, point),
        });
        found.real.push(gain.re);
        found.imaginary.push(gain.im);
    }
    Ok(found)
}

#[cfg(test)]
#[path = "broken_tests.rs"]
mod tests;
