// SPDX-License-Identifier: HPND-UC-export-US
// SPDX-FileCopyrightText: Copyright (C) 1985, 1990 Regents of the University of California

//! Rust of how Magic 8.3.703, with Ledare's patches
//! (`ext2spice_small_values.patch`, `ext2spice_diode_perimeter.patch`), reads
//! a device's area and perimeter, or its length and width, of its .ext file
//! and prints them in an extracted netlist's card: extflat/EFbuild.c's `efBuildDeviceParams`, a
//! declared parameter's factor or offset, and `efBuildDevice`, a record's
//! value read through a float; extflat/EFread.c's `EFScale` and
//! ext2spice/ext2spice.c's `esScale`; and ext2spice/ext2spice.c's
//! `spcWriteParams`, its cases `a` and `p` of a device's own area and
//! perimeter and `l` and `w` of its length and width, and `esSIvalue`, with
//! `nDecimals` and `morphNumericString`. See
//! third_party/licenses/README.md for Magic's licence and what the
//! translation changed.

/// How a .ext file's `parameters` record scales a device's parameter
/// (`efBuildDeviceParams`): `name*<factor>`, a factor, which `spcWriteParams`
/// prints the parameter of with `%g`; or `name`, `name+<n>` or `name-<n>`,
/// an offset in Magic's units, which it prints of with `esSIvalue`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scaling {
    Factor(f64),
    Offset(i64),
}

/// A declared parameter's value, after its `=`, as `efBuildDeviceParams`
/// reads it: the name that a card prints the parameter by, and its scaling.
/// None where its factor or its offset isn't a number, which `atof` and
/// `atoi` would read a prefix of.
#[must_use]
pub fn declared(value: &str) -> Option<(&str, Scaling)> {
    if let Some((name, factor)) = value.split_once('*') {
        return Some((name, Scaling::Factor(factor.parse().ok()?)));
    }
    if let Some((name, offset)) = value.split_once('+') {
        return Some((name, Scaling::Offset(offset.parse().ok()?)));
    }
    if let Some((name, offset)) = value.split_once('-') {
        return Some((name, Scaling::Offset(-offset.parse::<i64>().ok()?)));
    }
    Some((value, Scaling::Offset(0)))
}

/// `esScale`, ext2spice's scale of a length under `ext2spice scale off`:
/// `units_per_lambda`, the third word of the .ext file's `scale` record,
/// which EFread.c reads with `atof` into a float, `EFScale`, over 100.0,
/// a float (`esScale = EFScale / 100.0`). None where it isn't a number.
#[must_use]
pub fn es_scale(units_per_lambda: &str) -> Option<f32> {
    let lscale = units_per_lambda.parse::<f64>().ok()? as f32;
    Some((f64::from(lscale) / 100.0) as f32)
}

/// A device record's whole parameter `value` as `efBuildDevice` reads it,
/// `(int)(0.5 + (float)atoi(value) * locScale [* locScale])`, of `locScale`
/// 1, as a .ext file's scale is its extraction style's: through a float, so
/// that a value past 2^24 rounds to the float's even neighbour, 22,541,541
/// to 22,541,540. None past an int's range, which `atoi` doesn't read.
#[must_use]
pub fn device_value(value: i64) -> Option<i64> {
    let value = i32::try_from(value).ok()?;
    Some((0.5 + f64::from(value as f32)) as i64)
}

/// What `spcWriteParams` multiplies a device's own area of `parmval` units
/// squared to (its case `a`, of the device's own area) where its parameter
/// carries `factor`, at `es`: the double `parmval · scale · scale · esScale
/// · esScale · factor · 1E-12`, in that order, of `scale` 1, a flat
/// layout's, which it prints with `%g`.
#[must_use]
pub fn factored_area(parmval: i64, es: f32, factor: f64) -> f64 {
    let (scale, es) = (1.0_f64, f64::from(es));
    (parmval as f64) * scale * scale * es * es * factor * 1e-12
}

