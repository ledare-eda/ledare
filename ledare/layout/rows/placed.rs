//! The crate `placed`: what the rows' placement and the routing lowering
//! both read of native rows, apart from the placement (rows/placed.py,
//! rows/facing.py and native_ports.py's `vertical_window`), which
//! ledare.layout._core calls, as the lowering may import it but not the
//! placement (proposals/done/rows_in_rust.md, "The extension"). The rows' crate
//! links it too.
//!
//! - The gaps as a layout states them ([`Gap`]), the latch-up reaches and
//!   steps that placement measures ([`Reach`], [`Apart`], [`StepReach`],
//!   [`Stepped`]), and what both read of the gaps and the frames
//!   ([`adjacent`], [`aligned`]).
//! - The records of the blocks that rows of cells place: their matched
//!   groups with their members' gates ([`MatchedGroup`], [`MatchedMember`])
//!   and their channels by provenance ([`PlacedChannels`]).
//! - [`centroids`]: whether the gaps that a lowering derives could move a
//!   matched group's centroids apart, which Stick's expansion and the
//!   procedural layouts' host both refuse.
//! - [`facing`]: which shapes of frames side by side face each other, and
//!   the space that placement keeps between them across.
//! - [`window`]: a pin's landing window on a row's metal.
//!
//! Its answers are Python's, to the bit, its orders and its errors' words
//! too.

use std::fmt;

pub mod centroids;
pub mod facing;
pub mod window;

/// A gap between two rows' envelopes, or two frames', as a layout states
/// it: pinned at a number of nm, or at least one, which a lowering may
/// widen (`at_least`, `auto` at least 0).
///
/// Mirrored: `ledare.layout.rows.placed.AtLeast`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Pinned(i64),
    AtLeast(i64),
}

impl Gap {
    /// A gap at least `nm`, or the words of the `RowsError` that Python's
    /// `AtLeast(nm)` raises for a length below 0.
    pub fn at_least(nm: i64) -> Result<Gap, String> {
        if nm < 0 {
            return Err(format!(
                "at_least({nm}): a gap is nonnegative integer nanometres"
            ));
        }
        Ok(Gap::AtLeast(nm))
    }
}

impl fmt::Display for Gap {
    /// As Python's repr writes the gap: an int's digits, `auto` or
    /// `at_least(n)`, `AtLeast.__repr__`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Gap::Pinned(nm) => write!(f, "{nm}"),
            Gap::AtLeast(0) => f.write_str("auto"),
            Gap::AtLeast(nm) => write!(f, "at_least({nm})"),
        }
    }
}

/// The one rule between rows that keeps them together: row `upper`'s
/// offset at most `most` nm above row `lower`'s.
///
/// Mirrored: `ledare.layout.rows.placed.Reach`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub lower: String,
    pub upper: String,
    pub most: i64,
    pub reason: String,
}

/// Row `upper`'s offset at least `least` nm above row `lower`'s.
///
/// Mirrored: `ledare.layout.rows.placed.Apart`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Apart {
    pub lower: String,
    pub upper: String,
    pub least: i64,
    pub reason: String,
}

/// A step of a row's latch-up limit as the solve takes it.
///
/// Mirrored: `ledare.layout.rows.placed.StepReach`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReach {
    pub limit: i64,
    pub reach: Reach,
    pub apart: Vec<Apart>,
}

/// A transistor row whose latch-up limit steps as the rows move apart.
///
/// Mirrored: `ledare.layout.rows.placed.Stepped`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stepped {
    pub row: String,
    pub steps: Vec<StepReach>,
}

/// A placed block's matched group, which the rows record for the lowering
/// that routes over it (placed.proto's `MatchedGroup`): its name as the
/// matching test names it, "XC:M1/M2"; every member by its path, in that
/// order; whether it asks for no unrelated conductors and for equal metal
/// coverage over its gates; and its MOSFET members with their gates.
///
/// Mirrored: `ledare.layout.rows.placed.MatchedGroup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedGroup {
    pub group: String,
    pub members: Vec<String>,
    pub no_unrelated_conductors: bool,
    pub equal_metal_coverage: bool,
    pub held: Vec<MatchedMember>,
}

