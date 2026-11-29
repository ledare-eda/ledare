// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What gdstk 0.9.62 holds of a GDS that it reads, and writes of what it
//! holds, for the Rust that writes the bytes that Ledare's Python wrote with
//! gdstk: its reals read and written (`real`, `real_of`), an element's
//! properties as it held them (`held_properties`), a label's or a
//! reference's transform as it wrote it back (`held_transform`), and the
//! dates that it writes (`DATES`).
//!
//! The extraction's flattening reads them (ledare/layout/extraction). The
//! fill holds its own copies (layout/fill/fill.rs), which it takes from this
//! crate when it next changes (proposals/done/layout_in_rust.md, What stays open,
//! "The fill's copies of gdstk's reading").

use std::collections::HashMap;
use std::f64::consts::PI;

use gds::{Property, Real, Transform};

#[cfg(test)]
#[path = "gdstk_held_tests.rs"]
mod tests;

/// The dates that gdstk writes of every structure and of the library, its
/// timestamp, 1 January 2000 (gds.py's `TIMESTAMP`), as GDS's years from
/// 1900.
pub const DATES: [i16; 12] = [100, 1, 1, 0, 0, 0, 100, 1, 1, 0, 0, 0];

/// What gdstk reads of a GDS real (gdsii.cpp's `gdsii_real_to_double`):
/// its 56-bit fraction rounded to an `f64`, times its power of 16.
#[must_use]
pub fn real(real: Real) -> f64 {
    let bits = u64::from_be_bytes(real.bytes());
    let exponent = ((bits & 0x7F00_0000_0000_0000) >> 54) as i64 - 256;
    let mantissa = (bits & 0x00FF_FFFF_FFFF_FFFF) as f64 / 72_057_594_037_927_936.0;
    let result = mantissa * (exponent as f64).exp2();
    if bits & 0x8000_0000_0000_0000 != 0 {
        -result
    } else {
        result
    }
}

/// The GDS real that gdstk writes of `value` (gdsii.cpp's
/// `gdsii_real_from_double`): 0 of zero, -0 too; else its power of 16 one
/// past a quarter of its base-2 logarithm, rounded up, and its fraction
/// truncated to 56 bits. None where that power is past the seven bits of a
/// real's exponent, below 16^-64 or above 16^63, as gdstk's logarithm finds
/// it: gdstk wrapped such an exponent into another byte, a real of another
/// value or sign.
#[must_use]
pub fn real_of(value: f64) -> Option<Real> {
    if value == 0.0 {
        return Some(Real::from_bytes([0; 8]));
    }
    let sign: u64 = if value < 0.0 { 0x80 } else { 0 };
    let value = value.abs();
    let fexp = 0.25 * value.log2();
    let mut exponent = fexp.ceil();
    if exponent == fexp {
        exponent += 1.0;
    }
    let biased = 64.0 + exponent;
    if !(0.0..=127.0).contains(&biased) {
        return None;
    }
    let mantissa = (value * 16f64.powf(14.0 - exponent)) as u64;
    let top = sign + biased as u64;
    Some(Real::from_bytes(
        ((top << 56) | (mantissa & 0x00FF_FFFF_FFFF_FFFF)).to_be_bytes(),
    ))
}

/// A magnification or an angle that no GDS real holds (`real_of`): its
/// record, MAG or ANGLE, and its value, the angle's in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unencodable {
    pub record: &'static str,
    pub value: f64,
}

/// An element's properties as gdstk held them, and wrote them, and as its
/// copies keep them: of an attribute given more than once, its last value
/// in the place of its first; in the reverse of that order.
#[must_use]
pub fn held_properties(properties: &[Property]) -> Vec<Property> {
    let mut held: Vec<Property> = Vec::with_capacity(properties.len());
    let mut at: HashMap<i16, usize> = HashMap::new();
    for property in properties {
        match at.get(&property.attribute) {
            Some(&known) => held[known].value.clone_from(&property.value),
            None => {
                at.insert(property.attribute, held.len());
                held.push(property.clone());
            }
        }
    }
    held.reverse();
    held
}

/// The value of the property `attribute` of properties that gdstk held
/// (`held_properties`), as gdstk's `get_gds_property` gives it, none where
/// it has none.
#[must_use]
pub fn property(held: &[Property], attribute: i16) -> Option<&str> {
    (held.iter())
        .find(|property| property.attribute == attribute)
        .map(|property| property.value.as_str())
}

/// A transform's angle as gdstk held it, in radians (`M_PI / 180.0 *` the
/// degrees that it read), 0 where it has none.
#[must_use]
pub fn radians(transform: Option<&Transform>) -> f64 {
    (transform.and_then(|transform| transform.angle)).map_or(0.0, |angle| PI / 180.0 * real(angle))
}

/// A transform's magnification as gdstk held it, 1 where it has none.
#[must_use]
pub fn magnification(transform: Option<&Transform>) -> f64 {
    (transform.and_then(|transform| transform.magnification)).map_or(1.0, real)
}

/// The transform that gdstk writes of a label or a reference that it holds
/// reflected or not, magnified by `magnification` and turned by `rotation`
/// radians (label.cpp's and reference.cpp's `to_gds`): none where it holds
/// no reflection, a magnification of 1 and an angle of 0, compared as
/// floats, so that an angle of -0 is 0; else its reflection, its
/// magnification where it isn't 1, and its angle where it isn't 0, in
/// degrees, each a real as gdstk encodes one.
///
/// # Errors
///
/// The magnification or the angle that no GDS real holds (`real_of`).
pub fn written_transform(
    reflected: bool,
    magnification: f64,
    rotation: f64,
) -> Result<Option<Transform>, Unencodable> {
    if rotation == 0.0 && magnification == 1.0 && !reflected {
        return Ok(None);
    }
    let encoded =
        |record: &'static str, value: f64| real_of(value).ok_or(Unencodable { record, value });
    let degrees = rotation * (180.0 / PI);
    Ok(Some(Transform {
        flags: if reflected { Transform::REFLECTED } else { 0 },
        magnification: (magnification != 1.0)
            .then(|| encoded("MAG", magnification))
            .transpose()?,
        angle: (rotation != 0.0)
            .then(|| encoded("ANGLE", degrees))
            .transpose()?,
    }))
}

/// A label's or a reference's transform as gdstk read it and wrote it
/// back: its reflection but not its absolute bits, which gdstk didn't hold,
/// and its magnification and its angle as it held them
/// (`written_transform`).
///
/// # Errors
///
/// As `written_transform`'s.
pub fn held_transform(transform: &Transform) -> Result<Option<Transform>, Unencodable> {
    written_transform(
        transform.reflected(),
        magnification(Some(transform)),
        radians(Some(transform)),
    )
}
