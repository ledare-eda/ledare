// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation

//! Python's hashes of ints, bools and tuples, as CPython computes them on a
//! 64-bit platform (Objects/longobject.c's `long_hash`, Objects/
//! tupleobject.c's `tuplehash`, the same since 3.8): for `_core`'s value
//! types, whose hash is the tuple of their fields' that their dataclasses
//! hashed (`hash((x0, y0, x1, y1))`), so that a set of them iterates in
//! the order that it did, which a drawing may read (decisions/
//! layout_library.md, "A value type's data may be in both languages, ...").
//! A str's hash is Python's own, by its object, which this combines
//! (`tuple`).
//!
//! Derived from CPython 3.12's Objects/longobject.c (`long_hash`) and
//! Objects/tupleobject.c (`tuplehash`), Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says.

/// Python's modulus of an int's hash, the Mersenne prime 2^61 - 1.
pub const MODULUS: u64 = (1 << 61) - 1;

/// `hash(value)` of an int: its magnitude modulo `MODULUS`, with its sign,
/// and -2 for -1, which CPython keeps for an error.
pub fn int(value: i64) -> i64 {
    // At most MODULUS - 1, which an i64 holds with its sign.
    let magnitude = (value.unsigned_abs() % MODULUS) as i64;
    let hashed = if value < 0 { -magnitude } else { magnitude };
    if hashed == -1 { -2 } else { hashed }
}

/// `hash(value)` of a bool, as of its int.
pub fn bool(value: bool) -> i64 {
    i64::from(value)
}

/// `hash(tuple)` of a tuple whose items hash to `lanes`: CPython's
/// xxHash-like combination of them, with its length.
pub fn tuple(lanes: &[i64]) -> i64 {
    const PRIME_1: u64 = 11_400_714_785_074_694_791;
    const PRIME_2: u64 = 14_029_467_366_897_019_727;
    const PRIME_5: u64 = 2_870_177_450_012_600_261;
    let mut acc = PRIME_5;
    for &lane in lanes {
        acc = acc.wrapping_add((lane as u64).wrapping_mul(PRIME_2));
        acc = acc.rotate_left(31);
        acc = acc.wrapping_mul(PRIME_1);
    }
    // The length, mangled as CPython mangles it, to keep hash(()).
    acc = acc.wrapping_add((lanes.len() as u64) ^ (PRIME_5 ^ 3_527_539));
    if acc == u64::MAX {
        1_546_275_796
    } else {
        acc as i64
    }
}

#[cfg(test)]
#[path = "python_hash_tests.rs"]
mod tests;
