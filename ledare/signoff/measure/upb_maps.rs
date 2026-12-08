// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `upb_maps`: the bytes of a map field that protobuf's Python
//! writes, deterministically, shared by sign-off pools' planners and readings,
//! the solver gate (`pool_gate`) and the block under test (`dut_records`):
//! each entry its key, field 1, and its value, field 2, which a schema's own
//! writer gives (`map`), with the fields of protobuf's wire format that such
//! writers write (`varint`, `delimited_head`, `delimited`, `double`).
//!
//! Protobuf's Python is upb, whose deterministic encoding writes a map's
//! entries with string keys in an order of its own (`upb_order`): by their
//! bytes, but a key before any key that is its prefix, "body" before "b",
//! where buffa's ordered maps write "b" first. Each entry is its key and its
//! value, both written whatever they are, as buffa writes them. Written
//! from that definition, which the parity of the pools' files with the
//! Python's holds, and from protobuf's wire format; no code of upb's is
//! translated (third_party/licenses/README.md).

use std::cmp::Ordering;
use std::collections::BTreeMap;

/// The order in which upb's deterministic encoding writes two keys of a
/// map: by their bytes, as far as the shorter goes, and of two that agree
/// so far, the longer first.
pub fn upb_order(a: &str, b: &str) -> Ordering {
    let common = a.len().min(b.len());
    a.as_bytes()[..common]
        .cmp(&b.as_bytes()[..common])
        .then_with(|| b.len().cmp(&a.len()))
}

/// `value` as a base-128 varint, onto `out`.
pub fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// The tag and the length of field `number`'s `length` bytes, onto `out`.
pub fn delimited_head(number: u32, length: usize, out: &mut Vec<u8>) {
    varint(u64::from(number << 3 | 2), out);
    varint(length as u64, out);
}

/// Field `number`'s length-delimited `bytes`, onto `out`.
pub fn delimited(number: u32, bytes: &[u8], out: &mut Vec<u8>) {
    delimited_head(number, bytes.len(), out);
    out.extend_from_slice(bytes);
}

/// Field `number`'s double `value`, written whatever it is, as a map's value
/// is, onto `out`.
pub fn double(number: u32, value: f64, out: &mut Vec<u8>) {
    varint(u64::from(number << 3 | 1), out);
    out.extend_from_slice(&value.to_le_bytes());
}

/// A map's field `number` of `entries`, in upb's order (`upb_order`), each
/// an entry of its key, field 1, and its value, which `value` writes as
/// field 2, onto `out`.
pub fn map<V>(
    number: u32,
    entries: &BTreeMap<String, V>,
    mut value: impl FnMut(&V, &mut Vec<u8>),
    out: &mut Vec<u8>,
) {
    let mut ordered: Vec<(&String, &V)> = entries.iter().collect();
    ordered.sort_by(|(a, _), (b, _)| upb_order(a, b));
    for (key, found) in ordered {
        let mut entry = Vec::new();
        delimited(1, key.as_bytes(), &mut entry);
        value(found, &mut entry);
        delimited(number, &entry, out);
    }
}

#[cfg(test)]
#[path = "upb_maps_tests.rs"]
mod tests;
