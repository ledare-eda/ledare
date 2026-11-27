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
//! checks, rather than wrapping; but the divisions (`floor`, `ceil`) and
//! the arrays of cuts (`primitives::cuts`, `cut_count`) refuse it, as the
//! rules refuse a length past 64 bits (`tech::Error::Overflow`).

use std::fmt;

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

/// `a` divided by `b`, rounded down, as Python's `//` of integers.
pub fn floor(a: i64, b: i64) -> Result<i64> {
    if b == 0 {
        return Err(Error::Tech(tech::Error::NoGrid));
    }
    // Past 64 bits only at i64::MIN by -1, which the rules refuse as a
    // length past them, as tech.rs' `floor_div` does.
    let quotient = a.checked_div(b).ok_or(Error::Tech(tech::Error::Overflow))?;
    Ok(if (a % b != 0) && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    })
}

/// `a` divided by `b`, rounded up: Python's `-(-a // b)`.
pub fn ceil(a: i64, b: i64) -> Result<i64> {
    let overflow = || Error::Tech(tech::Error::Overflow);
    let negated = a.checked_neg().ok_or_else(overflow)?;
    floor(negated, b)?.checked_neg().ok_or_else(overflow)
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
