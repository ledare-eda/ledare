// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `placed`: what the rows' placement and the routing lowering
//! both read of native rows, apart from the placement (rows/placed.py and
//! rows/facing.py call it through ledare.layout._core, as the lowering may
//! import it but not the placement, proposals/done/rows_in_rust.md, "The
//! extension"; and the old native_ports.py's `vertical_window`, which
//! rows/native/records.rs calls). The rows' crate links it too.
//!
//! - The gaps as a layout states them ([`Gap`]), the latch-up reaches and
//!   steps that placement measures ([`Reach`], [`Apart`], [`StepReach`],
//!   [`Stepped`]), and what both read of the gaps and the frames
//!   ([`aligned`]; which rows each gap lies between, placed.py's
//!   `adjacent`, is model/'s crate `row_gaps`).
//! - The records of the blocks that rows of cells place: their matched
//!   groups with their members' gates ([`MatchedGroup`], [`MatchedMember`])
//!   and their channels by provenance ([`PlacedChannels`]).
//! - [`centroids`]: whether the gaps that a lowering derives could move a
//!   matched group's centroids apart, which Stick's expansion and the
//!   procedural layouts' host both refuse.
//! - [`cell_rules`]: the rules that a placed cell's shapes keep from what
//!   they face, which the rows' placement keeps between cells and rows and
//!   the frames' facing between frames whose rows of cells face.
//! - [`facing`]: which shapes of frames side by side face each other, and
//!   the space that placement keeps between them across.
//! - [`window`]: a pin's landing window on a row's metal.
//!
//! Its answers are Python's, to the bit, its orders and its errors' words
//! too.

use std::fmt;

pub mod cell_rules;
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
/// matching test names it, "XC/M1+M2"; every member by its path, in that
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

/// One single-row vertical alignment link between two frames
/// (placed.proto's `Align.Link`): frame `frame` (1..n-1)'s row `row` stays
/// at its placed vertical offset from frame `reference` (its parent in a
/// spanning tree rooted at frame 0)'s `ref_row`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlignLink {
    pub frame: usize,
    pub reference: usize,
    pub row: String,
    pub ref_row: String,
}

/// Where frames side by side are aligned: their top rows' tops, their
/// bottom rows' bottoms, one named row per frame standing level (rails,
/// single-subcell rows of cells, or self-image passive rows), or a tree of
/// single-row links between frames; none where one frame is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Align {
    Top,
    Bottom,
    Named(Vec<String>),
    Links(Vec<AlignLink>),
}

/// Why [`aligned`] or [`align_links`] has no answer: Python's errors where its
/// rows don't hold what it reads, or a descriptive message for an invalid
/// `Align::Links` spanning tree.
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
    /// An invalid `Align::Links` spanning tree, with its descriptive reason
    /// (shared across `placed`, `LoweredRows`, and Python's `Rows.aligned`).
    InvalidLinks(String),
}

impl fmt::Display for Unaligned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unaligned::NoRows(frame) => f.write_str(&ledare_literals::quoted(frame)),
            Unaligned::Index => f.write_str("tuple index out of range"),
            Unaligned::Unnamed => f.write_str("generator raised StopIteration"),
            Unaligned::InvalidLinks(words) => f.write_str(words),
        }
    }
}

