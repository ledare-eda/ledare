// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! upb_maps.rs's tests: upb's order of a map's keys, and a map's bytes,
//! written out by hand, of string and of double values.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use super::{delimited, double, map, upb_order};

/// A key before any key that is its prefix, the rest by their bytes.
#[test]
fn a_key_comes_before_its_prefix() {
    let mut keys = vec!["b", "a", "body", "ab", "abc", "R1", "R10", "R2", ""];
    keys.sort_by(|a, b| upb_order(a, b));
    assert_eq!(keys, ["R10", "R1", "R2", "abc", "ab", "a", "body", "b", ""]);
    assert_eq!(upb_order("same", "same"), Ordering::Equal);
}

/// A map of strings, field 9, each entry its key, then its value, in upb's
/// order; none of no entry.
#[test]
fn a_map_of_strings_in_upbs_order() {
    let given: BTreeMap<String, String> = [("X1", "//t:one"), ("X10", "//t:ten")]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let mut expected = Vec::new();
    for (key, value) in [("X10", "//t:ten"), ("X1", "//t:one")] {
        let mut entry = vec![0x0a, key.len() as u8];
        entry.extend(key.as_bytes());
        entry.extend([0x12, value.len() as u8]);
        entry.extend(value.as_bytes());
        expected.extend([0x4a, entry.len() as u8]);
        expected.extend(entry);
    }
    let mut out = Vec::new();
    map(
        9,
        &given,
        |value, entry| delimited(2, value.as_bytes(), entry),
        &mut out,
    );
    assert_eq!(out, expected);
    let mut none = Vec::new();
    map(9, &BTreeMap::<String, String>::new(), |_, _| {}, &mut none);
    assert_eq!(none, b"");
}

/// A map of doubles, field 1, each value written, -0.0 and 0.0 too.
#[test]
fn a_map_of_doubles_writes_every_value() {
    let given: BTreeMap<String, f64> = [("b", 0.0), ("body", -0.0)]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b))
        .collect();
    let mut out = Vec::new();
    map(1, &given, |value, entry| double(2, *value, entry), &mut out);
    let mut expected = vec![0x0a, 0x0f, 0x0a, 0x04];
    expected.extend(b"body");
    expected.push(0x11);
    expected.extend((-0.0f64).to_le_bytes());
    expected.extend([0x0a, 0x0c, 0x0a, 0x01, b'b', 0x11]);
    expected.extend(0.0f64.to_le_bytes());
    assert_eq!(out, expected);
}

/// A length-delimited field of a length past one byte's varint.
#[test]
fn a_field_of_a_long_length() {
    let mut out = Vec::new();
    delimited(1, &[7; 300], &mut out);
    assert_eq!(&out[..3], [0x0a, 0xac, 0x02]);
    assert_eq!(out.len(), 303);
}
