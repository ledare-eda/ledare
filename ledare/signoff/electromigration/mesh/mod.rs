// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mesh of a piece of a net's metal on a layer (mesh.py's `meshed` and
//! `Mesh`): the union of its shapes as cells on the grid of the lines
//! through every shape's edge and every edge of the cuts that join it to
//! another layer, refined within bounds of size and aspect; the faces
//! between neighbouring cells; and the cross-sections, the runs of faces
//! along each grid line from edge to edge of the union, plus diagonal cuts
//! between opposing concave corners where the union narrows diagonally.
//! Each float is the one that mesh.py computed: its ints' arithmetic exact,
//! each division of two ints correctly rounded, and each float operation in
//! its order.
//!
//! Where mesh.py's arithmetic raised, the mesh raises as it did (`Raised`):
//! a count of lines or cells that isn't finite, as `math.ceil` refused it,
//! where coordinates past 2^53 nm round two grid lines to one float; and a
//! size of zero. Where mesh.py would have counted on until memory ran out,
//! the mesh refuses a count past its bounds (`MOST_LINES`, `MOST_CELLS`,
//! `MOST_BLOCKS`) before it allocates, with a MemoryError.

mod discovery;
mod finalize;
mod pruning;
mod trees;
mod union_sweep;
mod visibility;

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use geometry::Rect;

use self::discovery::find_diagonals;
pub(crate) use self::pruning::{DiagonalCut, SplitGrid};
pub(crate) use self::trees::LazyRectTree;
pub(crate) use self::union_sweep::{canonical_min_feature_nm, canonical_union_strips};
#[cfg(test)]
pub(crate) use self::visibility::brute_force_visible_diagonals;
use crate::exact::near_f64_limit;
use crate::{Raised, Sets};

/// The most grid lines along an axis of a mesh.
pub const MOST_LINES: usize = 1 << 24;

/// The most cells of the meshes of a cell when all its nets are held at once:
/// some 37 times the largest network of any block (445,914 nodes).
pub const MOST_CELLS: usize = 1 << 24;

/// The most cells of one net's meshes when nets are streamed one at a time.
pub const MOST_NET_CELLS: usize = MOST_CELLS;

/// The most cells meshed across all nets of a cell when nets are streamed.
pub const MOST_TOTAL_CELLS: usize = 1 << 27;

/// The most rectangles of a mesh's grid, which it marks inside the union
/// or not, a byte each.
pub const MOST_BLOCKS: usize = 1 << 28;

/// The most finalized diagonal cross-sections of one net (or across a cell
/// when nets are collected together).
pub const MOST_DIAGONALS: usize = 1 << 16;

/// The most raw diagonal candidates collected before post-cut KCL pruning
/// for one net (or across a cell when nets are collected together).
pub const MOST_RAW_DIAGONALS: usize = 1 << 18;

/// The most raw diagonal candidates collected across all streamed nets of a
/// cell.
pub const MOST_TOTAL_RAW_DIAGONALS: usize = 1 << 20;

/// The most stored diagonal face and boundary-end entries of one net (or
/// across a cell when nets are collected together).
pub const MOST_DIAGONAL_FACES: usize = 1 << 22;

/// The most geometry inspection steps while searching and finalizing diagonal
/// cross-sections for one net (or across a cell when nets are collected
/// together).
pub const MOST_DIAGONAL_STEPS: usize = 1 << 26;

/// The most geometry inspection steps while searching and finalizing diagonal
/// cross-sections across all streamed nets of a cell.
pub const MOST_TOTAL_DIAGONAL_STEPS: usize = 1 << 29;

/// The most coarse-grid prefix entries allocated to accelerate sound diagonal
/// pruning; beyond this, pruning falls back to budgeted direct scans.
const MOST_PREFIX_ENTRIES: usize = 1 << 20;

/// Which diagonal budget counter was exceeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiagonalLimitKind {
    RawDiagonals,
    Diagonals,
    Faces,
    Steps,
}

/// Exact details recorded when a [`DiagonalBudget`] check refuses work or
/// storage, so callers at the network boundary can distinguish per-net vs.
/// cumulative limits and report accurate counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiagonalRefusal {
    pub kind: DiagonalLimitKind,
    pub needed: usize,
    pub remaining: usize,
}

/// Remaining budgets for diagonal discovery, pruning, and cut storage across a
/// net or cell, refused with a MemoryError before work or allocation runs
/// unbounded.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DiagonalBudget {
    pub raw_diagonals_left: usize,
    pub diagonals_left: usize,
    pub faces_left: usize,
    pub steps_left: usize,
    pub(crate) exceeded: Option<DiagonalRefusal>,
}

impl Default for DiagonalBudget {
    fn default() -> Self {
        Self::with_limits(
            MOST_RAW_DIAGONALS,
            MOST_DIAGONALS,
            MOST_DIAGONAL_FACES,
            MOST_DIAGONAL_STEPS,
        )
    }
}

impl DiagonalBudget {
    pub(crate) const fn with_limits(
        raw_diagonals_left: usize,
        diagonals_left: usize,
        faces_left: usize,
        steps_left: usize,
    ) -> Self {
        Self {
            raw_diagonals_left,
            diagonals_left,
            faces_left,
            steps_left,
            exceeded: None,
        }
    }

    pub(crate) fn take_step(&mut self) -> Result<(), Raised> {
        self.take_steps(1)
    }

