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
//! Derived from CPython 3.12's Objects/longobject.c (`long_hash`),
//! Objects/tupleobject.c (`tuplehash`) and Objects/setobject.c
//! (`set_add_entry`, `set_insert_clean`, `set_table_resize`), Copyright (c)
//! 2001 Python Software Foundation; All Rights Reserved; under the PSF
//! License Agreement, as third_party/licenses/README.md says.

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

/// The order in which Python's set of `keys`, added in their order, each
/// with its hash, iterates, as the hermetic interpreter's set does
/// (CPython 3.12's setobject.c): each key's slot in the table by linear
/// probes and perturbation, the table growing to four times what it holds
/// once three fifths of it are full, and its slots in order. A key equal
/// to one held is left out. Of any key whose hash its caller gives: rows/
/// text.rs's `set_order` of ints by `int`, latchup.rs's of rectangles by
/// their tuples' hashes; the one copy of the table.
pub fn set_order<K: Eq + Clone>(keys: impl IntoIterator<Item = (i64, K)>) -> Vec<K> {
    const LINEAR_PROBES: usize = 9;
    const PERTURB_SHIFT: u32 = 5;
    fn insert_clean<K>(table: &mut [Option<(u64, K)>], hash: u64, key: K) {
        let mask = table.len() - 1;
        let mut perturb = hash;
        let mut i = (hash as usize) & mask;
        loop {
            if table[i].is_none() {
                table[i] = Some((hash, key));
                return;
            }
            if i + LINEAR_PROBES <= mask {
                for j in 1..=LINEAR_PROBES {
                    if table[i + j].is_none() {
                        table[i + j] = Some((hash, key));
                        return;
                    }
                }
            }
            perturb >>= PERTURB_SHIFT;
            i = (i
                .wrapping_mul(5)
                .wrapping_add(1)
                .wrapping_add(perturb as usize))
                & mask;
        }
    }
    let mut table: Vec<Option<(u64, K)>> = vec![None; 8];
    let mut used = 0usize;
    for (signed, key) in keys {
        let hash = signed as u64;
        let mask = table.len() - 1;
        let mut perturb = hash;
        let mut i = (hash as usize) & mask;
        let slot = 'found: loop {
            let probes = if i + LINEAR_PROBES <= mask {
                LINEAR_PROBES
            } else {
                0
            };
            for j in 0..=probes {
                match &table[i + j] {
                    None => break 'found Some(i + j),
                    Some((h, k)) if *h == hash && *k == key => break 'found None,
                    Some(_) => {}
                }
            }
            perturb >>= PERTURB_SHIFT;
            i = (i
                .wrapping_mul(5)
                .wrapping_add(1)
                .wrapping_add(perturb as usize))
                & mask;
        };
        let Some(slot) = slot else {
            continue;
        };
        table[slot] = Some((hash, key));
        used += 1;
        // No key is ever removed, so the table's fill is what it holds.
        if used * 5 < mask * 3 {
            continue;
        }
        let least = if used > 50000 { used * 2 } else { used * 4 };
        let mut size = 8;
        while size <= least {
            size <<= 1;
        }
        let mut grown: Vec<Option<(u64, K)>> = vec![None; size];
        for (h, k) in table.into_iter().flatten() {
            insert_clean(&mut grown, h, k);
        }
        table = grown;
    }
    table.into_iter().flatten().map(|(_, k)| k).collect()
}

#[cfg(test)]
#[path = "python_hash_tests.rs"]
mod tests;
