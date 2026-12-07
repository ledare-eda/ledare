// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of a string-keyed protobuf map field in upb's deterministic
//! encoding order (longer key before any proper prefix, e.g. `"clk_b"` before
//! `"clk"`).
//!
//! Minimal copy of `ledare/signoff/measure/upb_maps.rs` (`upb_order`,
//! `varint`, `delimited`, `map`), kept local because
//! `//ledare/signoff/measure:prepared_rust` restricts its visibility to
//! `signoff`, `spec/gate`, and `toolbox/signoff/pools`. To be folded into a
//! shared crate in a follow-up.

use std::cmp::Ordering;
use std::collections::BTreeMap;

/// The order in which upb's deterministic encoding writes two keys of a map:
/// by their bytes as far as the shorter goes, and of two that agree so far,
/// the longer first (`signoff_prepared::upb_maps::upb_order`).
pub(crate) fn upb_order(a: &str, b: &str) -> Ordering {
    let common = a.len().min(b.len());
    a.as_bytes()[..common]
        .cmp(&b.as_bytes()[..common])
        .then_with(|| b.len().cmp(&a.len()))
}

/// `value` as a base-128 varint, onto `out`.
pub(crate) fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Field `number`'s length-delimited `bytes`, onto `out`.
pub(crate) fn delimited(number: u32, bytes: &[u8], out: &mut Vec<u8>) {
    varint(u64::from(number << 3 | 2), out);
    varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

/// A map's field `number` of `entries`, in upb's order (`upb_order`), each an
/// entry of its key (field 1) and its value (which `value` writes as field 2),
/// onto `out`.
pub(crate) fn map<V>(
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
