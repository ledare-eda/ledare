// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation

//! A portable, platform-independent vector norm (`hypot`), computing
//! identical IEEE-754 bits for every non-NaN result on Linux and macOS (and
//! any other IEEE-754 target) — and a NaN wherever CPython returns one —
//! rather than delegating to the host's libm `f64::hypot`, whose rounding
//! differs across platforms.
//!
//! Uses CPython 3.12's `math.hypot` / `vector_norm` algorithm, kept for
//! cross-platform bit-exactness on non-NaN results rather than for Python
//! compatibility. A crate of its own at `//ledare`, beside `python_format`
//! and `python_float`, so that layout, sign-off and spec crates share it
//! without upward dependencies and a change to it reruns no program that
//! doesn't link it.
//!
//! Derived from CPython 3.12's Modules/mathmodule.c (`math_hypot`,
//! `vector_norm`), Copyright (c) 2001 Python Software Foundation; All Rights
//! Reserved; under the PSF License Agreement, as third_party/licenses/README.md
//! says.

/// The length of the vector of `coordinates`, as CPython 3.12's `math.hypot`
/// computes it (Modules/mathmodule.c, `math_hypot` and `vector_norm`), its own
/// algorithm rather than libm's `hypot`: of their magnitudes, the infinity
/// where one is infinite, else NaN where one is NaN, else 0 or the one alone;
/// else each scaled by a power of two to below 1, squared exactly
/// (`exact_product`), and summed from 1 with each sum's rounding error and
/// each square's low part kept apart (`fast_sum`), which the square root of
/// that less 1 is corrected by to the first order, and scaled back. Where
/// the greatest magnitude is below 2^-1024, so that its scale would overflow,
/// each is divided by the least normal double first, and the length
/// multiplied by it.
pub fn hypot(coordinates: &[f64]) -> f64 {
    let mut magnitudes: Vec<f64> = coordinates.iter().map(|x| x.abs()).collect();
    let mut max = 0.0;
    let mut found_nan = false;
    for &x in &magnitudes {
        found_nan |= x.is_nan();
        if x > max {
            max = x;
        }
    }
    vector_norm(&mut magnitudes, max, found_nan)
}

/// CPython's `vector_norm` of magnitudes `vec`, of which `max` is the
/// greatest that isn't NaN, and `found_nan` whether one is NaN.
fn vector_norm(vec: &mut [f64], max: f64, found_nan: bool) -> f64 {
    if max.is_infinite() {
        return max;
    }
    if found_nan {
        // Return a NaN wherever CPython does; Rust does not fix f64::NAN's
        // sign or payload across versions and targets.
        return f64::NAN;
    }
    if max == 0.0 || vec.len() <= 1 {
        return max;
    }
    let max_e = frexp_exponent(max);
    if max_e < -1023 {
        // When max_e < -1023, 2^-max_e would overflow.
        for x in vec.iter_mut() {
            *x /= f64::MIN_POSITIVE;
        }
        return f64::MIN_POSITIVE * vector_norm(vec, max / f64::MIN_POSITIVE, found_nan);
    }
    let scale = power_of_two(-max_e);
    let (mut csum, mut frac1, mut frac2) = (1.0, 0.0, 0.0);
    for &x in vec.iter() {
        let x = x * scale;
        let (square, low) = exact_product(x, x);
        let (sum, error) = fast_sum(csum, square);
        csum = sum;
        frac1 += low;
        frac2 += error;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let (square, low) = exact_product(-h, h);
    let (sum, error) = fast_sum(csum, square);
    csum = sum;
    frac1 += low;
    frac2 += error;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

/// The exponent that C's `frexp` gives of `x`, a positive finite double: the
/// e of x = m 2^e with m in [0.5, 1), of a subnormal too.
fn frexp_exponent(x: f64) -> i32 {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased != 0 {
        return biased - 1022;
    }
    // A subnormal, its significand times 2^-1074, whose highest bit set is
    // at 63 less its leading zeros.
    let significand = bits & ((1 << 52) - 1);
    (63 - significand.leading_zeros() as i32) - 1073
}

/// 2^k, exactly, as C's `ldexp(1.0, k)` gives it, for k from -1024, a
/// subnormal, to 1023.
fn power_of_two(k: i32) -> f64 {
    debug_assert!((-1024..=1023).contains(&k), "2^{k} is out of range");
    if k >= -1022 {
        f64::from_bits(((k + 1023) as u64) << 52)
    } else {
        f64::from_bits(1 << (52 + (k + 1022)))
    }
}

/// CPython's `dl_fast_sum`: `a + b` and its rounding error, of `a` at least
/// as large as `b` (Ogita, Rump and Oishi's Algorithm 1.1).
fn fast_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    (x, (a - x) + b)
}

/// CPython's `dl_mul`, as it is built by default, with C's `fma`: `x * y`
/// and its rounding error, exactly (Ogita, Rump and Oishi's Algorithm 3.5).
fn exact_product(x: f64, y: f64) -> (f64, f64) {
    let z = x * y;
    (z, x.mul_add(y, -z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_power_of_two_and_an_exponent_are_cs() {
        assert_eq!(power_of_two(0), 1.0);
        assert_eq!(power_of_two(1023).to_bits(), 0x7fe0_0000_0000_0000);
        assert_eq!(power_of_two(-1022), f64::MIN_POSITIVE);
        assert_eq!(power_of_two(-1023), f64::MIN_POSITIVE / 2.0);
        assert_eq!(power_of_two(-1024), f64::MIN_POSITIVE / 4.0);
        assert_eq!(frexp_exponent(1.0), 1);
        assert_eq!(frexp_exponent(0.75), 0);
        assert_eq!(frexp_exponent(f64::MAX), 1024);
        assert_eq!(frexp_exponent(f64::MIN_POSITIVE), -1021);
        assert_eq!(frexp_exponent(f64::MIN_POSITIVE / 2.0), -1022);
        assert_eq!(frexp_exponent(f64::from_bits(1)), -1073);
        assert_eq!(frexp_exponent(f64::from_bits(3)), -1072);
    }

    #[test]
    fn hypot_matches_cpython_3_12_vectors_to_the_bit() {
        let cases: Vec<(Vec<f64>, f64)> = include_str!(env!("HYPOT_CPYTHON"))
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
            .map(|line| {
                let (coordinates, length) = line.split_once('=').expect("a line's '='");
                let value = |bits: &str| {
                    f64::from_bits(u64::from_str_radix(bits, 16).expect("hexadecimal bits"))
                };
                (
                    coordinates.split_whitespace().map(value).collect(),
                    value(length.trim()),
                )
            })
            .collect();
        assert!(cases.len() >= 600, "{} vectors", cases.len());
        for (coordinates, length) in &cases {
            assert_eq!(
                hypot(coordinates).to_bits(),
                length.to_bits(),
                "{coordinates:?}"
            );
        }
    }
}
