// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The exact arithmetic and the ordered map that the lowering's crates
//! share, where Rust's own would differ from what the lowering computes or
//! has none (proposals/done/lowering_in_rust.md, "Exactness"): division
//! and remainder that round down (floor), as Python's `//` and `%` do,
//! where Rust's `/` and `%` truncate, so that a coordinate below the origin
//! rounds as one above it does; the greatest common divisor; the true
//! division of ints past 64 bits, as a refusal says a length in um; and a
//! map that keeps its keys' order of insertion, which Rust's `HashMap`
//! doesn't, where an order reaches a model, a result or a reason's words.
//! One implementation, which every crate of the lowering reads.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// The quotient of `a` by `b` rounded down (floored), Python's `a // b`,
/// where Rust's `/` rounds towards zero: they differ where the quotient is
/// below 0 and not whole, as of a coordinate below the origin. Panics where
/// `b` is 0, and at `i64::MIN // -1`, whose quotient, 2^63, 64 bits can't
/// hold.
pub fn floor_div(a: i64, b: i64) -> i64 {
    let quotient = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    }
}

/// The remainder of `a` by `b` that goes with `floor_div`, Python's
/// `a % b`: of `b`'s sign, where Rust's `%` takes `a`'s. Panics where `b`
/// is 0.
pub fn floor_mod(a: i64, b: i64) -> i64 {
    // Wrapping only at `i64::MIN % -1`, whose remainder is 0.
    let remainder = a.wrapping_rem(b);
    if remainder != 0 && ((remainder < 0) != (b < 0)) {
        remainder + b
    } else {
        remainder
    }
}

/// `floor_div` of wider ints, as of coordinates that sums, doublings and
/// mirror images take past 64 bits. Panics at `i128::MIN // -1`, whose
/// quotient is 2^127: its operands are a few 64-bit values added or
/// doubled, within 2^70, never `i128::MIN`.
pub fn floor_div_wide(a: i128, b: i128) -> i128 {
    let quotient = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    }
}

/// `floor_mod` of wider ints, the remainder that goes with
/// `floor_div_wide`.
pub fn floor_mod_wide(a: i128, b: i128) -> i128 {
    let remainder = a.wrapping_rem(b);
    if remainder != 0 && ((remainder < 0) != (b < 0)) {
        remainder + b
    } else {
        remainder
    }
}

/// `gcd` of wider ints, as of coordinates' differences that pass 64 bits.
/// Panics at `gcd(i128::MIN, 0)`, which is 2^127: its operands are
/// differences of 64-bit values, within 2^66.
pub fn gcd_wide(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i128::try_from(a).expect("a divisor of 127 bits")
}

/// The greatest common divisor of `a`'s and `b`'s magnitudes, 0 for two
/// zeros. Panics where it is 2^63, as of `i64::MIN` and 0, which 64 bits
/// can't hold.
pub fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i64::try_from(a).expect("a divisor of 63 bits")
}

/// `n / d` as Python divides two ints, of a dividend past 64 bits, as a
/// length that two 64-bit edges span: the float nearest the exact quotient,
/// ties to the even (python_format's `true_divide`, of 64 bits), so that a
/// refusal writes such a length in um as it writes any other. Panics where
/// `d` is 0, and where `n` passes 127 bits, as no sum of a few 64-bit
/// values does.
pub fn true_divide_wide(n: i128, d: i64) -> f64 {
    assert!(d != 0, "division by zero");
    let negative = (n < 0) != (d < 0);
    let (a, b) = (n.unsigned_abs(), u128::from(d.unsigned_abs()));
    const EXACT: u128 = 1 << 53;
    let magnitude = if a == 0 {
        0.0
    } else if a <= EXACT && b <= EXACT {
        // Both are floats exactly, and one division rounds once.
        a as f64 / b as f64
    } else {
        // `a` scaled up to 127 bits, so that the quotient keeps 63 or more
        // of them, `b` being of 64 at most, and whether any more past them
        // are set: rounded to 53 by hand, to the nearest, ties to the even.
        let bits = 128 - a.leading_zeros();
        assert!(bits <= 127, "a dividend of 127 bits at most");
        let scale = 127 - bits;
        let wide = a << scale;
        let (q, sticky) = (wide / b, wide % b != 0);
        let shift = (128 - q.leading_zeros()) - 53;
        let kept = q >> shift;
        let rest = q & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        let up = rest > half || (rest == half && (sticky || kept & 1 == 1));
        // Exact: a whole number of 54 bits at most, times a power of 2.
        (kept + u128::from(up)) as f64 * 2f64.powi(shift as i32 - scale as i32)
    };
    if negative { -magnitude } else { magnitude }
}

/// A map that keeps the order in which its keys were first inserted, a key
/// inserted again keeping its place: where the lowering iterates a mapping
/// whose order reaches a model, a tie-break, a result or a reason's words,
/// as no result may depend on a hash's order (decisions.md, "Results are
/// reproducible, ...").
#[derive(Clone, Debug)]
pub struct Ordered<K, V> {
    entries: Vec<(K, V)>,
    index: HashMap<K, usize>,
}

impl<K: Clone + Eq + Hash, V> Default for Ordered<K, V> {
    fn default() -> Self {
        Ordered {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<K: Clone + Eq + Hash, V> Ordered<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `key`'s value, by the key or a form of it that it borrows as, as a
    /// `HashMap`'s `get` takes a `&str` of a `String` key.
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.get(key).map(|&i| &self.entries[i].1)
    }

    /// `key`'s value, to change in place.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let i = *self.index.get(key)?;
        Some(&mut self.entries[i].1)
    }

    /// Whether it holds `key`.
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.contains_key(key)
    }

    /// Sets `key`'s value, at its place where it has one, else last.
    pub fn insert(&mut self, key: K, value: V) {
        match self.index.get(&key) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    /// `key`'s value, inserted by `make`, last, where it has none.
    pub fn setdefault(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        let i = match self.index.get(&key) {
            Some(&i) => i,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, make()));
                self.entries.len() - 1
            }
        };
        &mut self.entries[i].1
    }

    /// The entries, in the order of their keys' first insertion.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
#[path = "exact_tests.rs"]
mod tests;
