// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Locally refined, width-adaptive, orientation-symmetric quadtree meshing for
//! a connected metal piece of a net on a wire layer: exact rectilinear union
//! into maximal horizontal/vertical strips (`H_strips`, `V_strips`), `∂U`
//! boundary edges and 270° concave corners, piece-anchored 2:1-balanced
//! quadtree refinement with dynamic exact scaled-integer dyadic coordinates,
//! leaf-local canonical `∂U`/`∂B_k`/`∂F_k` clipping and FVM face construction,
//! final-root orthogonal cross-section extraction with coboundary completion
//! and consistent fixed-offset `poly` sampling, and `H_strips`-based diagonal
//! cross-section discovery with conservative `±∂_G(R)` pruning.

mod clip;
mod coords;
mod discovery;
mod finalize;
pub(crate) mod ortho;
mod ortho_split;
pub(crate) mod pruning;
pub(crate) mod quadtree;
mod strip_bvh;
mod trees;
mod union_sweep;
mod visibility;

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use geometry::Rect;

use self::clip::{FaceGeom, clip_and_build_mesh};
pub use self::coords::MeshSize;
use self::coords::{CoordSpace, ExactCoord, LineKey, LocalCell, LocalCellBvh};
pub(crate) use self::coords::{Dyadic, ExactWorldCoord};
use self::discovery::{DiagonalCut, find_diagonals_from_union};
pub(crate) use self::ortho::{BuiltOrthoSection, OrthoBudget, RootGraph, extract_ortho_sections};
pub use self::ortho::{MOST_ORTHO_STEPS, MOST_SECTION_FACES};
use self::quadtree::validate_aspect;
pub(crate) use self::quadtree::{
    MOST_FEATURE_WORK, PieceFeatures, QUADTREE_COARSE_LOG2, build_piece_features, build_quadtree,
};
pub use self::quadtree::{MOST_QUADTREE_NODES, RootAnchorOverride};
pub(crate) use self::strip_bvh::{WorldRectBvh, partition_symmetric_i128, world_rect_sym_key};
#[cfg(test)]
pub(crate) use self::union_sweep::canonical_min_feature_nm;
pub(crate) use self::union_sweep::{PieceUnion, build_piece_union};
#[cfg(test)]
pub(crate) use self::visibility::brute_force_visible_diagonals;
use crate::{Amount, Raised, Sets};

/// The most cells of the meshes of a cell when all its nets are held at once.
pub const MOST_CELLS: usize = 1 << 24;

/// The most cells of one net's meshes when nets are streamed one at a time.
pub const MOST_NET_CELLS: usize = MOST_CELLS;

/// The most cells meshed across all nets of a cell when nets are streamed.
pub const MOST_TOTAL_CELLS: usize = 1 << 27;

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

/// Remaining budgets for diagonal discovery and finalization across a net or
/// cell, refused with a MemoryError before work or allocation runs unbounded.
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

    /// Normalizes a step-budget exhaustion to zero remaining steps and a
    /// canonical 1-step deficit so orientation- and transpose-symmetric union
    /// sweeps report identical refusal details without exceeding `1x` caller
    /// work.
    pub(crate) fn exhaust_steps(&mut self) -> Raised {
        self.steps_left = 0;
        self.exceeded = Some(DiagonalRefusal {
            kind: DiagonalLimitKind::Steps,
            needed: 1,
            remaining: 0,
        });
        Raised::Memory(format!(
            "more than {MOST_DIAGONAL_STEPS} steps searching diagonal cross-sections \
             (needed 1, 0 remaining)"
        ))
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

    pub(super) fn take_diagonals(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.diagonals_left {
            let remaining = self.diagonals_left;
            self.exceeded = Some(DiagonalRefusal {
                kind: DiagonalLimitKind::Diagonals,
                needed: count,
                remaining,
            });
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONALS} diagonal cross-sections \
                 (needed {count}, {remaining} remaining)"
            )));
        }
        self.diagonals_left -= count;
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

/// Cell-count lower bound carried by `MeshMemoryError::Cells`: either an exact
/// `U384` integer count (`< 2^384`) or a provable exact power-of-two lower
/// bound `2^exp` (`exp >= 64`) when division, multiplication, or summation
/// exceeds `U384`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellCount {
    Exact(crate::exact::U384),
    AtLeastPow2(u32),
}

impl Ord for CellCount {
    fn cmp(&self, other: &Self) -> Ordering {
        match (*self, *other) {
            (Self::Exact(a), Self::Exact(b)) => a.cmp(&b),
            (Self::Exact(a), Self::AtLeastPow2(e)) => {
                if e >= 384 {
                    Ordering::Less
                } else {
                    a.cmp(&crate::exact::U384::ONE.shl(e))
                        .then(Ordering::Greater)
                }
            }
            (Self::AtLeastPow2(e), Self::Exact(b)) => {
                Self::Exact(b).cmp(&Self::AtLeastPow2(e)).reverse()
            }
            (Self::AtLeastPow2(a), Self::AtLeastPow2(b)) => a.cmp(&b),
        }
    }
}

impl PartialOrd for CellCount {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl CellCount {
    pub(crate) const ZERO: Self = Self::Exact(crate::exact::U384::ZERO);