    pub(crate) fn take_steps(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.steps_left {
            let remaining = self.steps_left;
            self.exceeded = Some(DiagonalRefusal {
                kind: DiagonalLimitKind::Steps,
                needed: count,
                remaining,
            });
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONAL_STEPS} steps searching diagonal cross-sections \
                 (needed {count}, {remaining} remaining)"
            )));
        }
        self.steps_left -= count;
        Ok(())
    }

    pub(super) fn take_raw_diagonal(&mut self) -> Result<(), Raised> {
        if self.raw_diagonals_left == 0 {
            self.exceeded = Some(DiagonalRefusal {
                kind: DiagonalLimitKind::RawDiagonals,
                needed: 1,
                remaining: 0,
            });
            return Err(Raised::Memory(format!(
                "more than {MOST_RAW_DIAGONALS} diagonal cross-section candidates \
                 (needed 1, 0 remaining)"
            )));
        }
        self.raw_diagonals_left -= 1;
        Ok(())
    }

    pub(super) fn take_diagonal(&mut self) -> Result<(), Raised> {
        if self.diagonals_left == 0 {
            self.exceeded = Some(DiagonalRefusal {
                kind: DiagonalLimitKind::Diagonals,
                needed: 1,
                remaining: 0,
            });
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONALS} diagonal cross-sections (needed 1, 0 remaining)"
            )));
        }
        self.diagonals_left -= 1;
        Ok(())
    }

    pub(crate) fn refuse_faces(&mut self, needed: usize) -> Raised {
        let remaining = self.faces_left;
        self.exceeded = Some(DiagonalRefusal {
            kind: DiagonalLimitKind::Faces,
            needed,
            remaining,
        });
        Raised::Memory(format!(
            "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries \
             (needed {needed}, {remaining} remaining)"
        ))
    }

    pub(crate) fn take_faces(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.faces_left {
            return Err(self.refuse_faces(count));
        }
        self.faces_left -= count;
        Ok(())
    }
}

/// Formats a non-negative integer-valued float count deterministically: exact
/// decimal digits up to 2^53, else Ledare's portable `format_g`.
pub(crate) fn format_float_count(count: f64) -> String {
    if count.is_finite() && count >= 0.0 && count <= ((1u64 << 53) as f64) {
        (count as u64).to_string()
    } else if count.is_finite() {
        python_format::format_g(count)
    } else {
        "overflow".to_string()
    }
}

/// Piece (or layer) mesh counts available once grid lines and cells have been computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PieceMeshCounts {
    pub cells: usize,
    pub blocks: usize,
    pub lines: Option<(usize, usize)>,
}

impl PieceMeshCounts {
    pub(crate) fn from_mesh(mesh: &Mesh) -> Self {
        Self {
            cells: mesh.cells.len(),
            blocks: mesh.blocks.len(),
            lines: Some((mesh.xs.len(), mesh.ys.len())),
        }
    }

    pub(crate) fn format(&self) -> String {
        match self.lines {
            Some((x_lines, y_lines)) => format!(
                "{} cells across {} blocks, {x_lines}x{y_lines} grid lines",
                self.cells, self.blocks,
            ),
            None => format!("{} cells across {} blocks", self.cells, self.blocks),
        }
    }
}

/// Structured details of a mesh-construction `MemoryError`, formatted with
/// piece context in standalone `mesh::meshed` calls and enriched with
/// `(net, layer)` and cell-wide contributor details in `network.rs`.
pub(crate) enum MeshMemoryError {
    Lines {
        axis: Axis,
        lines: f64,
        x_lines: Option<i128>,
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    Blocks {
        columns: i128,
        rows: i128,
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    Cells {
        most: usize,
        counted: f64,
        blocks: usize,
        x_lines: usize,
        y_lines: usize,
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    Diagonal {
        message: String,
        bound: Rect,
        shapes: usize,
        cuts: usize,
        mesh: Option<PieceMeshCounts>,
    },
}

impl MeshMemoryError {
    pub(crate) fn format_standalone(&self) -> String {
        match self {
            Self::Lines {
                axis,
                lines,
                x_lines,
                bound,
                shapes,
                cuts,
            } => {
                let x_ctx = x_lines
                    .map(|nx| format!("; {nx} x grid lines"))
                    .unwrap_or_default();
                format!(
                    "more than {MOST_LINES} grid lines along the {} axis (at least {} lines{x_ctx}) \
                     on piece {bound} ({shapes} shapes, {cuts} cuts)",
                    axis.name(),
                    format_float_count(*lines),
                )
            }
            Self::Blocks {
                columns,
                rows,
                bound,
                shapes,
                cuts,
            } => format!(
                "a mesh's grid of {columns} by {rows} ({} blocks, {}x{} grid lines), more than \
                 {MOST_BLOCKS} blocks, on piece {bound} ({shapes} shapes, {cuts} cuts)",
                columns * rows,
                columns + 1,
                rows + 1,
            ),
            Self::Cells {
                most,
                counted,
                blocks,
                x_lines,
                y_lines,
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {most} cells (at least {} cells across {blocks} blocks, \
                 {x_lines}x{y_lines} grid lines) on piece {bound} ({shapes} shapes, {cuts} cuts)",
                format_float_count(*counted),
            ),
            Self::Diagonal {
                message,
                bound,
                shapes,
                cuts,
                mesh,
            } => match mesh {
                Some(counts) => format!(
                    "{message} on piece {bound} ({shapes} shapes, {cuts} cuts; {})",
                    counts.format(),
                ),
                None => format!("{message} on piece {bound} ({shapes} shapes, {cuts} cuts)"),
            },
        }
    }
}

/// Failure from `meshed_raw_detailed`: either a non-memory error (`Raised`) or
/// a structured memory refusal (`MeshMemoryError`).
pub(crate) enum MeshError {
    Raised(Raised),
    Memory(MeshMemoryError),
}

impl From<Raised> for MeshError {
    fn from(raised: Raised) -> Self {
        Self::Raised(raised)
    }
}

/// Which cross-sections to build on a wire layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerSections {
    /// Build no cross-sections (resistor graph only, as for `matching` or
    /// non-poly metal layers in `poly_currents`/`narrow_poly`).
    None,
    /// Build orthogonal and diagonal cross-sections, pruning any diagonal whose
    /// current density is guaranteed to be bounded by a source-free orthogonal
    /// cutset (inflating multi-section or sign-reversing cutsets by the given
    /// factor, `>= 1.0`).
    CurrentDensity(f64),
    /// Build orthogonal cross-sections and every visible diagonal cross-section
    /// without current-density pruning (needed for `poly` so `narrow_poly`
    /// retains every diagonal boundary potential sample).
    KeepAllDiagonals,
}

impl LayerSections {
    pub(crate) fn has_sections(self) -> bool {
        self != Self::None
    }
}

/// The axis of a grid line: `X` for a line x = const, which the current
/// along x crosses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
        }
    }
}