/// The same of a device's own perimeter of `parmval` units (its case `p`):
/// the double `parmval · scale · esScale · factor · 1E-6`, in that order.
#[must_use]
pub fn factored_perimeter(parmval: i64, es: f32, factor: f64) -> f64 {
    let (scale, es) = (1.0_f64, f64::from(es));
    (parmval as f64) * scale * es * factor * 1e-6
}

/// What `spcWriteParams` writes of a device's own area of `parmval` units
/// squared where its parameter carries `offset` and no factor: `esSIvalue`
/// of the float of `1E-12 · (parmval + offset) · scale · scale · esScale ·
/// esScale`, in metres squared.
#[must_use]
pub fn si_area(parmval: i64, offset: i64, es: f32) -> String {
    let (scale, es) = (1.0_f64, f64::from(es));
    si_value((1e-12 * (parmval + offset) as f64 * scale * scale * es * es) as f32)
}

/// The same of a device's own perimeter of `parmval` units: `esSIvalue` of
/// the float of `1E-6 · (parmval + offset) · scale · esScale`, in metres, as
/// `ext2spice_diode_perimeter.patch` corrects its `1.0E-12`.
#[must_use]
pub fn si_perimeter(parmval: i64, offset: i64, es: f32) -> String {
    let (scale, es) = (1.0_f64, f64::from(es));
    si_value((1e-6 * (parmval + offset) as f64 * scale * es) as f32)
}

/// What `spcWriteParams` writes of a device's length of `parmval` units
/// where its parameter carries `offset` and no factor (its case `l`):
/// `esSIvalue` of the float of `1E-6 · (parmval + offset) · scale · esScale
/// / ldiv`, in metres, of `ldiv` 1, as ext2spice writes a resistor whole,
/// not as a tee of two halves (`ext2spice resistor tee`, off by default).
/// Its case `w` of a device's width is the same product without `ldiv`.
#[must_use]
pub fn si_length(parmval: i64, offset: i64, es: f32) -> String {
    let (scale, es, ldiv) = (1.0_f64, f64::from(es), 1.0_f64);
    si_value((1e-6 * (parmval + offset) as f64 * scale * es / ldiv) as f32)
}

/// `value` as `esSIvalue` writes it, as `ext2spice_small_values.patch`
/// leaves it: of a float, its SI suffix chosen at its magnitude and the
/// value scaled to it as a float (`value *= 1.0E<n>` or `value /= 1.0E<n>`,
/// of a double); then five decimals, or the more that six significant digits
/// take (`nDecimals`), its trailing zeros and a bare point dropped
/// (`morphNumericString`).
#[must_use]
pub fn si_value(value: f32) -> String {
    let magnitude = f64::from(value.abs());
    let times = |by: f64| (f64::from(value) * by) as f32;
    let over = |by: f64| (f64::from(value) / by) as f32;
    let (value, suffix) = if magnitude < 1.0e-21 {
        (0.0, None)
    } else if magnitude < 0.9999e-13 {
        (times(1.0e15), Some('f'))
    } else if magnitude < 1.0001e-10 {
        (times(1.0e12), Some('p'))
    } else if magnitude < 1.0001e-7 {
        (times(1.0e9), Some('n'))
    } else if magnitude < 1.0001e-4 {
        (times(1.0e6), Some('u'))
    } else if magnitude < 1.0001e-2 {
        (times(1.0e3), Some('m'))
    } else if magnitude > 0.9999e9 {
        (over(1.0e9), Some('G'))
    } else if magnitude > 0.9999e3 {
        (over(1.0e3), Some('k'))
    } else {
        (value, None)
    };
    let mut decimals = 5;
    if value != 0.0 {
        let needed = 5 - f64::from(value).abs().log10().floor() as i32;
        decimals = decimals.max(needed);
    }
    let decimals = usize::try_from(decimals).unwrap_or(5);
    let text = trimmed(format!("{:.decimals$}", f64::from(value)));
    match suffix {
        Some(suffix) => format!("{text}{suffix}"),
        None => text,
    }
}

/// `text`, a number with a point, without its trailing zeros and then a
/// bare point (`morphNumericString`).
fn trimmed(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}
