// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Python's float of an int and its true division of two ints, of ints past
//! any fixed width, as the sign-off checks' sums of areas reach them: the
//! tap contacts' regions' areas (step 15b) and the routing over resistors'
//! shares of a strip (step 15c), which their Python divided as ints.

use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::{ToPrimitive, Zero};

/// The most bits of an int that these read: a sum of fewer than 2^64
/// rectangles' areas, each below 2^128, as their edges are of 64 bits.
pub const BITS: u64 = 192;

/// `n` as Python's `float` of an int makes it: the nearest, ties to the
/// even. For an int of up to 1024 bits, within a float's range; past it,
/// where Python raises an OverflowError, this would give infinity. The
/// checks' ints are of `BITS` at most, well within it.
pub fn to_f64(n: &BigUint) -> f64 {
    debug_assert!(n.bits() <= BITS, "an int within {BITS} bits");
    let bits = n.bits();
    if bits <= 64 {
        return n.to_u64().expect("64 bits") as f64;
    }
    let shift = bits - 64;
    let top = (n >> shift).to_u64().expect("64 bits");
    let sticky = n.trailing_zeros().is_some_and(|zeros| zeros < shift);
    rounded(top, sticky, i64::try_from(shift).expect("small"))
}

/// `top`, 64 bits, its highest set, and below it bits of which some are
/// set where `sticky`, times 2^`shift`, rounded to 53 bits, to the nearest,
/// ties to the even: exact for a result of a normal float's exponents,
/// which the ints' and their fractions' are; past them it would give
/// infinity or round through the subnormals twice.
fn rounded(top: u64, sticky: bool, shift: i64) -> f64 {
    let (kept, rest) = (top >> 11, top & 0x7ff);
    let up = rest > 0x400 || (rest == 0x400 && (sticky || kept & 1 == 1));
    let exponent = i32::try_from(shift + 11).expect("an exponent of a float");
    (kept + u64::from(up)) as f64 * 2f64.powi(exponent)
}

/// `n / d`, ints, as Python divides them: the float nearest the exact
/// quotient, ties to the even; `d` isn't 0. For a quotient of a normal
/// float's exponents: a fraction of two ints of `BITS` at most is within
/// 2^-192 and 2^192, far within them, where past them Python would raise
/// an OverflowError, or give a subnormal, and this infinity or a subnormal
/// rounded twice.
pub fn divided(n: &BigUint, d: &BigUint) -> f64 {
    debug_assert!(
        n.bits() <= BITS && d.bits() <= BITS,
        "ints within {BITS} bits"
    );
    if n.is_zero() {
        return 0.0;
    }
    // Scaled so that the quotient has 64 bits or more, then its top 64.
    let scale = (64 + d.bits()).saturating_sub(n.bits());
    let (q, r) = (n << scale).div_rem(d);
    let bits = q.bits();
    let shift = bits - 64;
    let top = (&q >> shift).to_u64().expect("64 bits");
    let sticky = !r.is_zero() || q.trailing_zeros().is_some_and(|zeros| zeros < shift);
    let scale = i64::try_from(scale).expect("small");
    rounded(top, sticky, i64::try_from(shift).expect("small") - scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Python's int division and float of an int, correctly rounded.
    #[test]
    fn python_s_int_arithmetic() {
        let two = BigUint::from(2u8);
        let n = two.pow(190) + 1u8;
        let d = BigUint::from(3u8).pow(100);
        assert_eq!(divided(&n, &d), 3_044_904_697.468_693_3);
        let n = two.pow(129) + two.pow(76) + 1u8;
        assert_eq!(to_f64(&n), 6.805_647_338_418_771e38);
        assert_eq!(divided(&BigUint::from(1u8), &BigUint::from(3u8)), 1.0 / 3.0);
    }
}