/// The geometry of a cross-section: either a maximal span along a grid line,
/// or a diagonal cut between two opposing concave corners of the union.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Span {
    /// Along a grid line: `X` for `x = at`, `y` in `[low, high]`; `Y` for
    /// `y = at`, `x` in `[low, high]`.
    Axis {
        axis: Axis,
        at: f64,
        low: f64,
        high: f64,
    },
    /// Across a diagonal between two opposing concave corners `(x0, y0)` and
    /// `(x1, y1)` in exact integer nanometres, with `x0 < x1` and `y0 != y1`.
    Diagonal { x0: i64, y0: i64, x1: i64, y1: i64 },
}

impl Span {
    /// The length of the cross-section in nm.
    pub fn length(self) -> f64 {
        match self {
            Span::Axis { low, high, .. } => high - low,
            Span::Diagonal { x0, y0, x1, y1 } => {
                let dx = (i128::from(x1) - i128::from(x0)) as f64;
                let dy = (i128::from(y1) - i128::from(y0)) as f64;
                portable_hypot::hypot(&[dx, dy])
            }
        }
    }

    /// The midpoint of the cross-section in nm.
    pub fn middle(self) -> (f64, f64) {
        match self {
            Span::Axis {
                axis: Axis::X,
                at,
                low,
                high,
            } => (at, (low + high) / 2.0),
            Span::Axis {
                axis: Axis::Y,
                at,
                low,
                high,
            } => ((low + high) / 2.0, at),
            Span::Diagonal { x0, y0, x1, y1 } => (
                (i128::from(x0) + i128::from(x1)) as f64 / 2.0,
                (i128::from(y0) + i128::from(y1)) as f64 / 2.0,
            ),
        }
    }

    /// Total order keeping `Axis::X` then `Axis::Y` in their original order,
    /// followed by `Diagonal` sections ordered by their exact endpoints.
    pub fn cmp_key(self, other: Self) -> Ordering {
        match (self, other) {
            (
                Span::Axis {
                    axis: a1,
                    at: at1,
                    low: l1,
                    ..
                },
                Span::Axis {
                    axis: a2,
                    at: at2,
                    low: l2,
                    ..
                },
            ) => a1
                .cmp(&a2)
                .then_with(|| at1.partial_cmp(&at2).expect("no NaN"))
                .then_with(|| l1.partial_cmp(&l2).expect("no NaN")),
            (Span::Axis { .. }, Span::Diagonal { .. }) => Ordering::Less,
            (Span::Diagonal { .. }, Span::Axis { .. }) => Ordering::Greater,
            (
                Span::Diagonal {
                    x0: ax0,
                    y0: ay0,
                    x1: ax1,
                    y1: ay1,
                },
                Span::Diagonal {
                    x0: bx0,
                    y0: by0,
                    x1: bx1,
                    y1: by1,
                },
            ) => (ax0, ay0, ax1, ay1).cmp(&(bx0, by0, bx1, by1)),
        }
    }
}

/// A cross-section's run: its span, and each face with its sign (+1 where
/// the face's `a -> b` crosses in the section's positive direction, -1 where
/// `b -> a` does).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub span: Span,
    pub faces: Vec<(usize, i8)>,
}

/// A block of the grid inside the union: its first cell and how many
/// cells along x and along y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub first: usize,
    pub p: usize,
    pub q: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    /// Each block by its grid rectangle (i, j), in the order made.
    pub blocks: BTreeMap<(usize, usize), Block>,
    pub cells: Vec<[f64; 4]>,
    pub a: Vec<usize>,
    pub b: Vec<usize>,
    pub factor: Vec<f64>,
    pub sections: Vec<Run>,
}

/// NumPy's `searchsorted` of `value` in the sorted `lines`, its "left" or
/// its "right" side.
pub(crate) fn searchsorted(lines: &[f64], value: f64, right: bool) -> usize {
    if right {
        lines.partition_point(|&line| line <= value)
    } else {
        lines.partition_point(|&line| line < value)
    }
}

impl Mesh {
    fn ranges(low: f64, high: f64, lines: &[f64], closed: bool) -> Range<usize> {
        let (first, last) = if closed {
            (
                searchsorted(lines, low, false) as i64 - 1,
                searchsorted(lines, high, true) as i64,
            )
        } else {
            (
                searchsorted(lines, low, true) as i64 - 1,
                searchsorted(lines, high, false) as i64,
            )
        };
        let start = first.max(0) as usize;
        let end = last.min(lines.len() as i64 - 1).max(0) as usize;
        start..end.max(start)
    }

    fn cells_in(&self, x0: f64, y0: f64, x1: f64, y1: f64, closed: bool) -> Vec<usize> {
        let mut found = Vec::new();
        for i in Self::ranges(x0, x1, &self.xs, closed) {
            for j in Self::ranges(y0, y1, &self.ys, closed) {
                let Some(block) = self.blocks.get(&(i, j)) else {
                    continue;
                };
                for k in block.first..block.first + block.p * block.q {
                    let [cx0, cy0, cx1, cy1] = self.cells[k];
                    let inside = if closed {
                        cx0 <= x1 && x0 <= cx1 && cy0 <= y1 && y0 <= cy1
                    } else {
                        cx0 < x1 && x0 < cx1 && cy0 < y1 && y0 < cy1
                    };
                    if inside {
                        found.push(k);
                    }
                }
            }
        }
        found
    }

    /// The cells whose closed rectangles hold (x, y).
    pub fn at(&self, x: f64, y: f64) -> Vec<usize> {
        self.cells_in(x, y, x, y, true)
    }

    /// The cells that `rect` overlaps.
    pub fn over(&self, rect: &Rect) -> Vec<usize> {
        self.cells_in(
            rect.x0 as f64,
            rect.y0 as f64,
            rect.x1 as f64,
            rect.y1 as f64,
            false,
        )
    }

