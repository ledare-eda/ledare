// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `format_um`: formats whole nanometres in micrometres without
//! floating-point precision loss and without trailing fractional zeros
//! (`places.py`'s `_um`).
//!
//! Shared by the block under test (`//ledare/spec/dut/places:places_rust`) and
//! sign-off's symmetry check (`//ledare/signoff/symmetry:symmetry_rust`).

#[cfg(test)]
#[path = "format_um_tests.rs"]
mod tests;

/// Formats whole nanometres in micrometres without losing precision and
/// without trailing fractional zeros (`places.py`'s `_um`).
#[must_use]
pub fn format_um(nm: i64) -> String {
    let abs = nm.unsigned_abs();
    let whole = abs / 1_000;
    let frac = abs % 1_000;
    let sign = if nm < 0 { "-" } else { "" };
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let frac_str = format!("{frac:03}");
        format!("{sign}{whole}.{}", frac_str.trim_end_matches('0'))
    }
}
