// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exact fractions: the exponents of dimensions and of powers of ten, and
//! power degrees. Each is kept in lowest terms with a positive denominator,
//! so that equal fractions are equal values; arithmetic that leaves an `i64`
//! gives `None`, which the unit's error names.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Rational {
    num: i64,
    den: i64,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Rational {
    pub const ZERO: Rational = Rational { num: 0, den: 1 };
    pub const ONE: Rational = Rational { num: 1, den: 1 };
    pub const HALF: Rational = Rational { num: 1, den: 2 };

    /// `num / den` in lowest terms; None for a zero denominator or a
    /// fraction past `i64`.
    pub fn new(num: i64, den: i64) -> Option<Rational> {
        Self::reduced(i128::from(num), i128::from(den))
    }

    fn reduced(num: i128, den: i128) -> Option<Rational> {
        if den == 0 {
            return None;
        }
        let g = gcd(num, den);
        let sign = if den < 0 { -1 } else { 1 };
        let (num, den) = (sign * num / g, sign * den / g);
        // Not i64::MIN, so that a negation stays in range.
        let num = i64::try_from(num).ok().filter(|n| *n != i64::MIN)?;
        Some(Rational {
            num,
            den: i64::try_from(den).ok()?,
        })
    }

    pub fn integer(n: i64) -> Rational {
        Rational::new(n, 1).expect("an i64 but MIN is a fraction")
    }

    pub fn num(self) -> i64 {
        self.num
    }

    pub fn den(self) -> i64 {
        self.den
    }

    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    pub fn is_integer(self) -> bool {
        self.den == 1
    }

    pub fn checked_add(self, other: Rational) -> Option<Rational> {
        let (a, b) = (i128::from(self.den), i128::from(other.den));
        Self::reduced(i128::from(self.num) * b + i128::from(other.num) * a, a * b)
    }

    pub fn checked_sub(self, other: Rational) -> Option<Rational> {
        self.checked_add(-other)
    }

    pub fn checked_mul(self, other: Rational) -> Option<Rational> {
        Self::reduced(
            i128::from(self.num) * i128::from(other.num),
            i128::from(self.den) * i128::from(other.den),
        )
    }

    pub fn checked_div(self, other: Rational) -> Option<Rational> {
        Self::reduced(
            i128::from(self.num) * i128::from(other.den),
            i128::from(self.den) * i128::from(other.num),
        )
    }

    /// The greatest integer at most this.
    pub fn floor(self) -> i64 {
        self.num.div_euclid(self.den)
    }

    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// An integer ("1", "-2") or a fraction ("1/2") as the registry writes
    /// a power degree; "" is 0.
    pub fn parse(text: &str) -> Option<Rational> {
        if text.is_empty() {
            return Some(Rational::ZERO);
        }
        match text.split_once('/') {
            None => text.parse().ok().and_then(|n| Rational::new(n, 1)),
            Some((num, den)) => Rational::new(num.parse().ok()?, den.parse().ok()?),
        }
    }
}

impl std::ops::Neg for Rational {
    type Output = Rational;

    fn neg(self) -> Rational {
        Rational {
            num: -self.num,
            den: self.den,
        }
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}