    fn face(&mut self, a: usize, b: usize, factor: f64) -> usize {
        self.a.push(a);
        self.b.push(b);
        self.factor.push(factor);
        self.a.len() - 1
    }
}

/// `_edges`: the ends of `spans`, and those of `cuts` between them, sorted.
fn edges(spans: &[(i64, i64)], cuts: &[(i64, i64)]) -> Vec<i64> {
    let mut ends: Vec<i64> = spans.iter().flat_map(|&(a, b)| [a, b]).collect();
    let low = *ends.iter().min().expect("a piece has shapes");
    let high = *ends.iter().max().expect("a piece has shapes");
    ends.extend(
        cuts.iter()
            .flat_map(|&(a, b)| [a, b])
            .filter(|&e| low < e && e < high),
    );
    ends.sort_unstable();
    ends.dedup();
    ends
}

/// Python's true division of two ints, the float nearest the quotient.
fn divided(n: i128, d: i128) -> f64 {
    python_format::true_divide_wide(n, d)
}

/// Python's `math.ceil` of a float: its ceiling, or the ValueError or
/// OverflowError that it raises for a NaN or an infinity, in its words.
fn ceil(value: f64) -> Result<f64, Raised> {
    if value.is_nan() {
        Err(Raised::Value(
            "cannot convert float NaN to integer".to_string(),
        ))
    } else if value.is_infinite() {
        Err(Raised::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ))
    } else {
        Ok(value.ceil())
    }
}

enum PartsError {
    Raised(Raised),
    TooManyLines(f64),
}

impl From<Raised> for PartsError {
    fn from(raised: Raised) -> Self {
        Self::Raised(raised)
    }
}

/// How many parts `_lines` splits each interval between `edges` into, so
/// that none is longer than `size`, counted before any line is made.
/// Raises as `(e1 - e0) / size` and `math.ceil` raised: a
/// ZeroDivisionError for a size of zero, and a ValueError or an
/// OverflowError for a count that isn't finite; and `TooManyLines` for more
/// than `MOST_LINES` lines.
fn parts(edges: &[i64], size: f64) -> Result<Vec<i128>, PartsError> {
    let mut found = Vec::with_capacity(edges.len().saturating_sub(1));
    let mut total = 1.0;
    for pair in edges.windows(2) {
        let span = i128::from(pair[1]) - i128::from(pair[0]);
        if size == 0.0 {
            return Err(PartsError::Raised(Raised::ZeroDivision(
                "float division by zero".to_string(),
            )));
        }
        let n = ceil((span as f64) / size)?.max(1.0);
        total += n;
        if total > MOST_LINES as f64 {
            return Err(PartsError::TooManyLines(total));
        }
        found.push(n as i128);
    }
    Ok(found)
}

/// The lines of `edges` split into `parts`: each line `e0 + (e1 - e0) * k
/// / n`, the product an int, its quotient by `n` correctly rounded, and
/// `e0` added as a float.
fn split(edges: &[i64], parts: &[i128]) -> Vec<f64> {
    let total: i128 = parts.iter().sum();
    let mut found = Vec::with_capacity(total as usize + 1);
    for (pair, &n) in edges.windows(2).zip(parts) {
        let (e0, e1) = (pair[0], pair[1]);
        let span = i128::from(e1) - i128::from(e0);
        for k in 0..n {
            found.push(e0 as f64 + divided(span * k, n));
        }
    }
    found.push(*edges.last().expect("a piece has edges") as f64);
    found
}

/// `_lines`: `edges`, with each interval between them split evenly so that
/// none is longer than `size` (`parts`, `split`), raising as `parts` does
/// before it makes a line.
pub fn lines(edges: &[i64], size: f64) -> Result<Vec<f64>, Raised> {
    let found = parts(edges, size).map_err(|err| match err {
        PartsError::Raised(raised) => raised,
        PartsError::TooManyLines(total) => Raised::Memory(format!(
            "more than {MOST_LINES} grid lines along an axis of a mesh (at least {} lines)",
            format_float_count(total),
        )),
    })?;
    Ok(split(edges, &found))
}

/// How many cells divide a grid rectangle `long` by `short` along `long`
/// within `aspect`: one if it isn't longer than `aspect` times `short`,
/// else `math.ceil(long / (aspect * short))`, raising as that raised for a
/// short side of zero, an infinity.
fn divisions(long: f64, short: f64, aspect: f64) -> Result<f64, Raised> {
    if long > aspect * short {
        ceil(long / (aspect * short))
    } else {
        Ok(1.0)
    }
}

/// A meshed piece before diagonal cuts are resolved against the network's
/// final electrical nodes. When `diagonals` is empty, the face maps and split
/// grid stay empty.
pub(crate) struct RawMesh {
    pub mesh: Mesh,
    pub diagonals: Vec<DiagonalCut>,
    pub(super) split_grid: Option<SplitGrid>,
    pub(super) block_internal: HashMap<(usize, usize), Range<usize>>,
    pub(super) right_faces: HashMap<(usize, usize), Vec<usize>>,
    pub(super) above_faces: HashMap<(usize, usize), Vec<usize>>,
}

/// An electrical node in a piece that either merges multiple mesh cells (from a
/// cut, compact via array, or pin point on a grid line), holds a cut, or holds
/// a pin exit point, with its cells `(local_cell, block_i, block_j)`, their
/// combined cell bounding box, their block-index bounds, whether a cut is
/// attached, and any pin exit points in exact doubled integer coordinates.
pub(crate) struct SpecialNode {
    pub cells: Vec<(usize, usize, usize)>,
    pub bbox: [f64; 4],
    pub i_min: usize,
    pub i_max: usize,
    pub j_min: usize,
    pub j_max: usize,
    pub is_cut: bool,
    pub pin_points: Vec<(i128, i128)>,
}