    pub(crate) fn from_usize(v: usize) -> Self {
        Self::Exact(crate::exact::U384::from_u64(v as u64))
    }

    pub(crate) fn from_u384(v: crate::exact::U384) -> Self {
        Self::Exact(v)
    }

    pub(crate) fn at_least_pow2(exp: u32) -> Self {
        Self::AtLeastPow2(exp)
    }

    pub(crate) fn to_usize_exact(self) -> Option<usize> {
        match self {
            Self::Exact(v) => v.to_u128().and_then(|n| usize::try_from(n).ok()),
            Self::AtLeastPow2(_) => None,
        }
    }

    pub(crate) fn mul(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a.checked_mul(b).map_or_else(
                || {
                    let exp = a
                        .bit_len()
                        .saturating_add(b.bit_len())
                        .saturating_sub(2)
                        .max(384);
                    Self::AtLeastPow2(exp)
                },
                Self::Exact,
            ),
            (Self::Exact(a), Self::AtLeastPow2(e)) | (Self::AtLeastPow2(e), Self::Exact(a)) => {
                if a.is_zero() {
                    Self::ZERO
                } else {
                    Self::AtLeastPow2(e.saturating_add(a.bit_len() - 1))
                }
            }
            (Self::AtLeastPow2(a), Self::AtLeastPow2(b)) => Self::AtLeastPow2(a.saturating_add(b)),
        }
    }

    pub(crate) fn exceeds_usize(self, limit: usize) -> bool {
        match self {
            Self::Exact(v) => v > crate::exact::U384::from_u64(limit as u64),
            Self::AtLeastPow2(e) => e >= usize::BITS || (1usize << e) > limit,
        }
    }

    pub(crate) fn add_usize(self, used: usize) -> Self {
        match self {
            Self::Exact(v) => v
                .checked_add(crate::exact::U384::from_u64(used as u64))
                .map_or(Self::AtLeastPow2(384), Self::Exact),
            Self::AtLeastPow2(e) => Self::AtLeastPow2(e),
        }
    }

    pub(crate) fn to_u128_bounded(self) -> Option<u128> {
        match self {
            Self::Exact(v) => v.to_u128().filter(|&n| n <= u128::MAX / 2),
            Self::AtLeastPow2(e) => (e < 127).then(|| 1u128 << e),
        }
    }

    pub(crate) fn format(self) -> String {
        match self {
            Self::Exact(v) => v.to_decimal_string(),
            Self::AtLeastPow2(e) => format!("2^{e}"),
        }
    }
}

/// Order-independent cell-count accumulator: tracks the exact `U384` sum of
/// all exact terms while they fit in 384 bits, and falls back to a commutative,
/// associative, mathematically provable lower bound (`max` over `max_term` and
/// `exact_terms_sum`, or `2^384` when the exact terms alone exceed `U384`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellCountAccum {
    exact_terms_sum: Option<crate::exact::U384>,
    saw_pow2: bool,
    max_term: CellCount,
}

impl CellCountAccum {
    pub(crate) const ZERO: Self = Self {
        exact_terms_sum: Some(crate::exact::U384::ZERO),
        saw_pow2: false,
        max_term: CellCount::ZERO,
    };

    pub(crate) fn add(&mut self, term: CellCount) {
        self.max_term = self.max_term.max(term);
        match term {
            CellCount::Exact(v) => {
                if let Some(sum) = self.exact_terms_sum {
                    self.exact_terms_sum = sum.checked_add(v);
                }
            }
            CellCount::AtLeastPow2(_) => {
                self.saw_pow2 = true;
            }
        }
    }

    pub(crate) fn finish(self) -> CellCount {
        match (self.exact_terms_sum, self.saw_pow2) {
            (Some(sum), false) => CellCount::Exact(sum),
            (Some(sum), true) => self.max_term.max(CellCount::Exact(sum)),
            (None, _) => self.max_term.max(CellCount::AtLeastPow2(384)),
        }
    }
}

/// Piece (or layer) mesh counts for actionable budget diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PieceMeshCounts {
    pub cells: usize,
    pub leaves: usize,
}

impl PieceMeshCounts {
    pub(crate) fn from_mesh(mesh: &Mesh, leaves: usize) -> Self {
        Self {
            cells: mesh.cells.len(),
            leaves,
        }
    }

    pub(crate) fn format(&self) -> String {
        if self.leaves > 0 {
            format!("{} cells across {} leaves", self.cells, self.leaves)
        } else {
            format!("{} cells", self.cells)
        }
    }
}