/// A MOSFET member of a placed block's matched group (placed.proto's
/// `MatchedMember`): its path, its terminals' nets in the layout's names,
/// sorted, each once, the cell of the row of cells that holds it, as
/// `Object.cells` names that cell, the row that places it, and its fingers'
/// channels where the rows put them, from the bottom left.
///
/// Mirrored: `ledare.layout.rows.placed.MatchedMember`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedMember {
    pub member: String,
    pub nets: Vec<String>,
    pub instance: String,
    pub row: String,
    pub channels: Vec<geometry::Rect>,
}

/// The channels that one cell of a row of cells draws, at any depth, by
/// provenance (placed.proto's `PlacedChannels`): the cell, as
/// [`MatchedMember::instance`] names it, its row, and every diffusion shape
/// of no net of its drawing's and its blocks', from the bottom left.
///
/// Mirrored: `ledare.layout.rows.placed.PlacedChannels`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedChannels {
    pub instance: String,
    pub row: String,
    pub channels: Vec<geometry::Rect>,
}

/// A shape's bottom or top as frames side by side read it: the row that
/// sets it, by name, and how far above the row's offset it stands.
pub type Edge = (String, i64);

/// A shape's bottom and top ([`Edge`]).
pub type Edges = (Edge, Edge);

/// Where frames side by side are aligned: their top rows' tops, their
/// bottom rows' bottoms, or the middles of the rails of the rows named,
/// one in each frame, left to right; none where one frame is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Align {
    Top,
    Bottom,
    Named(Vec<String>),
}

/// The rows of each gap between rows, the one above and the one below it,
/// by their index among rows top to bottom, frame by frame, whose frames
/// are `frames`: each two neighbours of one frame (placed.py's
/// `adjacent`).
pub fn adjacent(frames: &[impl AsRef<str>]) -> Vec<(usize, usize)> {
    frames
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0].as_ref() == pair[1].as_ref())
        .map(|(i, _)| (i, i + 1))
        .collect()
}

/// Why [`aligned`] has no answer: Python's errors where its rows don't
/// hold what it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unaligned {
    /// Python's `KeyError` of a frame that holds no row.
    NoRows(String),
    /// Python's `IndexError` where `align` names fewer rows than there are
    /// frames, or none.
    Index,
    /// Python's `RuntimeError` where a frame holds no row that `align`
    /// names, as `next` raised `StopIteration` in a generator.
    Unnamed,
}

impl fmt::Display for Unaligned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unaligned::NoRows(frame) => f.write_str(&python_format::repr(frame)),
            Unaligned::Index => f.write_str("tuple index out of range"),
            Unaligned::Unnamed => f.write_str("generator raised StopIteration"),
        }
    }
}

/// Each frame's row that the alignment holds where it stands, by its index
/// among the rows, whose frames are `row_frames` and whose names
/// `row_names`, for the frames `frames`, left to right: its top row for
/// frames aligned at their tops, its bottom row for those aligned at their
/// bottoms, else the row of it that `align` names. Empty where one frame
/// is placed (placed.py's `aligned`).
pub fn aligned(
    frames: &[impl AsRef<str>],
    row_frames: &[impl AsRef<str>],
    row_names: &[impl AsRef<str>],
    align: Option<&Align>,
) -> Result<Vec<usize>, Unaligned> {
    let mut own: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, frame) in row_frames.iter().enumerate() {
        let frame = frame.as_ref();
        match own.iter_mut().find(|(f, _)| *f == frame) {
            Some((_, rows)) => rows.push(i),
            None => own.push((frame, vec![i])),
        }
    }
    let named: &[String] = match align {
        Some(Align::Named(names)) => names,
        _ => &[],
    };
    let mut found = Vec::with_capacity(frames.len());
    for (k, frame) in frames.iter().enumerate() {
        let frame = frame.as_ref();
        let rows = own
            .iter()
            .find(|(f, _)| *f == frame)
            .map(|(_, rows)| rows)
            .ok_or_else(|| Unaligned::NoRows(frame.to_string()))?;
        found.push(match align {
            Some(Align::Top) => rows[0],
            Some(Align::Bottom) => rows[rows.len() - 1],
            _ => {
                let name = named.get(k).ok_or(Unaligned::Index)?;
                *rows
                    .iter()
                    .find(|&&i| row_names[i].as_ref() == name)
                    .ok_or(Unaligned::Unnamed)?
            }
        });
    }
    Ok(found)
}

#[cfg(test)]
#[path = "placed_tests.rs"]
mod tests;
