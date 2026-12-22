// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The devices' drawing from a PDK's rules: the primitives (arrays of cuts,
//! the metal around them and stacks of vias, `primitives`), rows of
//! transistors and of taps (`mos`), and resistors, capacitors and diodes
//! (`passives`), of primitives.py, mos.py and passives.py, which call them
//! through ledare.layout._core (proposals/done/rows_in_rust.md, step 7). The
//! rules are the crate `tech`'s, which tech.py's `Tech` holds, read with
//! the rows' figures that a layout keeps at the least (`LeastRows`), its
//! own option, which goes with each call that reads it.
//!
//! The drawing is Python's, to the bit: lengths are whole nm, a division
//! rounds down as Python's `//` does (`floor`), a rectangle that Python's
//! `Rect` would refuse as empty is an error where Python made it
//! (`geometry::Rect::checked`, whose methods are the Python's that the
//! drawing reads), and shapes, cuts, terminals and the entries of what
//! Python kept in a dict come in Python's order. Arithmetic past 64 bits,
//! which no layout reaches, panics, as the crate is built with overflow
//! checks, rather than wrapping; but the divisions (`floor`, `ceil`), the
//! arrays of cuts (`primitives::cuts`, `cut_count`), the tap rows
//! (`mos::tap_row`) and a row's gates (`mos::mos_row`), the stacks of vias and their rows (`primitives::via`,
//! `row_regions`) and the pads' growth (`enclose_rects`, `at_least`) refuse
//! it, as the rules refuse a length past 64 bits (`tech::Error::Overflow`),
//! by the checked sums below (`plus` and the others).

use std::fmt;

pub mod heads;
pub mod mos;
pub mod passives;
pub mod primitives;

pub use geometry::Rect;

/// The smallest rectangle containing all of `rects`: an error for none, as
/// Python's `Rect.bounding` (`Rect::bounding`).
pub fn bounding(rects: impl IntoIterator<Item = Rect>) -> Result<Rect> {
    Rect::bounding(rects).ok_or_else(|| Error::Value("no rectangles to bound".to_string()))
}

/// A rectangle on a layer, part of `net` ("" for wells, implants and
/// markers, and for diffusion under a gate, until `Layout.finish` gives an
/// n-well the net of its taps): Python's `Shape` as the devices draw it.
///
/// Mirrored: `ledare.layout.cell.Shape`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

impl Shape {
    pub fn new(layer: &str, rect: Rect, net: &str) -> Shape {
        Shape {
            layer: layer.to_string(),
            rect,
            net: net.to_string(),
        }
    }
}

/// A unit of a device that a drawing draws: a resistor's strip, a MIM
/// capacitor's top plate or a MOSFET's channel, where a finger's gate
/// crosses its diffusion. Its device, by its name ("" of a dummy finger of
/// no device), and where it stands, the strip's body between its heads, the
/// plate or the channel, which the drawing's moves move as they move its
/// shapes. The cell records it (cell.proto's `DeviceRect`, in
/// `Geometry.passives` or `Geometry.fingers`), so that a reader tells apart
/// devices of one cell, size and nets by the unit that holds a point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub device: String,
    pub rect: Rect,
}

impl Unit {
    pub fn new(device: &str, rect: Rect) -> Unit {
        Unit {
            device: device.to_string(),
            rect,
        }
    }

    /// The unit at `rect`, as its drawing moves it.
    pub fn at(&self, rect: Rect) -> Unit {
        Unit {
            device: self.device.clone(),
            rect,
        }
    }
}

/// A cut that a device's drawing holds alone on its layer where the size
/// of what it contacts sets how many fit, as a source 0.5 um wide holds
/// one mcon on sky130A: of a transistor (`device`, "MD3") its "source" or
/// its "drain" ("dummy" of a dummy finger's of no device), of a region that
/// two transistors share the one's whose width sets its column, and its butted
/// tap's ("butted tap"); of a resistor its head "a" or "b"; of a row of
/// taps, by the row's name, which its caller gives (`named`), its "tap".
/// A guard ring's column, whose strips join every cut of its pieces, holds
/// none alone. The cell records it
/// (cell.proto's `SizedCut`), so that the redundant cuts' check accepts it
/// by its size, naming what holds it (decisions/signoff.md, "The redundant
/// cuts hold every connection to two cuts ...").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    pub device: String,
    pub terminal: String,
    pub cut: Shape,
}