/// Structured details of a mesh-construction `MemoryError`, formatted with
/// piece context in standalone `mesh::meshed` calls and enriched with
/// `(net, layer)` and cell-wide contributor details in `network.rs`.
#[derive(Debug)]
pub(crate) enum MeshMemoryError {
    QuadtreeNodes {
        nodes: usize,
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    RefinementWork {
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    FeatureWork {
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    BoundaryIndexSlots {
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    ClipWork {
        limit: usize,
        bound: Rect,
        shapes: usize,
        cuts: usize,
    },
    Cells {
        most: usize,
        counted: CellCount,
        leaves: usize,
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
            Self::QuadtreeNodes {
                nodes,
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {MOST_QUADTREE_NODES} quadtree nodes in a mesh \
                 (needed at least {nodes}) on piece {bound} ({shapes} shapes, {cuts} cuts)"
            ),
            Self::RefinementWork {
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {MOST_QUADTREE_NODES} steps refining a mesh \
                 on piece {bound} ({shapes} shapes, {cuts} cuts)"
            ),
            Self::FeatureWork {
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {MOST_FEATURE_WORK} steps preparing mesh features \
                 on piece {bound} ({shapes} shapes, {cuts} cuts)"
            ),
            Self::BoundaryIndexSlots {
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {} boundary-index slots preparing a mesh \
                 on piece {bound} ({shapes} shapes, {cuts} cuts)",
                self::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES,
            ),
            Self::ClipWork {
                limit,
                bound,
                shapes,
                cuts,
            } => format!(
                "more than {limit} steps clipping and building a mesh \
                 on piece {bound} ({shapes} shapes, {cuts} cuts)"
            ),
            Self::Cells {
                most,
                counted,
                leaves,
                bound,
                shapes,
                cuts,
            } => {
                let detail = if *leaves > 0 {
                    format!("{leaves} leaves")
                } else {
                    "pre-allocation strip bound".to_string()
                };
                format!(
                    "more than {most} cells in a mesh (at least {} cells; {detail}) \
                     on piece {bound} ({shapes} shapes, {cuts} cuts)",
                    counted.format(),
                )
            }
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
#[derive(Debug)]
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

/// The axis of a cross-section line: `X` for a vertical line `x = const`
/// (crossed by current along x); `Y` for a horizontal line `y = const`.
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

/// The geometry of a cross-section: either a maximal span along an axis line,
/// or a diagonal cut between two opposing concave corners of the union.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Span {
    /// Along a grid line: `X` for `x = at`, `y` in exact integer `[low, high]`;
    /// `Y` for `y = at`, `x` in exact integer `[low, high]`.
    Axis {
        axis: Axis,
        at: f64,
        low: i64,
        high: i64,
    },
    /// Across a diagonal between two opposing concave corners `(x0, y0)` and
    /// `(x1, y1)` in exact integer nanometres, with `x0 < x1` and `y0 != y1`.
    Diagonal { x0: i64, y0: i64, x1: i64, y1: i64 },
}

impl Span {
    /// The exact length of the cross-section in nm.
    pub fn length(self) -> f64 {
        match self {
            Span::Axis { low, high, .. } => (i128::from(high) - i128::from(low)) as f64,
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
            } => (at, (i128::from(low) + i128::from(high)) as f64 / 2.0),
            Span::Axis {
                axis: Axis::Y,
                at,
                low,
                high,
            } => ((i128::from(low) + i128::from(high)) as f64 / 2.0, at),
            Span::Diagonal { x0, y0, x1, y1 } => (
                (i128::from(x0) + i128::from(x1)) as f64 / 2.0,
                (i128::from(y0) + i128::from(y1)) as f64 / 2.0,
            ),
        }
    }

    /// Total order keeping `Axis::X` then `Axis::Y` in ascending order,
    /// followed by `Diagonal` sections ordered by their exact endpoints.
    pub fn cmp_key(self, other: Self) -> Ordering {
        match (self, other) {
            (
                Span::Axis {
                    axis: a1,
                    at: at1,
                    low: l1,
                    high: h1,
                },
                Span::Axis {
                    axis: a2,
                    at: at2,
                    low: l2,
                    high: h2,
                },
            ) => a1
                .cmp(&a2)
                .then_with(|| at1.partial_cmp(&at2).expect("no NaN"))
                .then_with(|| l1.cmp(&l2))
                .then_with(|| h1.cmp(&h2)),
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

/// A cross-section's run: its span, each face with its sign (+1 where the
/// face's `a -> b` crosses in the section's positive direction, -1 where
/// `b -> a` does), and for orthogonal runs its exact world longitudinal
/// coordinate (avoiding `f64` collapse past `2^53 nm`).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub(crate) span: Span,
    pub faces: Vec<(usize, i8)>,
    pub(crate) exact_at: Option<ExactWorldCoord>,
}

impl Run {
    /// Constructs a cross-section run with no piece-local exact coordinate override.
    pub fn new(span: Span, faces: Vec<(usize, i8)>) -> Self {
        Self {
            span,
            faces,
            exact_at: None,
        }
    }

    /// Returns this run's cross-section span.
    pub fn span(&self) -> Span {
        self.span
    }

    /// Replaces this run's cross-section span and clears any cached exact
    /// coordinate so derived geometry stays synchronized.
    pub fn set_span(&mut self, span: Span) {
        self.span = span;
        self.exact_at = None;
    }
}

/// Compares two spans using exact longitudinal world coordinates when both
/// orthogonal runs carry `Some(ExactWorldCoord)`, falling back to
/// [`Span::cmp_key`].
pub(crate) fn cmp_span_with_exact(
    a_span: Span,
    a_exact: Option<ExactWorldCoord>,
    b_span: Span,
    b_exact: Option<ExactWorldCoord>,
) -> Ordering {
    if let (
        Span::Axis {
            axis: a1,
            low: l1,
            high: h1,
            ..
        },
        Span::Axis {
            axis: a2,
            low: l2,
            high: h2,
            ..
        },
        Some(ea),
        Some(eb),
    ) = (a_span, b_span, a_exact, b_exact)
    {
        return a1
            .cmp(&a2)
            .then_with(|| ea.cmp(&eb))
            .then_with(|| l1.cmp(&l2))
            .then_with(|| h1.cmp(&h2));
    }
    a_span.cmp_key(b_span)
}

/// The finite-volume mesh of one connected metal piece, storing emitted world
/// `f64` cell rectangles alongside piece-local exact/centered geometry for
/// translation-invariant overlap areas and doubled-integer pin lookups.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub origin: (i64, i64),
    pub cells: Vec<[f64; 4]>,
    pub a: Vec<usize>,
    pub b: Vec<usize>,
    pub factor: Vec<f64>,
    pub sections: Vec<Run>,
    pub(crate) space: CoordSpace,
    pub(crate) local_cells: Vec<LocalCell>,
    pub(crate) cell_bvh: LocalCellBvh,
}

impl Mesh {
    /// The cells whose closed rectangles hold `(x, y)` in world `f64`
    /// coordinates (for standalone callers).
    pub fn at(&self, x: f64, y: f64) -> Vec<usize> {
        if !x.is_finite() || !y.is_finite() || self.cells.is_empty() {
            return Vec::new();
        }
        let cx = self.space.world_f64_to_centered_f64(x, true);
        let cy = self.space.world_f64_to_centered_f64(y, false);
        if !cx.is_finite() || !cy.is_finite() {
            return Vec::new();
        }
        // Cover the full single-rounding discrepancy between centered cell
        // edges and their rounded world `f64` rectangles in `self.cells`.
        let span_x = self.space.width as f64;
        let span_y = self.space.height as f64;
        let pad_x = (x
            .abs()
            .max(cx.abs())
            .max((self.origin.0 as f64).abs())
            .max(span_x)
            * 4.0
            * f64::EPSILON)
            .max(cx.abs().max(span_x) * 1e-11)
            .max(1e-9);
        let pad_y = (y
            .abs()
            .max(cy.abs())
            .max((self.origin.1 as f64).abs())
            .max(span_y)
            * 4.0
            * f64::EPSILON)
            .max(cy.abs().max(span_y) * 1e-11)
            .max(1e-9);
        let mut cands = Vec::new();
        self.cell_bvh.collect_touching(
            &[cx - pad_x, cy - pad_y, cx + pad_x, cy + pad_y],
            &mut cands,
        );
        let mut found: Vec<usize> = cands
            .into_iter()
            .filter(|&k| {
                let [cx0, cy0, cx1, cy1] = self.cells[k];
                cx0 <= x && x <= cx1 && cy0 <= y && y <= cy1
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// Budgeted variant of [`Self::at_exact`], charging BVH traversal and
    /// candidate cell hits before filtering exact piece-local containment.
    pub(crate) fn at_exact_budgeted(
        &self,
        world_x2: i128,
        world_y2: i128,
        visits_left: &mut usize,
    ) -> Result<Vec<usize>, ()> {
        if self.cells.is_empty() {
            return Ok(Vec::new());
        }
        let cx = self.space.doubled_world_to_centered_f64(world_x2, true);
        let cy = self.space.doubled_world_to_centered_f64(world_y2, false);
        let span = (self.space.width as f64).max(self.space.height as f64);
        let pad = (cx.abs().max(cy.abs()).max(span) * 1e-11).max(1e-9);
        let mut cands = Vec::new();
        if !self.cell_bvh.collect_touching_budgeted(
            &[cx - pad, cy - pad, cx + pad, cy + pad],
            &mut cands,
            visits_left,
        ) {
            return Err(());
        }
        let mut found: Vec<usize> = cands
            .into_iter()
            .filter(|&k| {
                self.local_cells[k].contains_exact_doubled(world_x2, world_y2, &self.space)
            })
            .collect();
        found.sort_unstable();
        Ok(found)
    }

    /// Exact piece-local closed-cell lookup for doubled-integer pin exit
    /// coordinates `(world_x2, world_y2)`, invariant to translation even past
    /// `2^52 nm`.
    #[cfg(test)]
    pub(crate) fn at_exact(&self, world_x2: i128, world_y2: i128) -> Vec<usize> {
        let mut v = usize::MAX;
        self.at_exact_budgeted(world_x2, world_y2, &mut v)
            .expect("unlimited at_exact")
    }

    /// Unordered budgeted variant of [`Self::over`], charging BVH traversal and
    /// candidate inspection to `visits_left` and charging `hits_left` only for
    /// exact piece-local overlapping cells, without sorting the returned cell
    /// indices.
    pub(crate) fn over_unordered_budgeted(
        &self,
        rect: &Rect,
        visits_left: &mut usize,
        hits_left: &mut usize,
    ) -> Result<Vec<usize>, crate::footprint::OverlapBudgetExceeded> {
        if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 || self.cells.is_empty() {
            return Ok(Vec::new());
        }
        let rx0 = self.space.world_int_to_centered_f64(rect.x0, true);
        let ry0 = self.space.world_int_to_centered_f64(rect.y0, false);
        let rx1 = self.space.world_int_to_centered_f64(rect.x1, true);
        let ry1 = self.space.world_int_to_centered_f64(rect.y1, false);
        let span = (self.space.width as f64).max(self.space.height as f64);
        let pad = (rx0
            .abs()
            .max(rx1.abs())
            .max(ry0.abs())
            .max(ry1.abs())
            .max(span)
            * 1e-11)
            .max(1e-9);
        let mut cands = Vec::new();
        self.cell_bvh.collect_overlapping_budgeted(
            &[rx0 - pad, ry0 - pad, rx1 + pad, ry1 + pad],
            &mut cands,
            visits_left,
        )?;
        let mut found = Vec::new();
        for k in cands {
            if self.local_cells[k].overlaps_world_rect(rect, &self.space) {
                if *hits_left == 0 {
                    return Err(crate::footprint::OverlapBudgetExceeded::Pairs);
                }
                *hits_left -= 1;
                found.push(k);
            }
        }
        Ok(found)
    }

    /// Sorted budgeted variant of [`Self::over`], charging BVH traversal,
    /// candidate inspection, and final hit sorting (`sort_step_cost(found.len())`)
    /// to `visits_left` and charging `hits_left` only for exact piece-local
    /// overlapping cells.
    pub(crate) fn over_budgeted(
        &self,
        rect: &Rect,
        visits_left: &mut usize,
        hits_left: &mut usize,
    ) -> Result<Vec<usize>, crate::footprint::OverlapBudgetExceeded> {
        let mut found = self.over_unordered_budgeted(rect, visits_left, hits_left)?;
        let sort_cost = crate::exact::sort_step_cost(found.len());
        if sort_cost > *visits_left {
            *visits_left = 0;
            return Err(crate::footprint::OverlapBudgetExceeded::Visits);
        }
        *visits_left -= sort_cost;
        found.sort_unstable();
        Ok(found)
    }

    /// Visit-only counterpart of [`Self::over_budgeted`]: deducts the exact
    /// same BVH traversal and candidate-inspection visits for `rect` without
    /// allocating or collecting cell indices.
    pub(crate) fn count_over_visits_budgeted(&self, rect: &Rect, visits_left: &mut usize) -> bool {
        if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 || self.cells.is_empty() {
            return true;
        }
        let rx0 = self.space.world_int_to_centered_f64(rect.x0, true);
        let ry0 = self.space.world_int_to_centered_f64(rect.y0, false);
        let rx1 = self.space.world_int_to_centered_f64(rect.x1, true);
        let ry1 = self.space.world_int_to_centered_f64(rect.y1, false);
        let span = (self.space.width as f64).max(self.space.height as f64);
        let pad = (rx0
            .abs()
            .max(rx1.abs())
            .max(ry0.abs())
            .max(ry1.abs())
            .max(span)
            * 1e-11)
            .max(1e-9);
        self.cell_bvh.count_overlapping_visits_budgeted(
            &[rx0 - pad, ry0 - pad, rx1 + pad, ry1 + pad],
            visits_left,
        )
    }

    /// The cells whose open interiors overlap integer `rect`, tested in
    /// piece-local coordinates.
    pub fn over(&self, rect: &Rect) -> Vec<usize> {
        let mut v = usize::MAX;
        let mut h = usize::MAX;
        self.over_budgeted(rect, &mut v, &mut h)
            .expect("unlimited over")
    }

    /// Exact piece-local overlap area between cell `cell` and integer `rect`.
    pub(crate) fn local_overlap_area(&self, cell: usize, rect: &Rect) -> Amount {
        self.local_cells[cell].local_overlap_area(rect, &self.space)
    }

    pub(super) fn face(&mut self, a: usize, b: usize, factor: f64) -> usize {
        self.a.push(a);
        self.b.push(b);
        self.factor.push(factor);
        self.a.len() - 1
    }
}

/// A meshed piece prior to post-cut final-root cross-section extraction.
pub(crate) struct RawMesh {
    pub mesh: Mesh,
    pub diagonals: Vec<DiagonalCut>,
    pub(crate) leaves: usize,
    pub(crate) least_piece: i128,
    pub(crate) features: PieceFeatures,
    pub(crate) face_geom: Vec<FaceGeom>,
    pub(crate) x_line_faces: BTreeMap<LineKey, Vec<usize>>,
    pub(crate) y_line_faces: BTreeMap<LineKey, Vec<usize>>,
    pub(crate) odd_pin_x_flanks: Vec<LineKey>,
    pub(crate) odd_pin_y_flanks: Vec<LineKey>,
}

/// An electrical root in a piece that either merges multiple mesh cells (from a
/// cut, compact footprint, or pin on a cell boundary), holds a cut, or holds a
/// pin exit point.
pub(crate) struct SpecialNode {
    pub(crate) root: usize,
    pub(crate) cells: Vec<usize>,
    pub(crate) centered_box: [f64; 4],
    pub(crate) exact_box: [ExactCoord; 4],
    pub(crate) pins: Vec<(i128, i128)>,
}

/// One finalized diagonal cross-section with its optional `poly` fixed
/// open-port potential averages (keyed by global electrical node root).
pub(crate) struct BuiltDiagonal {
    pub run: Run,
    pub low_end: Vec<(i64, f64)>,
    pub high_end: Vec<(i64, f64)>,
}

/// All finalized orthogonal and diagonal cross-sections on one piece.
pub(crate) struct FinalizedSections {
    pub(crate) ortho: Vec<BuiltOrthoSection>,
    pub(crate) diagonals: Vec<BuiltDiagonal>,
}

impl RawMesh {
    fn empty(bound: Rect, shapes_count: usize, cuts_count: usize) -> Self {
        Self {
            mesh: Mesh {
                origin: (bound.x0, bound.y0),
                space: CoordSpace::new_exact(bound, 0),
                ..Mesh::default()
            },
            diagonals: Vec::new(),
            leaves: 0,
            least_piece: 0,
            features: PieceFeatures::empty(bound, shapes_count, cuts_count),
            face_geom: Vec::new(),
            x_line_faces: BTreeMap::new(),
            y_line_faces: BTreeMap::new(),
            odd_pin_x_flanks: Vec::new(),
            odd_pin_y_flanks: Vec::new(),
        }
    }
}

/// Builds the locally refined quadtree mesh and `H_strips` diagonal candidates
/// for one connected metal piece, returning structured memory diagnostics on
/// budget refusals.
#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_raw_detailed(
    rects: &[Rect],
    size: MeshSize,
    aspect: f64,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    most: usize,
    sections: LayerSections,
    coarse_log2: u8,
    anchor: Option<RootAnchorOverride>,
    check_world_edges: bool,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, MeshError> {
    let h_fine = size.into_dyadic().map_err(MeshError::Raised)?;
    validate_aspect(aspect).map_err(MeshError::Raised)?;
    let bound_est = Rect::bounding(rects.iter().copied()).unwrap_or(Rect::new(0, 0, 0, 0));
    let union = build_piece_union(rects, budget).map_err(|err| match err {
        Raised::Memory(message) => MeshError::Memory(MeshMemoryError::Diagonal {
            message,
            bound: bound_est,
            shapes: rects.len(),
            cuts: cuts.len(),
            mesh: None,
        }),
        other => MeshError::Raised(other),
    })?;
    meshed_raw_from_union(
        &union,
        rects.len(),
        h_fine,
        aspect,
        cuts,
        faces,
        world_pins_doubled,
        most,
        sections,
        coarse_log2,
        anchor,
        check_world_edges,
        budget,
    )
}

/// Builds `RawMesh` from a precomputed [`PieceUnion`] (used when `network.rs`
/// reads canonical per-piece `least_piece` before computing `h_fine` and
/// reuses one union across compact-cut and raw-cut attempts).
#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_raw_from_union(
    union: &PieceUnion,
    shapes_count: usize,
    h_fine: Option<Dyadic>,
    aspect: f64,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    most: usize,
    sections: LayerSections,
    coarse_log2: u8,
    anchor: Option<RootAnchorOverride>,
    check_world_edges: bool,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, MeshError> {
    validate_aspect(aspect).map_err(MeshError::Raised)?;
    if union.h_strips.is_empty() {
        return Ok(RawMesh::empty(union.bound, shapes_count, cuts.len()));
    }
    let features = build_piece_features(
        union,
        cuts,
        faces,
        world_pins_doubled,
        h_fine,
        coarse_log2,
        shapes_count,
    )?;
    let qt = build_quadtree(union, &features, h_fine, aspect, most, coarse_log2, anchor)?;
    let leaves = qt.leaves.len();
    let clipped = clip_and_build_mesh(
        &qt,
        &features,
        most,
        sections.has_sections(),
        check_world_edges,
    )?;

    let diagonals =
        find_diagonals_from_union(union, sections, budget).map_err(|err| match err {
            Raised::Memory(message) => MeshError::Memory(MeshMemoryError::Diagonal {
                message,
                bound: union.bound,
                shapes: shapes_count,
                cuts: cuts.len(),
                mesh: Some(PieceMeshCounts::from_mesh(&clipped.mesh, leaves)),
            }),
            other => MeshError::Raised(other),
        })?;

    Ok(RawMesh {
        mesh: clipped.mesh,
        diagonals,
        leaves,
        least_piece: union.least_piece,
        features,
        face_geom: clipped.face_geom,
        x_line_faces: clipped.x_line_faces,
        y_line_faces: clipped.y_line_faces,
        odd_pin_x_flanks: qt.odd_pin_x_flanks,
        odd_pin_y_flanks: qt.odd_pin_y_flanks,
    })
}

/// Collects merged, cut-bearing, or pin-bearing final electrical roots on one
/// piece in piece-local coordinates.
pub(crate) fn collect_specials(
    mesh: &Mesh,
    first: usize,
    root_of: &mut impl FnMut(usize) -> usize,
    cut_roots: &HashSet<usize>,
    pins_by_root: &HashMap<usize, Vec<(i128, i128)>>,
    budget: &mut DiagonalBudget,
) -> Result<Vec<SpecialNode>, Raised> {
    // Charge both the cell-grouping pass and the bounded disjoint scan of all
    // special roots' cells for `centered_f64_box`/`exact_bounds` up front.
    budget.take_steps(mesh.cells.len().saturating_mul(2))?;
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for k in 0..mesh.cells.len() {
        let root = root_of(first + k);
        by_root.entry(root).or_default().push(k);
    }
    let n_roots = by_root.len();
    budget.take_steps(self::strip_bvh::sort_step_cost(n_roots).saturating_add(n_roots))?;
    let mut roots: Vec<usize> = by_root.keys().copied().collect();
    roots.sort_unstable();
    let mut specials = Vec::new();
    for root in roots {
        let cells = by_root.remove(&root).expect("present");
        let has_cut = cut_roots.contains(&root);
        let pin_slice = pins_by_root.get(&root);
        let has_pins = pin_slice.is_some_and(|p| !p.is_empty());
        if cells.len() <= 1 && !has_cut && !has_pins {
            continue;
        }
        let pins = if let Some(p) = pin_slice {
            budget.take_steps(p.len())?;
            p.clone()
        } else {
            Vec::new()
        };
        let mut centered_box = mesh.local_cells[cells[0]].centered_f64_box(&mesh.space);
        let mut exact_box = mesh.local_cells[cells[0]].exact_bounds(&mesh.space);
        for &c in &cells[1..] {
            let cb = mesh.local_cells[c].centered_f64_box(&mesh.space);
            centered_box[0] = centered_box[0].min(cb[0]);
            centered_box[1] = centered_box[1].min(cb[1]);
            centered_box[2] = centered_box[2].max(cb[2]);
            centered_box[3] = centered_box[3].max(cb[3]);
            let ex = mesh.local_cells[c].exact_bounds(&mesh.space);
            exact_box[0] = exact_box[0].min(ex[0]);
            exact_box[1] = exact_box[1].min(ex[1]);
            exact_box[2] = exact_box[2].max(ex[2]);
            exact_box[3] = exact_box[3].max(ex[3]);
        }
        specials.push(SpecialNode {
            root,
            cells,
            centered_box,
            exact_box,
            pins,
        });
    }
    Ok(specials)
}

impl RawMesh {
    /// Extracts final-root orthogonal cross-sections (with coboundary
    /// completion and fixed-offset `poly` sampling) and finalizes all diagonal
    /// cross-sections against the final electrical root graph.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finalize_sections(
        &self,
        layer: &str,
        net: &str,
        first: usize,
        root_of: &mut impl FnMut(usize) -> usize,
        cut_roots: &HashSet<usize>,
        pins_by_root: &HashMap<usize, Vec<(i128, i128)>>,
        face_roots: &HashSet<usize>,
        sections: LayerSections,
        poly_min_width_nm: Option<f64>,
        ortho_budget: &mut OrthoBudget,
        diag_budget: &mut DiagonalBudget,
    ) -> Result<FinalizedSections, Raised> {
        if !sections.has_sections() || self.mesh.cells.is_empty() {
            return Ok(FinalizedSections {
                ortho: Vec::new(),
                diagonals: Vec::new(),
            });
        }
        // Charge `RootGraph::build` to `ortho_budget` and check `collect_specials`
        // against `diag_budget` before allocating either adjacency structure.
        ortho_budget
            .take_steps(RootGraph::build_cost(&self.mesh))
            .map_err(|_| ortho_budget.exhaust_steps())?;
        let specials = collect_specials(
            &self.mesh,
            first,
            root_of,
            cut_roots,
            pins_by_root,
            diag_budget,
        )?;
        let graph = RootGraph::build(
            &self.mesh,
            first,
            root_of,
            cut_roots,
            pins_by_root,
            face_roots,
        );
        let extracted = extract_ortho_sections(
            &self.mesh,
            &self.face_geom,
            &self.x_line_faces,
            &self.y_line_faces,
            &graph,
            &specials,
            &self.features,
            &self.odd_pin_x_flanks,
            &self.odd_pin_y_flanks,
            self.diagonals.len(),
            poly_min_width_nm,
            ortho_budget,
        )?;
        let diagonals = self.finalize_diagonals_with_graph(
            layer,
            net,
            &graph,
            &specials,
            &extracted.witnesses,
            extracted.witness_overflow,
            &extracted.full_clean_x,
            &extracted.full_clean_y,
            sections,
            diag_budget,
        )?;
        Ok(FinalizedSections {
            ortho: extracted.sections,
            diagonals,
        })
    }
}

/// Standalone mesher for tests and isolated piece analysis.
pub fn meshed(
    rects: &[Rect],
    size: MeshSize,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
) -> Result<Mesh, Raised> {
    meshed_with_sections(rects, size, aspect, cuts, most, true)
}

/// As [`meshed`], building cross-section runs only when `with_sections` is true.
pub(crate) fn meshed_with_sections(
    rects: &[Rect],
    size: MeshSize,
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
    size: MeshSize,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
    with_sections: bool,
    budget: &mut DiagonalBudget,
) -> Result<Mesh, Raised> {
    meshed_with_sections_and_limits(
        rects,
        size,
        aspect,
        cuts,
        most,
        with_sections,
        budget,
        crate::MOST_ENTRIES,
        crate::MOST_ENTRIES,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_with_sections_and_limits(
    rects: &[Rect],
    size: MeshSize,
    aspect: f64,
    cuts: &[Rect],
    most: usize,
    with_sections: bool,
    budget: &mut DiagonalBudget,
    cut_visit_limit: usize,
    cut_hit_limit: usize,
) -> Result<Mesh, Raised> {
    let sections = if with_sections {
        LayerSections::CurrentDensity(1.0)
    } else {
        LayerSections::None
    };
    let mut raw = meshed_raw_detailed(
        rects,
        size,
        aspect,
        cuts,
        &[],
        &[],
        most,
        sections,
        QUADTREE_COARSE_LOG2,
        None,
        true,
        budget,
    )
    .map_err(|err| match err {
        MeshError::Raised(raised) => raised,
        MeshError::Memory(mem) => Raised::Memory(mem.format_standalone()),
    })?;

    if with_sections && !raw.mesh.cells.is_empty() {
        let bound = Rect::bounding(rects.iter().copied());
        let counts = PieceMeshCounts::from_mesh(&raw.mesh, raw.leaves).format();
        let enrich = |err: Raised| match (err, bound) {
            (Raised::Memory(msg), Some(bound)) => Raised::Memory(format!(
                "{msg} on piece {bound} ({} shapes, {} cuts; {counts})",
                rects.len(),
                cuts.len(),
            )),
            (other, _) => other,
        };
        let mut visits_left = cut_visit_limit;
        let mut hits_left = cut_hit_limit;
        let dedup_cost = cuts
            .len()
            .saturating_add(strip_bvh::sort_step_cost(cuts.len()));
        if dedup_cost > visits_left {
            return Err(enrich(Raised::Memory(format!(
                "standalone cut attachment: too many spatial visits (more than {cut_visit_limit} \
                 visits)",
            ))));
        }
        visits_left -= dedup_cost;
        let mut unique_cuts: Vec<Rect> = cuts
            .iter()
            .copied()
            .filter(|c| c.x0 < c.x1 && c.y0 < c.y1)
            .collect();
        unique_cuts.sort_unstable_by_key(|c| (c.x0, c.y0, c.x1, c.y1));
        unique_cuts.dedup();
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        let mut cut_roots = HashSet::new();
        for (cut_idx, cut) in unique_cuts.iter().enumerate() {
            let under =
                match raw
                    .mesh
                    .over_unordered_budgeted(cut, &mut visits_left, &mut hits_left)
                {
                    Ok(under) => under,
                    Err(crate::footprint::OverlapBudgetExceeded::Visits) => {
                        return Err(enrich(Raised::Memory(format!(
                            "standalone cut attachment: too many spatial visits (more than \
                         {cut_visit_limit} visits)",
                        ))));
                    }
                    Err(crate::footprint::OverlapBudgetExceeded::Pairs) => {
                        // Check whether the remaining cuts also exhaust the visit
                        // budget so `Visits` precedence stays invariant to cut order
                        // and `D_4` reflections without allocating cell buffers.
                        for rem_cut in &unique_cuts[cut_idx + 1..] {
                            if !raw
                                .mesh
                                .count_over_visits_budgeted(rem_cut, &mut visits_left)
                            {
                                return Err(enrich(Raised::Memory(format!(
                                    "standalone cut attachment: too many spatial visits (more than \
                                 {cut_visit_limit} visits)",
                                ))));
                            }
                        }
                        return Err(enrich(Raised::Memory(format!(
                            "standalone cut attachment: too many cut-cell contacts (more than \
                         {cut_hit_limit} entries)",
                        ))));
                    }
                };
            if let Some((&first, rest)) = under.split_first() {
                for &k in rest {
                    nodes.union(first, k);
                }
                cut_roots.insert(nodes.find(first));
            }
        }
        let cut_roots: HashSet<usize> = cut_roots.into_iter().map(|r| nodes.find(r)).collect();
        let mut ortho_budget = OrthoBudget::default();
        let finalized = raw
            .finalize_sections(
                "",
                "",
                0,
                &mut |k| nodes.find(k),
                &cut_roots,
                &HashMap::new(),
                &HashSet::new(),
                sections,
                None,
                &mut ortho_budget,
                budget,
            )
            .map_err(enrich)?;
        for item in finalized.ortho {
            raw.mesh.sections.push(item.run);
        }
        for item in finalized.diagonals {
            raw.mesh.sections.push(item.run);
        }
    }
    Ok(raw.mesh)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn meshed_raw_for_test(
    rects: &[Rect],
    size: MeshSize,
    aspect: f64,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    most: usize,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<RawMesh, Raised> {
    meshed_raw_detailed(
        rects,
        size,
        aspect,
        cuts,
        faces,
        world_pins_doubled,
        most,
        sections,
        QUADTREE_COARSE_LOG2,
        None,
        false,
        budget,
    )
    .map_err(|err| match err {
        MeshError::Raised(raised) => raised,
        MeshError::Memory(mem) => Raised::Memory(mem.format_standalone()),
    })
}