/// One finalized diagonal cross-section: its signed face cut `run`, and its
/// length-weighted linear-interpolated potential averages on the fixed low and
/// high exterior boundaries of its overlap box (keyed by electrical node root).
pub(crate) struct BuiltDiagonal {
    pub run: Run,
    pub low_end: Vec<(usize, f64)>,
    pub high_end: Vec<(usize, f64)>,
}

/// `meshed`: the mesh of the union of `rects`, the edges of `cuts`, the
/// cuts that join it to another layer, among its grid lines, of at most
/// `most` cells. Raises as `lines` does; an OverflowError or a ValueError
/// where a grid rectangle's count of cells isn't finite, as `math.ceil`
/// raised where two lines round to one float; an OverflowError of the
/// crate's own where the lines fall, past 2^60 nm, where mesh.py meshed
/// cells of other rectangles; a ValueError for a negative `aspect`, which
/// no caller passes, after the size's errors, which keep the Python's
/// precedence; and a MemoryError for a grid of more than `MOST_BLOCKS`
/// rectangles, more than `most` cells, or diagonal work/storage past its
/// bounds. Every count is made before what it counts: the lines' and their
/// product before any line, and the cells' before any cell.
pub fn meshed(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
) -> Result<Mesh, Raised> {
    meshed_with_sections(rects, size, aspect, cuts, most, true)
}

/// As [`meshed`], building cross-section runs only when `with_sections` is
/// true; all cells, blocks, and inter-cell faces are identical either way.
pub(crate) fn meshed_with_sections(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
    with_sections: bool,
) -> Result<Mesh, Raised> {
    let mut budget = DiagonalBudget::default();
    meshed_with_sections_and_budget(rects, size, aspect, cuts, most, with_sections, &mut budget)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_with_sections_and_budget(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
    with_sections: bool,
    budget: &mut DiagonalBudget,
) -> Result<Mesh, Raised> {
    let mut extra_obstacles = LazyRectTree::empty();
    let sections = if with_sections {
        LayerSections::CurrentDensity(1.0)
    } else {
        LayerSections::None
    };
    let mut raw = meshed_raw(
        rects,
        size,
        aspect,
        cuts,
        &mut extra_obstacles,
        most,
        sections,
        budget,
    )?;
    if with_sections && !raw.diagonals.is_empty() {
        let bound = Rect::bounding(rects.iter().copied());
        let counts = PieceMeshCounts::from_mesh(&raw.mesh).format();
        let enrich = |err: Raised| match (err, bound) {
            (Raised::Memory(msg), Some(bound)) => Raised::Memory(format!(
                "{msg} on piece {bound} ({} shapes, {} cuts; {counts})",
                rects.len(),
                cuts.len(),
            )),
            (other, _) => other,
        };
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        let mut cut_roots = HashSet::new();
        for cut in cuts {
            let under = raw.mesh.over(cut);
            if let Some((&first, rest)) = under.split_first() {
                for &k in rest {
                    nodes.union(first, k);
                }
                cut_roots.insert(nodes.find(first));
            }
        }
        let cut_roots: HashSet<usize> = cut_roots.into_iter().map(|r| nodes.find(r)).collect();
        let specials = collect_specials(
            &raw.mesh,
            0,
            &mut |k| nodes.find(k),
            &cut_roots,
            &HashMap::new(),
            budget,
        )
        .map_err(enrich)?;
        let mut face_tree = LazyRectTree::empty();
        let built = raw
            .finalize_diagonals(
                "",
                "",
                0,
                &mut |k| nodes.find(k),
                &specials,
                &mut face_tree,
                sections,
                budget,
            )
            .map_err(enrich)?;
        for item in built {
            raw.mesh.sections.push(item.run);
        }
    }
    Ok(raw.mesh)
}

/// Collects every electrical root in `mesh` (whose cells start at global node
/// `first`) that merges `>= 2` cells of `mesh`, belongs to `cut_roots`, or
/// holds a pin exit point in `pins_by_root`.
pub(crate) fn collect_specials(
    mesh: &Mesh,
    first: usize,
    root_of: &mut impl FnMut(usize) -> usize,
    cut_roots: &HashSet<usize>,
    pins_by_root: &HashMap<usize, Vec<(i128, i128)>>,
    budget: &mut DiagonalBudget,
) -> Result<Vec<SpecialNode>, Raised> {
    budget.take_steps(mesh.cells.len())?;
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for k in 0..mesh.cells.len() {
        *counts.entry(root_of(first + k)).or_default() += 1;
    }
    budget.take_steps(mesh.cells.len())?;
    let mut by_root: HashMap<usize, usize> = HashMap::new();
    let mut specials: Vec<SpecialNode> = Vec::new();
    for (&(i, j), block) in &mesh.blocks {
        for k in block.first..block.first + block.p * block.q {
            let root = root_of(first + k);
            let is_merged = counts.get(&root).copied().unwrap_or(0) > 1;
            let is_cut = cut_roots.contains(&root);
            let has_pin = pins_by_root.contains_key(&root);
            if !is_merged && !is_cut && !has_pin {
                continue;
            }
            let c = mesh.cells[k];
            if let Some(&pos) = by_root.get(&root) {
                let s = &mut specials[pos];
                s.cells.push((k, i, j));
                s.bbox[0] = s.bbox[0].min(c[0]);
                s.bbox[1] = s.bbox[1].min(c[1]);
                s.bbox[2] = s.bbox[2].max(c[2]);
                s.bbox[3] = s.bbox[3].max(c[3]);
                s.i_min = s.i_min.min(i);
                s.i_max = s.i_max.max(i);
                s.j_min = s.j_min.min(j);
                s.j_max = s.j_max.max(j);
            } else {
                let pos = specials.len();
                by_root.insert(root, pos);
                let pin_points = match pins_by_root.get(&root) {
                    Some(pts) => {
                        budget.take_steps(pts.len())?;
                        pts.clone()
                    }
                    None => Vec::new(),
                };
                specials.push(SpecialNode {
                    cells: vec![(k, i, j)],
                    bbox: c,
                    i_min: i,
                    i_max: i,
                    j_min: j,
                    j_max: j,
                    is_cut,
                    pin_points,
                });
            }
        }
    }
    Ok(specials)
}

pub(crate) struct PreparedGrid {
    canonical_rects: Option<Vec<Rect>>,
    x_edges: Vec<i64>,
    y_edges: Vec<i64>,
    pub(crate) xs: Vec<f64>,
    pub(crate) ys: Vec<f64>,
    pub(crate) inside: Vec<bool>,
    divided_blocks: Vec<(usize, usize, usize, usize)>,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
    cells: usize,
}

/// Builds the 1D raw grid lines `(xs, ys)` for `rects` and `cuts` at mesh size
/// `size` without allocating a 2D `inside` grid, returning `None` if `MOST_LINES`
/// is exceeded or any line computation fails or yields non-strictly-increasing
/// coordinates.
pub(crate) fn build_1d_grid_lines(
    rects: &[Rect],
    cuts: &[Rect],
    size: f64,
) -> Option<(Vec<f64>, Vec<f64>)> {
    if rects.is_empty() {
        return None;
    }
    let spans = |along_x: bool, of: &[Rect]| -> Vec<(i64, i64)> {
        of.iter()
            .map(|r| if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) })
            .collect()
    };
    let x_edges = edges(&spans(true, rects), &spans(true, cuts));
    let y_edges = edges(&spans(false, rects), &spans(false, cuts));
    let x_parts = parts(&x_edges, size).ok()?;
    let y_parts = parts(&y_edges, size).ok()?;
    let xs = split(&x_edges, &x_parts);
    let ys = split(&y_edges, &y_parts);
    if xs.len() < 2
        || ys.len() < 2
        || xs.windows(2).any(|pair| pair[1] <= pair[0])
        || ys.windows(2).any(|pair| pair[1] <= pair[0])
    {
        return None;
    }
    Some((xs, ys))
}

