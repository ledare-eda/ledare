// SPDX-License-Identifier: BSL-1.0
// SPDX-FileCopyrightText: Copyright 2020 Lucas Heitzmann Gabrielli

//! Rust of gdstk 0.9.62's src/gdsii.cpp real-number conversions. See
//! third_party/licenses/README.md for the Boost Software License 1.0.

/// Reads eight GDS real bytes as gdstk's `gdsii_real_to_double` did.
#[must_use]
pub fn real_to_double(bytes: [u8; 8]) -> f64 {
    let bits = u64::from_be_bytes(bytes);
    let exponent = ((bits & 0x7F00_0000_0000_0000) >> 54) as i64 - 256;
    let mantissa = (bits & 0x00FF_FFFF_FFFF_FFFF) as f64 / 72_057_594_037_927_936.0;
    let result = mantissa * (exponent as f64).exp2();
    if bits & 0x8000_0000_0000_0000 != 0 {
        -result
    } else {
        result
    }
}

/// Writes a GDS real as gdstk's `gdsii_real_from_double` did. The fill's
/// original Rust conversion saturates a negative biased exponent to zero.
#[must_use]
pub fn real_from_double(value: f64) -> [u8; 8] {
    if value == 0.0 {
        return [0; 8];
    }
    encode(value, real_exponent(value))
}

/// Writes a real only where its biased exponent fits the seven exponent bits.
#[must_use]
pub fn checked_real_from_double(value: f64) -> Option<[u8; 8]> {
    if value == 0.0 {
        return Some([0; 8]);
    }
    let exponent = real_exponent(value);
    (0.0..=127.0)
        .contains(&(64.0 + exponent))
        .then(|| encode(value, exponent))
}

fn real_exponent(value: f64) -> f64 {
    let fexp = 0.25 * value.abs().log2();
    let mut exponent = fexp.ceil();
    if exponent == fexp {
        exponent += 1.0;
    }
    exponent
}

fn encode(value: f64, exponent: f64) -> [u8; 8] {
    let sign: u64 = if value < 0.0 { 0x80 } else { 0 };
    let mantissa = (value.abs() * 16f64.powf(14.0 - exponent)) as u64;
    let top = (sign + (64.0 + exponent) as u64) & 0xFF;
    let bits = (top << 56) | (mantissa & 0x00FF_FFFF_FFFF_FFFF);
    bits.to_be_bytes()
}