impl Sized {
    /// The record with its cut's rectangle `rect`, as its drawing moves it.
    pub fn at(&self, rect: Rect) -> Sized {
        Sized {
            cut: Shape {
                rect,
                ..self.cut.clone()
            },
            ..self.clone()
        }
    }
}

/// Of `shapes`, a stack's, the cuts that stand alone on their layer, each
/// recorded for `device`'s `terminal`, in their order: a layer of one cut
/// among them, of the PDK's cuts.
pub fn alone(tech: &tech::Tech, device: &str, terminal: &str, shapes: &[Shape]) -> Vec<Sized> {
    let cuts = &tech.pdk().layout.cuts;
    let of_cut = |s: &&Shape| cuts.iter().any(|c| c.name == s.layer);
    shapes
        .iter()
        .filter(of_cut)
        .filter(|s| shapes.iter().filter(|o| o.layer == s.layer).count() == 1)
        .map(|s| Sized {
            device: device.to_string(),
            terminal: terminal.to_string(),
            cut: s.clone(),
        })
        .collect()
}

/// `sized` with every tap's record of no name given `name`, its row's, as
/// a tap row's caller names it.
pub fn named(sized: &mut [Sized], name: &str) {
    for record in sized.iter_mut() {
        if record.device.is_empty() && record.terminal == "tap" {
            record.device = name.to_string();
        }
    }
}

/// Why a drawing can't be made: each the error that Python's raised.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A rule's error (`TechError`, or Python's own where the rules have
    /// no grid or a length passes 64 bits).
    Tech(tech::Error),
    /// A row that can't be drawn as asked: mos.py's `MosError`.
    Mos(String),
    /// Devices that can't be drawn as asked: passives.py's
    /// `PassivesError`.
    Passives(String),
    /// A rectangle that Python's `Rect` refuses as empty, with its words.
    Empty(Rect),
    /// Python's `ValueError` of its own, as of no rectangles to bound.
    Value(String),
    /// Python's `KeyError`, of the key, a str.
    Key(String),
    /// Python's `KeyError` of an int key, as of a row's end.
    KeyInt(i64),
    /// Python's `IndexError`.
    Index(String),
}