/// Computes the exact `(p, q)` aspect-ratio subdivisions of one grid block
/// `(w, h)`, matching `prepare_grid`, returning `None` if `aspect < 0.0`,
/// non-finite, or `p * q > MOST_CELLS`.
pub(crate) fn block_divisions(w: f64, h: f64, aspect: f64) -> Option<(usize, usize)> {
    if aspect < 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let p = divisions(w, h, aspect).ok()?;
    let q = divisions(h, w, aspect).ok()?;
    if !p.is_finite() || !q.is_finite() || p < 1.0 || q < 1.0 || p * q > MOST_CELLS as f64 {
        return None;
    }
    Some((p as usize, q as usize))
}

/// Exposes `Mesh::ranges` to crate-internal footprint verification so local block
/// lookup matches `Mesh::at` and `Mesh::over` bit for bit.
pub(crate) fn mesh_ranges(low: f64, high: f64, lines: &[f64], closed: bool) -> Range<usize> {
    Mesh::ranges(low, high, lines, closed)
}

pub(crate) fn prepare_grid(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
    charge_canonical: bool,
    budget: &mut DiagonalBudget,
) -> Result<PreparedGrid, MeshError> {
    let bound = Rect::bounding(rects.iter().copied()).expect("a piece has shapes");
    // When multiple shapes include coordinates at or past 2^53 nm where f64
    // loses nanometre precision, canonicalize their exact integer union via a
    // budgeted O((N + S) log N) sweep into pairwise-disjoint maximal horizontal
    // strips before building the mesh grid. This removes redundant interior
    // seams, split rectangles, and nested/buried shapes without scanning
    // already-covered grid cells, while keeping single-rectangle mesh.py error
    // semantics untouched.
    let canonical_rects =
        if rects.len() >= 2 && size != 0.0 && !size.is_nan() && rects.iter().any(near_f64_limit) {
            let mut local_budget = DiagonalBudget::default();
            let active_budget: &mut DiagonalBudget = if charge_canonical {
                &mut *budget
            } else {
                &mut local_budget
            };
            let strips = canonical_union_strips(rects, active_budget).map_err(|err| match err {
                Raised::Memory(message) => MeshError::Memory(MeshMemoryError::Diagonal {
                    message,
                    bound,
                    shapes: rects.len(),
                    cuts: cuts.len(),
                    mesh: None,
                }),
                other => MeshError::Raised(other),
            })?;
            (!strips.is_empty()).then_some(strips)
        } else {
            None
        };
    let mesh_rects: &[Rect] = canonical_rects.as_deref().unwrap_or(rects);
    let spans = |along_x: bool, of: &[Rect]| -> Vec<(i64, i64)> {
        of.iter()
            .map(|r| if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) })
            .collect()
    };
    let x_edges = edges(&spans(true, mesh_rects), &spans(true, cuts));
    let y_edges = edges(&spans(false, mesh_rects), &spans(false, cuts));
    let map_parts = |axis: Axis, x_lines: Option<i128>, err: PartsError| match err {
        PartsError::Raised(raised) => MeshError::Raised(raised),
        PartsError::TooManyLines(lines) => MeshError::Memory(MeshMemoryError::Lines {
            axis,
            lines,
            x_lines,
            bound,
            shapes: rects.len(),
            cuts: cuts.len(),
        }),
    };
    let x_parts = parts(&x_edges, size).map_err(|err| map_parts(Axis::X, None, err))?;
    let columns: i128 = x_parts.iter().sum();
    let y_parts =
        parts(&y_edges, size).map_err(|err| map_parts(Axis::Y, Some(columns + 1), err))?;
    let rows: i128 = y_parts.iter().sum();
    if columns * rows > MOST_BLOCKS as i128 {
        return Err(MeshError::Memory(MeshMemoryError::Blocks {
            columns,
            rows,
            bound,
            shapes: rects.len(),
            cuts: cuts.len(),
        }));
    }
    if aspect < 0.0 {
        return Err(MeshError::Raised(Raised::Value(format!(
            "a mesh's aspect of {aspect}"
        ))));
    }
    let (xs, ys) = (split(&x_edges, &x_parts), split(&y_edges, &y_parts));
    for found in [&xs, &ys] {
        if found.windows(2).any(|pair| pair[1] < pair[0]) {
            return Err(MeshError::Raised(Raised::Overflow(
                "a mesh's grid lines fall, its coordinates past what a float \
                 holds to the nanometre"
                    .to_string(),
            )));
        }
    }
    let (columns, rows) = (xs.len() - 1, ys.len() - 1);
    let mut inside = vec![false; columns * rows];
    for r in mesh_rects {
        let (i0, i1) = (
            searchsorted(&xs, r.x0 as f64, false),
            searchsorted(&xs, r.x1 as f64, false),
        );
        let (j0, j1) = (
            searchsorted(&ys, r.y0 as f64, false),
            searchsorted(&ys, r.y1 as f64, false),
        );
        for i in i0..i1.min(columns) {
            for j in j0..j1.min(rows) {
                inside[i * rows + j] = true;
            }
        }
    }
    // Each block inside the union, with how many cells divide it along x
    // and along y, all counted, in the Python's order, before any cell is
    // made.
    let mut divided_blocks = Vec::new();
    let mut cells = 0.0;
    for i in 0..columns {
        for j in 0..rows {
            if !inside[i * rows + j] {
                continue;
            }
            let (w, h) = (xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
            let (p, q) = (divisions(w, h, aspect)?, divisions(h, w, aspect)?);
            // Both at least one: the lines rise, and the aspect isn't negative.
            cells += p * q;
            if cells > most as f64 {
                return Err(MeshError::Memory(MeshMemoryError::Cells {
                    most,
                    counted: cells,
                    blocks: divided_blocks.len() + 1,
                    x_lines: xs.len(),
                    y_lines: ys.len(),
                    bound,
                    shapes: rects.len(),
                    cuts: cuts.len(),
                }));
            }
            divided_blocks.push((i, j, p as usize, q as usize));
        }
    }
    Ok(PreparedGrid {
        canonical_rects,
        x_edges,
        y_edges,
        xs,
        ys,
        inside,
        divided_blocks,
        columns,
        rows,
        cells: cells as usize,
    })
}

