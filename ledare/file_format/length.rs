// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A `ledare.Length` in nm.

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};

/// Why a `ledare.Length` has no value in nm. The values are in µm, as the
/// length writes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LengthError {
    /// Neither `nm` nor `um` is set.
    NoValue,
    /// `um` is infinite or NaN.
    NotFinite(f64),
    /// `um` is no whole number of nm.
    NotWhole(f64),
    /// `um` is a number of nm beyond a 64-bit integer.
    Beyond64Bits(f64),
}

/// `length`, a `ledare.Length`, in nm: its `nm`, or its `um`, which must be a
/// whole number of nm, as Python's `units.length_nm` holds it.
pub fn length_nm(length: &DynamicMessage) -> Result<i64, LengthError> {
    let field = |name: &str| {
        length
            .message_descriptor()
            .field_by_name(name)
            .and_then(|field| length.field_by_number(field.number()))
    };
    match (field("nm"), field("um")) {
        (Some(Value::I64(nm)), _) => Ok(*nm),
        (_, Some(Value::F64(um))) => {
            // 2^63, the least magnitude beyond a 64-bit integer, which a
            // double holds exactly.
            const BEYOND: f64 = 9_223_372_036_854_775_808.0;
            if !um.is_finite() {
                return Err(LengthError::NotFinite(*um));
            }
            let scaled = um * 1000.0;
            let rounded = scaled.round();
            if (scaled - rounded).abs() > 1e-6 {
                return Err(LengthError::NotWhole(*um));
            }
            if !(-BEYOND..BEYOND).contains(&rounded) {
                return Err(LengthError::Beyond64Bits(*um));
            }
            Ok(rounded as i64)
        }
        _ => Err(LengthError::NoValue),
    }
}

#[cfg(test)]
#[path = "length_tests.rs"]
mod tests;
