//! What the lowering's crates compute as Python does, where Rust's own
//! would differ or has none (proposals/lowering_in_rust.md, "Exactness"):
//! Python's floor division and remainder, which Rust's `/` and `%`
//! truncate, `math.gcd`, and its dicts' order of insertion, which Rust's
//! `HashMap` doesn't keep. One implementation, which every crate of the
//! port reads.

use std::collections::HashMap;
use std::hash::Hash;

/// Python's floor division of `a` by `b`, `a // b`: the quotient rounded
/// down, where Rust's `/` rounds towards zero. Panics where `b` is 0, as
/// Python raises, and at `i64::MIN // -1`, whose 2^63 Python's int holds.
pub fn floor_div(a: i64, b: i64) -> i64 {
    let quotient = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    }
}

/// Python's remainder of `a` by `b`, `a % b`: of `b`'s sign, where Rust's
/// `%` takes `a`'s. Panics where `b` is 0, as Python raises.
pub fn floor_mod(a: i64, b: i64) -> i64 {
    // Wrapping only at `i64::MIN % -1`, whose remainder is 0.
    let remainder = a.wrapping_rem(b);
    if remainder != 0 && ((remainder < 0) != (b < 0)) {
        remainder + b
    } else {
        remainder
    }
}

/// Python's floor division `a // b` of wider ints, as of coordinates that
/// sums, doublings and mirror images take past 64 bits (`floor_div`'s).
/// Panics at `i128::MIN // -1`, where Python gives 2^127: its operands are
/// a few 64-bit values added or doubled, within 2^70, never `i128::MIN`.
pub fn floor_div_wide(a: i128, b: i128) -> i128 {
    let quotient = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    }
}

/// Python's remainder `a % b` of wider ints (`floor_mod`'s).
pub fn floor_mod_wide(a: i128, b: i128) -> i128 {
    let remainder = a.wrapping_rem(b);
    if remainder != 0 && ((remainder < 0) != (b < 0)) {
        remainder + b
    } else {
        remainder
    }
}

/// Python's `math.gcd(a, b)` of wider ints, as of coordinates' differences
/// that pass 64 bits (`gcd`'s). Panics at `gcd(i128::MIN, 0)`, 2^127 in
/// Python: its operands are differences of 64-bit values, within 2^66.
pub fn gcd_wide(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i128::try_from(a).expect("a divisor of 127 bits")
}

/// Python's `math.gcd(a, b)`: the greatest common divisor of their
/// magnitudes, 0 for two zeros. Panics where it is 2^63, as of `i64::MIN`
/// and 0, which Python's int holds.
pub fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i64::try_from(a).expect("a divisor of 63 bits")
}

/// A map that keeps the order in which its keys were first inserted, as a
/// Python dict does, a key inserted again keeping its place.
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

    pub fn get(&self, key: &K) -> Option<&V> {
        self.index.get(key).map(|&i| &self.entries[i].1)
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

    /// `key`'s value, inserted by `make` where it has none, as Python's
    /// `setdefault` does.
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
