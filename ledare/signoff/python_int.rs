// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Python's arithmetic of ints that a check's Python did and its crate does
//! with i128s: `true_division`, `n / d` of two ints, which Python rounds
//! once, to the nearest double (Objects/longobject.c's
//! `long_true_divide`), where a conversion of each to a double and their
//! quotient would round twice past 2**53: a resistor's width,
//! `width_nm * multiplier / 1000` (resistor_currents.py), and a cell's
//! coordinate in um (high_voltage_wells.py), and a MOSFET's squares, its
//! width over its length (hot_carriers.py).

#[cfg(test)]
#[path = "python_int_tests.rs"]
mod tests;

/// Python's `n / d`, of a positive `d` below 2**32: the double nearest the
/// quotient, of a tie the even one, as Python rounds it once.
pub fn true_division(n: i128, d: u32) -> f64 {
    assert!(d > 0, "a divisor of 0, which Python refuses");
    true_division_by(n, i128::from(d))
}

/// Python's `n / d`, of a `d` that isn't 0 and whose magnitude is below
/// 2**64, as a MOSFET's length is (hot_carriers.py's `squares`): the double
/// nearest the quotient, of a tie the even one, as Python rounds it once.
pub fn true_division_by(n: i128, d: i128) -> f64 {
    assert!(d != 0, "a divisor of 0, which Python refuses");
    let negative = (n < 0) != (d < 0);
    let a = n.unsigned_abs();
    let d = d.unsigned_abs();
    assert!(d < 1 << 64, "a divisor past 64 bits");
    let quotient = if a < 1 << 53 && d < 1 << 53 {
        // Each exact as a double, and IEEE's division rounds once.
        a as f64 / d as f64
    } else if a == 0 {
        0.0
    } else {
        // The quotient scaled to 55 or 56 bits, its remainder's being
        // nonzero kept as a sticky bit below them, which the conversion to
        // a double rounds by, once; then scaled back, exactly.
        let bits = |x: u128| 128 - x.leading_zeros() as i32;
        let shift = bits(a) - bits(d) - 55;
        let (num, den) = if shift >= 0 {
            (a, d << shift)
        } else {
            (a << -shift, d)
        };
        let q = num / den;
        let sticky = u128::from(num % den != 0);
        ((q << 1) | sticky) as f64 * 2f64.powi(shift - 1)
    };
    if negative { -quotient } else { quotient }
}
