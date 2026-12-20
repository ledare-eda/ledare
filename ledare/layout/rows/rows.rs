// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `rows`: the rows' placement in Rust, ported from Python stage
//! by stage (proposals/done/rows_in_rust.md), each stage tested beside it,
//! which `ledare.layout.rows._placement` calls (placement_extension.rs)
//! where a caller outside the crate needs it (decisions/rows.md, "The rows'
//! placement is a package of its own, ..."). The Stick front end reads a
//! row's pattern and checks a declaration with it too.
//!
//! - [`declarations`]: the rows' declarations, their patterns, what their
//!   constructors refuse and their code (rows/declarations.py, and the
//!   passive rows' and frames' constructors of rows/native.py).
//! - [`checking`]: the rows' own rules, against the circuit's devices
//!   ([`checking::native_problems`]), and which rows are in a well (`in_well`,
//!   which [`planning`] reads).
//! - [`mirroring`]: the devices' and the nets' mirror images, which
//!   rows/inputs.py checks against the schematic's pairs.
//! - [`planning`]: the rows bottom up, each device's fingers split between
//!   its places, its groups turned to share diffusion and for the same
//!   current direction, and the tap rows' kinds, as rows/native.py's
//!   `MosRow` holds a row of transistors.
//! - [`building`]: each row's shapes in its own coordinates, turned and
//!   moved, and a row that a cell records drawn again (signoff/cells/sources.rs).
//! - [`seams`]: the largest space that any rule asks between two layers
//!   across a seam between cells, which a row of cells keeps between its
//!   cells and stacking between a row of cells and the rows that it faces.
//! - [`stacking`]: the rows' places one above the other, a row of cells by
//!   the rules between its shapes and its neighbours' where they face, and
//!   the implants and wells over them, which native placement calls whole,
//!   and the least gap between two rows, which sign-off reads
//!   (signoff/cells/sources.rs).
//! - [`rings`]: a guard ring's columns, where they stand and what they draw,
//!   and a ring's that a cell records drawn again (signoff/cells/sources.rs).
//! - [`taps`]: the tap rows that reach a transistor row, its tap distance
//!   once the rows are placed, and how far apart its tap rows may move,
//!   by the tap distance of the crate `taps`, which native placement calls
//!   whole.
//! - [`instances`]: a row of cells, the cells that the blocks' own layouts
//!   drew, which the placement is given as data, found, mirrored and turned,
//!   side by side by the clearance between their shapes and centred on the
//!   axis, a mirrored row's halves mirror images about it and a lone cell
//!   with an axis of its own on it, moved across by the meets between rows
//!   of cells, their pins on the layout's nets and the layers that their
//!   bound stands for.
//! - [`matched`]: the records of the blocks that rows of cells place, their
//!   matched groups with their members' gates and their channels by
//!   provenance, for the lowering that routes over them.
//! - [`native`]: the rows placed, one frame or frames side by side, passive
//!   rows and rows of cells among them, their contacts, pins, objects and
//!   bounds, the reaches, steps, least gaps and edges, and placing them
//!   again at given gaps (rows/native.py).
//! - [`units`]: a row of capacitor units drawn, each unit on a bottom
//!   plate of its own with a leg on the row's side, at one pitch.
//! - [`messages`]: the placement on messages, `place(PlaceRequest) ->
//!   PlaceResult` (rows/placement.proto).
//! - [`text`]: what these read of Python's text and values, so that their
//!   words are Python's.
//! - [`uncontacted`]: the rows' rule of which shared regions a row of
//!   transistors draws without a contact, of the block's module's series
//!   nodes, and those regions as the placed rows carry them.
//!
//! The stages from [`building`] on raise what their Python raised
//! ([`Error`]).

use std::fmt;

pub mod building;
pub mod checking;
pub mod declarations;
pub mod from_message;
pub mod instances;
pub mod matched;
pub mod messages;
pub mod mirroring;
pub mod native;
pub mod planning;
pub mod rings;
pub mod runs;
pub mod seams;
pub mod stacking;
pub mod taps;
pub mod text;
pub mod uncontacted;
pub mod units;

/// Why a stage from [`building`] on fails: each the error that its Python
/// raised.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The devices' drawing's, a rule's among them (`TechError`), as the
    /// devices raise it.
    Devices(devices::Error),
    /// A `RowsError`, with its words.
    Rows(String),
    /// Python's `AssertionError`, with its words.
    Assertion(String),
    /// Python's `OverflowError`, with its words.
    Overflow(String),
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Self {
        Error::Devices(error)
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Self {
        Error::Devices(devices::Error::Tech(error))
    }
}

impl From<geometry::Empty> for Error {
    fn from(empty: geometry::Empty) -> Self {
        Error::Devices(devices::Error::Empty(empty.0))
    }
}

impl Error {
    /// Python's `ValueError` of its own, with its words.
    pub fn value(words: impl Into<String>) -> Error {
        Error::Devices(devices::Error::Value(words.into()))
    }

    /// A `TechError`, with its words.
    pub fn tech(words: impl Into<String>) -> Error {
        Error::Devices(devices::Error::Tech(tech::Error::Rules(words.into())))
    }

    /// Python's `OverflowError` of a coordinate that a sum puts past 64
    /// bits ([`PAST_64_BITS`]), where the crate's overflow checks would
    /// panic.
    pub fn past_64_bits() -> Error {
        Error::Overflow(PAST_64_BITS.to_string())
    }
}

/// The words of a coordinate that a sum of the crate's puts past 64 bits,
/// which it refuses, as the redraw of a cell's records refuses a move of
/// its own past them (signoff/cells/python.rs's `PAST_64_BITS`).
pub const PAST_64_BITS: &str = "a coordinate past the 64 bits that a Rect or a Transform holds";

/// `a + b`, refused past 64 bits ([`Error::past_64_bits`]).
pub(crate) fn sum(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b).ok_or_else(Error::past_64_bits)
}

/// `a - b`, refused past 64 bits ([`Error::past_64_bits`]).
pub(crate) fn difference(a: i64, b: i64) -> Result<i64> {
    a.checked_sub(b).ok_or_else(Error::past_64_bits)
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Devices(error) => error.fmt(f),
            Error::Rows(words) | Error::Assertion(words) | Error::Overflow(words) => {
                f.write_str(words)
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
#[path = "fixtures_tests.rs"]
pub(crate) mod fixtures;
#[cfg(test)]
mod interface_tests;

pub type Result<T> = std::result::Result<T, Error>;

/// The least of `values`, as Python's `min` of an iterable: its
/// `ValueError` for none.
pub(crate) fn least(values: impl IntoIterator<Item = i64>) -> Result<i64> {
    values
        .into_iter()
        .min()
        .ok_or_else(|| Error::value("min() iterable argument is empty"))
}

/// The most of `values`, as Python's `max` of an iterable: its
/// `ValueError` for none.
pub(crate) fn most(values: impl IntoIterator<Item = i64>) -> Result<i64> {
    values
        .into_iter()
        .max()
        .ok_or_else(|| Error::value("max() iterable argument is empty"))
}

/// Python's `zip(a, b, strict=True)`'s check of two lengths: its
/// `ValueError` where they differ.
pub(crate) fn strictly(a: usize, b: usize) -> Result<()> {
    match a.cmp(&b) {
        std::cmp::Ordering::Equal => Ok(()),
        std::cmp::Ordering::Less => Err(Error::value("zip() argument 2 is longer than argument 1")),
        std::cmp::Ordering::Greater => {
            Err(Error::value("zip() argument 2 is shorter than argument 1"))
        }
    }
}