/// Each frame's row that the alignment holds where it stands, by its index
/// among the rows, whose frames are `row_frames` and whose names
/// `row_names`, for the frames `frames`, left to right: its top row for
/// frames aligned at their tops, its bottom row for those aligned at their
/// bottoms, the row of it that `align` names for `Named`, or for `Links`
/// each frame `k >= 1`'s linked row and frame `0`'s first referenced row (or
/// bottom row). Empty where one frame is placed (placed.py's `aligned`).
pub fn aligned(
    frames: &[impl AsRef<str>],
    row_frames: &[impl AsRef<str>],
    row_names: &[impl AsRef<str>],
    align: Option<&Align>,
) -> Result<Vec<usize>, Unaligned> {
    if let Some(Align::Links(_)) = align {
        let links = align_links(frames, row_frames, row_names, align)?;
        if frames.is_empty() {
            return Ok(Vec::new());
        }
        let own = frame_rows_map(frames, row_frames)?;
        let first = links
            .iter()
            .find(|&&(_, reference, _, _)| reference == 0)
            .map(|&(_, _, _, ref_row)| ref_row)
            .unwrap_or_else(|| *own[0].last().expect("frame 0 has a row"));
        let mut found = vec![first; frames.len()];
        for (frame, _, row, _) in links {
            found[frame] = row;
        }
        return Ok(found);
    }
    let own = frame_rows_map(frames, row_frames)?;
    let named: &[String] = match align {
        Some(Align::Named(names)) => names,
        _ => &[],
    };
    let mut found = Vec::with_capacity(frames.len());
    for (k, rows) in own.iter().enumerate() {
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

/// The `n - 1` single-row vertical alignment links between `frames`, each
/// `(frame, reference, row_idx, ref_row_idx)` forming a spanning tree rooted
/// at frame `0`, returned in topological order (parent before child), unifying
/// `Top`, `Bottom`, `Named` (each linking frame `k >= 1` to frame `0`), and
/// `Links`. Empty where fewer than two frames are placed.
pub fn align_links(
    frames: &[impl AsRef<str>],
    row_frames: &[impl AsRef<str>],
    row_names: &[impl AsRef<str>],
    align: Option<&Align>,
) -> Result<Vec<(usize, usize, usize, usize)>, Unaligned> {
    if frames.is_empty() {
        return Ok(Vec::new());
    }
    match align {
        Some(Align::Links(links)) => {
            let why = "where each frame's rows are aligned with another frame's";
            let own = frame_rows_map(frames, row_frames).map_err(|err| match err {
                Unaligned::NoRows(frame) => {
                    Unaligned::InvalidLinks(format!("frame {frame} holds no row, {why}"))
                }
                other => other,
            })?;
            if links.len() + 1 != frames.len() {
                return Err(Unaligned::InvalidLinks(format!(
                    "the frames' alignment gives {} links for {} frames, {why}",
                    links.len(),
                    frames.len()
                )));
            }
            let mut by_frame: Vec<Option<(usize, usize, usize)>> = vec![None; frames.len()];
            for (k, link) in links.iter().enumerate() {
                if link.frame == 0
                    || link.frame >= frames.len()
                    || link.reference >= frames.len()
                    || link.reference == link.frame
                {
                    return Err(Unaligned::InvalidLinks(format!(
                        "align.links[{k}] links frame {} to frame {} out of range, {why}",
                        link.frame, link.reference
                    )));
                }
                if by_frame[link.frame].is_some() {
                    return Err(Unaligned::InvalidLinks(format!(
                        "frame {}: the frames' alignment links it more than once, {why}",
                        frames[link.frame].as_ref()
                    )));
                }
                let row = *own[link.frame]
                    .iter()
                    .find(|&&i| row_names[i].as_ref() == link.row)
                    .ok_or_else(|| {
                        Unaligned::InvalidLinks(format!(
                            "frame {}: the frames' alignment names {}, which is no row of it, \
                             {why}",
                            frames[link.frame].as_ref(),
                            link.row
                        ))
                    })?;
                let ref_row = *own[link.reference]
                    .iter()
                    .find(|&&i| row_names[i].as_ref() == link.ref_row)
                    .ok_or_else(|| {
                        Unaligned::InvalidLinks(format!(
                            "frame {}: the frames' alignment names {}, which is no row of it, \
                             {why}",
                            frames[link.reference].as_ref(),
                            link.ref_row
                        ))
                    })?;
                by_frame[link.frame] = Some((link.reference, row, ref_row));
            }
            // Topological order from root 0: guarantees every link forms a
            // spanning tree rooted at 0 (no cycles).
            let mut children: Vec<Vec<usize>> = vec![Vec::new(); frames.len()];
            for (frame, entry) in by_frame.iter().enumerate().skip(1) {
                let (reference, _, _) = entry.expect("every frame 1..n linked");
                children[reference].push(frame);
            }
            let mut visited = vec![false; frames.len()];
            visited[0] = true;
            let mut resolved = Vec::with_capacity(links.len());
            let mut queue = std::collections::VecDeque::from([0usize]);
            while let Some(parent) = queue.pop_front() {
                for &child in &children[parent] {
                    let (reference, row, ref_row) = by_frame[child].expect("child linked");
                    visited[child] = true;
                    resolved.push((child, reference, row, ref_row));
                    queue.push_back(child);
                }
            }
            if resolved.len() != links.len() {
                let cycle_frame = (1..frames.len())
                    .find(|&f| !visited[f])
                    .expect("unvisited frame in cycle");
                return Err(Unaligned::InvalidLinks(format!(
                    "frame {}: the frames' alignment links form a cycle, {why}",
                    frames[cycle_frame].as_ref()
                )));
            }
            Ok(resolved)
        }
        _ => {
            let held = aligned(frames, row_frames, row_names, align)?;
            Ok((1..frames.len())
                .map(|k| (k, 0, held[k], held[0]))
                .collect())
        }
    }
}

/// Each frame's row indices among `row_frames`, in `frames`' order.
fn frame_rows_map(
    frames: &[impl AsRef<str>],
    row_frames: &[impl AsRef<str>],
) -> Result<Vec<Vec<usize>>, Unaligned> {
    let mut own: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, frame) in row_frames.iter().enumerate() {
        let frame = frame.as_ref();
        match own.iter_mut().find(|(f, _)| *f == frame) {
            Some((_, rows)) => rows.push(i),
            None => own.push((frame, vec![i])),
        }
    }
    let mut found = Vec::with_capacity(frames.len());
    for frame in frames {
        let frame = frame.as_ref();
        let rows = own
            .iter()
            .find(|(f, _)| *f == frame)
            .map(|(_, rows)| rows.clone())
            .ok_or_else(|| Unaligned::NoRows(frame.to_string()))?;
        found.push(rows);
    }
    Ok(found)
}

#[cfg(test)]
#[path = "placed_tests.rs"]
mod tests;