fn emit_block_cells_and_internal_faces(
    mesh: &mut Mesh,
    divided_blocks: Vec<(usize, usize, usize, usize)>,
    track: bool,
) -> HashMap<(usize, usize), Range<usize>> {
    let mut block_internal: HashMap<(usize, usize), Range<usize>> = HashMap::new();
    for (i, j, p, q) in divided_blocks {
        let (xs, ys) = (&mesh.xs, &mesh.ys);
        let (x, y) = (xs[i], ys[j]);
        let (w, h) = (xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
        let first = mesh.cells.len();
        mesh.blocks.insert((i, j), Block { first, p, q });
        for s in 0..p {
            for t in 0..q {
                mesh.cells.push([
                    x + w * s as f64 / p as f64,
                    y + h * t as f64 / q as f64,
                    x + w * (s + 1) as f64 / p as f64,
                    y + h * (t + 1) as f64 / q as f64,
                ]);
            }
        }
        let face_start = mesh.a.len();
        for s in 0..p {
            for t in 0..q {
                let k = first + s * q + t;
                if s + 1 < p {
                    mesh.face(k, k + q, (h / q as f64) / (w / p as f64));
                }
                if t + 1 < q {
                    mesh.face(k, k + 1, (w / p as f64) / (h / q as f64));
                }
            }
        }
        if track && face_start < mesh.a.len() {
            block_internal.insert((i, j), face_start..mesh.a.len());
        }
    }
    block_internal
}

type BoundaryFaces = (
    HashMap<(usize, usize), Vec<usize>>,
    HashMap<(usize, usize), Vec<usize>>,
);

fn emit_inter_block_faces_and_runs(
    mesh: &mut Mesh,
    with_sections: bool,
    track: bool,
) -> BoundaryFaces {
    // The runs of faces along each grid line, by (axis, line).
    let mut runs: Runs = BTreeMap::new();
    let mut right_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut above_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let blocks: Vec<((usize, usize), Block)> = mesh.blocks.iter().map(|(k, v)| (*k, *v)).collect();
    for ((i, j), Block { first, p, q }) in blocks {
        if let Some(right) = mesh.blocks.get(&(i + 1, j)).copied() {
            let (xs, ys) = (&mesh.xs, &mesh.ys);
            let (w0, w1) = (xs[i + 1] - xs[i], xs[i + 2] - xs[i + 1]);
            let gap = (w0 / p as f64 + w1 / right.p as f64) / 2.0;
            let (low, high) = (ys[j], ys[j + 1]);
            let left: Vec<Stretch> = (0..q)
                .map(|t| (first + (p - 1) * q + t, low, high, q, t))
                .collect();
            let right_cells: Vec<Stretch> = (0..right.q)
                .map(|t| (right.first + t, low, high, right.q, t))
                .collect();
            let mut tracked = Vec::new();
            add_overlaps(
                mesh,
                &left,
                &right_cells,
                gap,
                with_sections.then_some((&mut runs, (Axis::X, i + 1))),
                track.then_some(&mut tracked),
            );
            if track {
                right_faces.insert((i, j), tracked);
            }
        }
        if let Some(above) = mesh.blocks.get(&(i, j + 1)).copied() {
            let (xs, ys) = (&mesh.xs, &mesh.ys);
            let (h0, h1) = (ys[j + 1] - ys[j], ys[j + 2] - ys[j + 1]);
            let gap = (h0 / q as f64 + h1 / above.q as f64) / 2.0;
            let (low, high) = (xs[i], xs[i + 1]);
            let lower: Vec<Stretch> = (0..p)
                .map(|s| (first + s * q + q - 1, low, high, p, s))
                .collect();
            let upper: Vec<Stretch> = (0..above.p)
                .map(|s| (above.first + s * above.q, low, high, above.p, s))
                .collect();
            let mut tracked = Vec::new();
            add_overlaps(
                mesh,
                &lower,
                &upper,
                gap,
                with_sections.then_some((&mut runs, (Axis::Y, j + 1))),
                track.then_some(&mut tracked),
            );
            if track {
                above_faces.insert((i, j), tracked);
            }
        }
    }
    if with_sections {
        build_axis_runs(mesh, runs);
    }
    (right_faces, above_faces)
}

fn build_axis_runs(mesh: &mut Mesh, runs: Runs) {
    for ((axis, line), mut faces) in runs {
        let place = match axis {
            Axis::X => mesh.xs[line],
            Axis::Y => mesh.ys[line],
        };
        faces.sort_by(|a, b| {
            (a.0, a.1, a.2)
                .partial_cmp(&(b.0, b.1, b.2))
                .expect("no NaN")
        });
        let mut span: Vec<(f64, f64, usize)> = Vec::new();
        for face in faces {
            if let Some(last) = span.last()
                && face.0 > last.1 + 1e-6
            {
                mesh.sections.push(run(axis, place, &span));
                span.clear();
            }
            span.push(face);
        }
        mesh.sections.push(run(axis, place, &span));
    }
}

pub(crate) fn finish_prepared_grid(
    prepared: PreparedGrid,
    rects: &[Rect],
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, MeshError> {
    let with_sections = sections.has_sections();
    let bound = Rect::bounding(rects.iter().copied()).expect("a piece has shapes");
    let already_canonical = prepared.canonical_rects.is_some();
    let mesh_rects: &[Rect] = prepared.canonical_rects.as_deref().unwrap_or(rects);
    let (diagonals, split_grid) = if with_sections {
        find_diagonals(
            mesh_rects,
            already_canonical,
            &prepared.x_edges,
            &prepared.y_edges,
            &prepared.xs,
            &prepared.ys,
            &prepared.inside,
            &prepared.divided_blocks,
            prepared.columns,
            prepared.rows,
            cuts,
            extra_obstacles,
            sections,
            budget,
        )
        .map_err(|err| match err {
            Raised::Memory(message) => MeshError::Memory(MeshMemoryError::Diagonal {
                message,
                bound,
                shapes: rects.len(),
                cuts: cuts.len(),
                mesh: Some(PieceMeshCounts {
                    cells: prepared.cells,
                    blocks: prepared.divided_blocks.len(),
                    lines: Some((prepared.xs.len(), prepared.ys.len())),
                }),
            }),
            other => MeshError::Raised(other),
        })?
    } else {
        (Vec::new(), None)
    };
    drop(prepared.inside);
    let mut mesh = Mesh {
        xs: prepared.xs,
        ys: prepared.ys,
        cells: Vec::with_capacity(prepared.cells),
        ..Mesh::default()
    };
    let track = with_sections && !diagonals.is_empty();
    let block_internal =
        emit_block_cells_and_internal_faces(&mut mesh, prepared.divided_blocks, track);
    let (right_faces, above_faces) =
        emit_inter_block_faces_and_runs(&mut mesh, with_sections, track);
    Ok(RawMesh {
        mesh,
        diagonals,
        split_grid,
        block_internal,
        right_faces,
        above_faces,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_raw_detailed(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    most: usize,
    sections: LayerSections,
    charge_canonical: bool,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, MeshError> {
    let prepared = prepare_grid(rects, size, aspect, cuts, most, charge_canonical, budget)?;
    finish_prepared_grid(prepared, rects, cuts, extra_obstacles, sections, budget)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_raw(
    rects: &[Rect],
    size: f64,
    aspect: f64,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    most: usize,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, Raised> {
    meshed_raw_detailed(
        rects,
        size,
        aspect,
        cuts,
        extra_obstacles,
        most,
        sections,
        sections.has_sections(),
        budget,
    )
    .map_err(|err| match err {
        MeshError::Raised(raised) => raised,
        MeshError::Memory(memory) => Raised::Memory(memory.format_standalone()),
    })
}

fn run(axis: Axis, at: f64, span: &[(f64, f64, usize)]) -> Run {
    Run {
        span: Span::Axis {
            axis,
            at,
            low: span[0].0,
            high: span[span.len() - 1].1,
        },
        faces: span.iter().map(|f| (f.2, 1)).collect(),
    }
}

/// A face along a grid line: its stretch's ends and its index.
type Along = (f64, f64, usize);

/// The runs of faces along each grid line, keyed by `(axis, line)`.
type Runs = BTreeMap<(Axis, usize), Vec<Along>>;

/// A cell along a shared edge: its index, the edge's ends, how many cells
/// divide the edge and which one it is.
type Stretch = (usize, f64, f64, usize, usize);

/// `_overlaps`: the faces between two blocks' cells along their shared
/// edge, a face for each pair whose stretches overlap, of their overlap
/// over `gap`; recording each face into `runs` when cross-sections are
/// requested.
fn add_overlaps(
    mesh: &mut Mesh,
    first: &[Stretch],
    second: &[Stretch],
    gap: f64,
    mut runs: Option<(&mut Runs, (Axis, usize))>,
    mut tracked: Option<&mut Vec<usize>>,
) {
    for &(k, low, high, n, t) in first {
        let a0 = low + (high - low) * t as f64 / n as f64;
        let a1 = low + (high - low) * (t + 1) as f64 / n as f64;
        for &(m, low2, high2, n2, t2) in second {
            let b0 = low2 + (high2 - low2) * t2 as f64 / n2 as f64;
            let b1 = low2 + (high2 - low2) * (t2 + 1) as f64 / n2 as f64;
            let (lo, hi) = (max(a0, b0), min(a1, b1));
            let shared = hi - lo;
            if shared > 0.0 {
                let face = mesh.face(k, m, shared / gap);
                if let Some((ref mut map, key)) = runs {
                    map.entry(key).or_default().push((lo, hi, face));
                }
                if let Some(ref mut faces) = tracked {
                    faces.push(face);
                }
            }
        }
    }
}

/// Python's `min` of two floats: the first unless the second is less.
pub(super) fn min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// Python's `max` of two floats: the first unless the second is greater.
pub(super) fn max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}