impl From<geometry::Empty> for Error {
    fn from(empty: geometry::Empty) -> Self {
        Error::Empty(empty.0)
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Self {
        Error::Tech(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Tech(error) => error.fmt(f),
            Error::Mos(message)
            | Error::Passives(message)
            | Error::Value(message)
            | Error::Key(message)
            | Error::Index(message) => f.write_str(message),
            Error::Empty(rect) => geometry::Empty(*rect).fmt(f),
            Error::KeyInt(key) => write!(f, "{key}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// A rule's error that Python raised as `TechError`, raised as `into`
/// instead, as the Python caught `TechError` and raised its own with the
/// same words; any other as it is.
pub(crate) fn as_own(error: Error, into: fn(String) -> Error) -> Error {
    match error {
        Error::Tech(tech::Error::Rules(message)) => into(message),
        error => error,
    }
}

/// The rules' refusal of a length past 64 bits (`tech::Error::Overflow`),
/// which Python's ints would hold and no layout reaches: built here alone,
/// off the path of an answer, so that the checked sums below cost an
/// unoptimised build no more than the plain ones that panicked.
#[cold]
#[inline(never)]
pub(crate) fn past_64_bits() -> Error {
    Error::Tech(tech::Error::Overflow)
}

/// `a + b`, refused past 64 bits.
#[inline(always)]
pub(crate) fn plus(a: i64, b: i64) -> Result<i64> {
    let (sum, past) = a.overflowing_add(b);
    if past { Err(past_64_bits()) } else { Ok(sum) }
}

/// `a - b`, refused past 64 bits.
#[inline(always)]
pub(crate) fn minus(a: i64, b: i64) -> Result<i64> {
    let (difference, past) = a.overflowing_sub(b);
    if past {
        Err(past_64_bits())
    } else {
        Ok(difference)
    }
}

/// `a * b`, refused past 64 bits.
#[inline(always)]
pub(crate) fn times(a: i64, b: i64) -> Result<i64> {
    let (product, past) = a.overflowing_mul(b);
    if past {
        Err(past_64_bits())
    } else {
        Ok(product)
    }
}

/// `-a`, refused past 64 bits, at i64::MIN.
#[inline(always)]
pub(crate) fn negated(a: i64) -> Result<i64> {
    let (negative, past) = a.overflowing_neg();
    if past {
        Err(past_64_bits())
    } else {
        Ok(negative)
    }
}

/// `rect`'s width, refused past 64 bits (`Rect::width` panicked there).
#[inline(always)]
pub(crate) fn width_of(rect: &Rect) -> Result<i64> {
    minus(rect.x1, rect.x0)
}

/// `rect`'s height, refused past 64 bits.
#[inline(always)]
pub(crate) fn height_of(rect: &Rect) -> Result<i64> {
    minus(rect.y1, rect.y0)
}

/// `rect`'s area, refused past 64 bits, as `Rect::area` reads it.
#[inline(always)]
pub(crate) fn area_of(rect: &Rect) -> Result<i64> {
    times(width_of(rect)?, height_of(rect)?)
}

/// `rect` grown by `x` and `y` on each side (`Rect::grown`), refused past
/// 64 bits, and refused as empty as Python's `Rect` refused it.
#[inline(always)]
pub(crate) fn grown(rect: &Rect, x: i64, y: i64) -> Result<Rect> {
    Ok(Rect::checked(
        minus(rect.x0, x)?,
        minus(rect.y0, y)?,
        plus(rect.x1, x)?,
        plus(rect.y1, y)?,
    )?)
}

/// `rect` moved by (`dx`, `dy`) (`Rect::moved`), refused past 64 bits.
#[inline(always)]
pub(crate) fn moved(rect: &Rect, dx: i64, dy: i64) -> Result<Rect> {
    Ok(Rect::new(
        plus(rect.x0, dx)?,
        plus(rect.y0, dy)?,
        plus(rect.x1, dx)?,
        plus(rect.y1, dy)?,
    ))
}

/// The rectangle `width` by `height` centred on (`x`, `y`)
/// (`Rect::centered`), refused past 64 bits.
#[inline(always)]
pub(crate) fn centered(x: i64, y: i64, width: i64, height: i64) -> Result<Rect> {
    Rect::checked_centered(x, y, width, height)
        .ok_or_else(past_64_bits)?
        .map_err(Error::from)
}

/// `a` divided by `b`, rounded down, as Python's `//` of integers: refused
/// past 64 bits, at i64::MIN by -1, as tech.rs' `floor_div` refuses it.
#[inline(always)]
pub fn floor(a: i64, b: i64) -> Result<i64> {
    if b == 0 {
        return Err(Error::Tech(tech::Error::NoGrid));
    }
    if b == -1 && a == i64::MIN {
        return Err(past_64_bits());
    }
    let quotient = a / b;
    Ok(if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    })
}

/// `a` divided by `b`, rounded up: Python's `-(-a // b)`, refused past 64
/// bits.
#[inline(always)]
pub fn ceil(a: i64, b: i64) -> Result<i64> {
    negated(floor(negated(a)?, b)?)
}

/// The least of `values`, as Python's `min` of an iterable: an error for
/// none.
pub(crate) fn least(values: impl IntoIterator<Item = i64>) -> Result<i64> {
    values
        .into_iter()
        .min()
        .ok_or_else(|| Error::Value("min() iterable argument is empty".to_string()))
}

/// The most of `values`, as Python's `max` of an iterable: an error for
/// none.
pub(crate) fn most(values: impl IntoIterator<Item = i64>) -> Result<i64> {
    values
        .into_iter()
        .max()
        .ok_or_else(|| Error::Value("max() iterable argument is empty".to_string()))
}

/// An entry of a list of (key, value) pairs that stands for a Python dict,
/// in the order of insertion: a key's value set where it is, else added at
/// the end.
pub(crate) fn put<V>(entries: &mut Vec<(String, V)>, key: &str, value: V) {
    match entries.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => *v = value,
        None => entries.push((key.to_string(), value)),
    }
}

/// The value of `key` in a list of (key, value) pairs that stands for a
/// Python dict.
pub(crate) fn get<'a, V>(entries: &'a [(String, V)], key: &str) -> Option<&'a V> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The value of `key`, or Python's `KeyError` of it.
pub(crate) fn at<'a, V>(entries: &'a [(String, V)], key: &str) -> Result<&'a V> {
    get(entries, key).ok_or_else(|| Error::Key(key.to_string()))
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
