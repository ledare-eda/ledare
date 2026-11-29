// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: Copyright (c) 2005-2023, NumPy Developers

//! `size_to_string` is derived from NumPy 1.26.4's numpy/core/_exceptions.py
//! (`_size_to_string`), Copyright (c) 2005-2023, NumPy Developers; under
//! NumPy's BSD-3-Clause licence, as third_party/licenses/README.md says.

/// NumPy's `_size_to_string` of `bytes`, for its MemoryError's words: in
/// the largest binary unit that leaves at least one of it, to three
/// significant figures, or whole past a thousand.
pub fn size_to_string(bytes: u128) -> String {
    const UNITS: [&str; 7] = ["bytes", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    let bits = 128 - bytes.leading_zeros() as usize;
    let mut unit = (bits.saturating_sub(1)).max(1) / 10;
    let mut units = bytes as f64 / (1u128 << (unit * 10)) as f64;
    if units.round() == 1024.0 {
        unit += 1;
        units /= 1024.0;
    }
    if unit >= UNITS.len() {
        units *= (1u128 << ((unit - (UNITS.len() - 1)) * 10)) as f64;
        unit = UNITS.len() - 1;
    }
    if unit == 0 {
        return format!("{units:.0} {}", UNITS[unit]);
    }
    if units.round() < 1000.0 {
        // Python's `{:#.3g}`: three significant figures, kept with their
        // point.
        let digits = if units >= 99.95 {
            0
        } else if units >= 9.995 {
            1
        } else {
            2
        };
        let text = format!("{units:.digits$}");
        let text = if digits == 0 {
            format!("{text}.")
        } else {
            text
        };
        return format!("{text} {}", UNITS[unit]);
    }
    format!("{units:.0}. {}", UNITS[unit])
}
