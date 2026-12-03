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

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use geometry::Rect;

use crate::measuring::{S384, U384};
use crate::{Raised, Sets};

/// The most grid lines along an axis of a mesh.
pub const MOST_LINES: usize = 1 << 24;

/// The most cells of the meshes of a cell, all its nets' together: some 37
/// times the largest network of any block (445,914 nodes).
pub const MOST_CELLS: usize = 1 << 24;

/// The most rectangles of a mesh's grid, which it marks inside the union
/// or not, a byte each.
pub const MOST_BLOCKS: usize = 1 << 28;

/// The most finalized diagonal cross-sections across a cell's nets.
pub const MOST_DIAGONALS: usize = 1 << 16;

/// The most raw diagonal candidates collected before post-cut KCL pruning.
const MOST_RAW_DIAGONALS: usize = 1 << 18;

/// The most stored diagonal face and boundary-end entries across a cell's nets.
pub const MOST_DIAGONAL_FACES: usize = 1 << 22;

/// The most geometry inspection steps while searching and finalizing diagonal
/// cross-sections across a cell's nets.
pub const MOST_DIAGONAL_STEPS: usize = 1 << 26;

/// The most coarse-grid prefix entries allocated to accelerate sound diagonal
/// pruning; beyond this, pruning falls back to budgeted direct scans.
const MOST_PREFIX_ENTRIES: usize = 1 << 20;

/// Remaining budgets for diagonal discovery, pruning, and cut storage across a
/// cell's nets, refused with a MemoryError before work or allocation runs
/// unbounded.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DiagonalBudget {
    pub raw_diagonals_left: usize,
    pub diagonals_left: usize,
    pub faces_left: usize,
    pub steps_left: usize,
}

impl Default for DiagonalBudget {
    fn default() -> Self {
        Self {
            raw_diagonals_left: MOST_RAW_DIAGONALS,
            diagonals_left: MOST_DIAGONALS,
            faces_left: MOST_DIAGONAL_FACES,
            steps_left: MOST_DIAGONAL_STEPS,
        }
    }
}

impl DiagonalBudget {
    pub(crate) fn take_step(&mut self) -> Result<(), Raised> {
        self.take_steps(1)
    }

    pub(crate) fn take_steps(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.steps_left {
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONAL_STEPS} steps searching diagonal cross-sections"
            )));
        }
        self.steps_left -= count;
        Ok(())
    }

    fn take_raw_diagonal(&mut self) -> Result<(), Raised> {
        if self.raw_diagonals_left == 0 {
            return Err(Raised::Memory(format!(
                "more than {MOST_RAW_DIAGONALS} diagonal cross-section candidates"
            )));
        }
        self.raw_diagonals_left -= 1;
        Ok(())
    }

    fn take_diagonal(&mut self) -> Result<(), Raised> {
        if self.diagonals_left == 0 {
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONALS} diagonal cross-sections"
            )));
        }
        self.diagonals_left -= 1;
        Ok(())
    }

    pub(crate) fn take_faces(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.faces_left {
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
            )));
        }
        self.faces_left -= count;
        Ok(())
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
fn searchsorted(lines: &[f64], value: f64, right: bool) -> usize {
    if right {
        lines.partition_point(|&line| line <= value)
    } else {
        lines.partition_point(|&line| line < value)
    }
}

impl Mesh {
    fn ranges(low: f64, high: f64, lines: &[f64], closed: bool) -> std::ops::Range<usize> {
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

/// How many parts `_lines` splits each interval between `edges` into, so
/// that none is longer than `size`, counted before any line is made.
/// Raises as `(e1 - e0) / size` and `math.ceil` raised: a
/// ZeroDivisionError for a size of zero, and a ValueError or an
/// OverflowError for a count that isn't finite; and a MemoryError for more
/// than `MOST_LINES` lines.
fn parts(edges: &[i64], size: f64) -> Result<Vec<i128>, Raised> {
    let mut found = Vec::with_capacity(edges.len().saturating_sub(1));
    let mut total = 1.0;
    for pair in edges.windows(2) {
        let span = i128::from(pair[1]) - i128::from(pair[0]);
        if size == 0.0 {
            return Err(Raised::ZeroDivision("float division by zero".to_string()));
        }
        let n = ceil((span as f64) / size)?.max(1.0);
        total += n;
        if total > MOST_LINES as f64 {
            return Err(Raised::Memory(format!(
                "more than {MOST_LINES} grid lines along an axis of a mesh"
            )));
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
    Ok(split(edges, &parts(edges, size)?))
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

/// Coarse edge-grid lines `(mesh_idx, reported_nm)` and cached reported-width
/// crossing prefix sums retained on a `RawMesh` only when it has candidate
/// diagonals, for O(1) post-cut KCL orthogonal-split pruning.
pub(crate) struct SplitGrid {
    gx: Vec<(usize, i128)>,
    gy: Vec<(usize, i128)>,
    v_pre: HashMap<usize, Vec<u128>>,
    h_pre: HashMap<usize, Vec<u128>>,
}

/// A meshed piece before diagonal cuts are resolved against the network's
/// final electrical nodes. When `diagonals` is empty, the face maps and split
/// grid stay empty.
pub(crate) struct RawMesh {
    pub mesh: Mesh,
    pub diagonals: Vec<DiagonalCut>,
    split_grid: Option<SplitGrid>,
    block_internal: HashMap<(usize, usize), Range<usize>>,
    right_faces: HashMap<(usize, usize), Vec<usize>>,
    above_faces: HashMap<(usize, usize), Vec<usize>>,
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
        &mut budget,
    )?;
    if with_sections && !raw.diagonals.is_empty() {
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        let mut cut_roots = std::collections::HashSet::new();
        for cut in cuts {
            let under = raw.mesh.over(cut);
            if let Some((&first, rest)) = under.split_first() {
                for &k in rest {
                    nodes.union(first, k);
                }
                cut_roots.insert(nodes.find(first));
            }
        }
        let cut_roots: std::collections::HashSet<usize> =
            cut_roots.into_iter().map(|r| nodes.find(r)).collect();
        let specials = collect_specials(
            &raw.mesh,
            0,
            &mut |k| nodes.find(k),
            &cut_roots,
            &HashMap::new(),
            &mut budget,
        )?;
        let mut face_tree = LazyRectTree::empty();
        let built = raw.finalize_diagonals(
            "",
            "",
            0,
            &mut |k| nodes.find(k),
            &specials,
            &mut face_tree,
            sections,
            &mut budget,
        )?;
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
    cut_roots: &std::collections::HashSet<usize>,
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
    let with_sections = sections.has_sections();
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
            let active_budget: &mut DiagonalBudget = if with_sections {
                &mut *budget
            } else {
                &mut local_budget
            };
            let strips = canonical_union_strips(rects, active_budget)?;
            if strips.is_empty() {
                None
            } else {
                Some(strips)
            }
        } else {
            None
        };
    let already_canonical = canonical_rects.is_some();
    let mesh_rects: &[Rect] = canonical_rects.as_deref().unwrap_or(rects);
    let spans = |along_x: bool, of: &[Rect]| -> Vec<(i64, i64)> {
        of.iter()
            .map(|r| if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) })
            .collect()
    };
    let x_edges = edges(&spans(true, mesh_rects), &spans(true, cuts));
    let y_edges = edges(&spans(false, mesh_rects), &spans(false, cuts));
    let (x_parts, y_parts) = (parts(&x_edges, size)?, parts(&y_edges, size)?);
    let columns: i128 = x_parts.iter().sum();
    let rows: i128 = y_parts.iter().sum();
    if columns * rows > MOST_BLOCKS as i128 {
        return Err(Raised::Memory(format!(
            "a mesh's grid of {columns} by {rows} rectangles, more than {MOST_BLOCKS}"
        )));
    }
    if aspect < 0.0 {
        return Err(Raised::Value(format!("a mesh's aspect of {aspect}")));
    }
    let (xs, ys) = (split(&x_edges, &x_parts), split(&y_edges, &y_parts));
    for found in [&xs, &ys] {
        if found.windows(2).any(|pair| pair[1] < pair[0]) {
            return Err(Raised::Overflow(
                "a mesh's grid lines fall, its coordinates past what a float \
                 holds to the nanometre"
                    .to_string(),
            ));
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
            // Both at least one: the lines rise, and the aspect isn't
            // negative.
            cells += p * q;
            if cells > most as f64 {
                return Err(Raised::Memory(format!(
                    "the meshes of a cell's nets, more than {MOST_CELLS} cells"
                )));
            }
            divided_blocks.push((i, j, p as usize, q as usize));
        }
    }
    let (diagonals, split_grid) = if with_sections {
        find_diagonals(
            mesh_rects,
            already_canonical,
            &x_edges,
            &y_edges,
            &xs,
            &ys,
            &inside,
            &divided_blocks,
            columns,
            rows,
            cuts,
            extra_obstacles,
            sections,
            budget,
        )?
    } else {
        (Vec::new(), None)
    };
    drop(inside);
    let mut mesh = Mesh {
        xs,
        ys,
        cells: Vec::with_capacity(cells as usize),
        ..Mesh::default()
    };
    let track = with_sections && !diagonals.is_empty();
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
    // The runs of faces along each grid line, by (axis, line).
    let mut runs: BTreeMap<(Axis, usize), Vec<Along>> = BTreeMap::new();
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
                &mut mesh,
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
                &mut mesh,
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
    Ok(RawMesh {
        mesh,
        diagonals,
        split_grid,
        block_internal,
        right_faces,
        above_faces,
    })
}

impl RawMesh {
    /// Builds finalized diagonal cross-sections against the network's final
    /// electrical nodes: applies post-cut sound KCL bounds (single-node inlet
    /// and stacked-cut wire-pad bounds), deforms each surviving cut around any
    /// shorted electrical node via exact coboundary so no shorted node is ever
    /// split, validates the cut, and records each diagonal's physical
    /// box-boundary ends.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finalize_diagonals(
        &self,
        layer: &str,
        net: &str,
        first: usize,
        root_of: &mut impl FnMut(usize) -> usize,
        specials: &[SpecialNode],
        face_tree: &mut LazyRectTree<'_>,
        sections: LayerSections,
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<BuiltDiagonal>, Raised> {
        if self.diagonals.is_empty() || !sections.has_sections() {
            return Ok(Vec::new());
        }
        budget.take_steps(specials.len())?;
        let special_tree = SpecialTree::build(specials, budget)?;
        let mut built = Vec::new();
        let mut touching = Vec::new();
        for diag in &self.diagonals {
            budget.take_step()?;
            if let LayerSections::CurrentDensity(multi_factor) = sections
                && self.pruned_with_final_nodes(
                    diag,
                    specials,
                    &special_tree,
                    face_tree,
                    multi_factor,
                    budget,
                )?
            {
                continue;
            }
            budget.take_diagonal()?;
            touching.clear();
            let (j_lo, j_hi) = (diag.jp.min(diag.jq), diag.jp.max(diag.jq));
            let (x_p, x_q) = (self.mesh.xs[diag.ip], self.mesh.xs[diag.iq]);
            let (y_lo, y_hi) = (self.mesh.ys[j_lo], self.mesh.ys[j_hi]);
            let dx = x_q - x_p;
            let h = y_hi - y_lo;
            let eval_pt = |x: f64, y: f64| -> f64 {
                let ox = (x - x_p) + (x - x_q);
                let oy = (y - y_lo) + (y - y_hi);
                if diag.rising {
                    ox * h - oy * dx
                } else {
                    ox * h + oy * dx
                }
            };
            let query = Rect {
                x0: diag.ip as i64,
                y0: j_lo as i64,
                x1: diag.iq as i64,
                y1: j_hi as i64,
            };
            special_tree.collect_straddling(
                &query,
                diag.rising,
                &eval_pt,
                &mut touching,
                budget,
            )?;
            built.push(self.diagonal_run(
                layer, net, first, diag, root_of, specials, &touching, budget,
            )?);
        }
        Ok(built)
    }

    /// Post-cut sound KCL pruning using final electrical nodes:
    /// 1. Single-node-inlet bound: if both sides of `diag` have closed
    ///    orthogonal cutset regions `lo` and `hi` whose certificates already
    ///    passed their sign/bidirectional width checks, zero `Cell::faces`
    ///    touch `lo` or `hi`, and at most one electrical inlet/exit node
    ///    touches `lo U hi` (lying wholly inside it with no opposite-side
    ///    pins), then whichever side holds that node leaves the other side
    ///    source-free, guaranteeing every EM ratio on `diag` is `<=` the worst
    ///    on the orthogonal cutset.
    /// 2. Orthogonal split cutset bound: if zero `Cell::faces` touch `B`, no
    ///    special node touching `B` has exterior cells flipped or opposite-side
    ///    pins, and a coarse vertical line `x = gx[a]` or horizontal line
    ///    `y = gy[b]` separates all low-side special nodes in `B` from all
    ///    high-side special nodes in `B` with contained orthogonal cutsets
    ///    satisfying `cutset_fits(total_reported_width, multi_factor, |pq|)`,
    ///    then by KCL on the two source-free triangles between `diag` and the
    ///    split line, every EM ratio on `diag` is bounded by the cutset.
    ///    Uses subtree-pruned BVH binary search over `special_tree` so rails
    ///    with hundreds of centerline contacts prune in `O(log S)` steps per
    ///    candidate instead of scanning every contact in `B`.
    /// 3. Stacked-cut wire-pad bound: on a straight wire with dead-end pad
    ///    lips whose reported pad width satisfies the bidirectional-safe bound,
    ///    if zero faces/pins touch the pad and all cuts inside it lie wholly
    ///    inside the pad with strictly separated grid-line intervals and
    ///    monotone side assignment, then an orthogonal cross-section carries
    ///    the exact same current as `diag`.
    #[allow(clippy::too_many_arguments)]
    fn pruned_with_final_nodes(
        &self,
        diag: &DiagonalCut,
        specials: &[SpecialNode],
        special_tree: &SpecialTree,
        face_tree: &mut LazyRectTree<'_>,
        multi_factor: f64,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        let mesh = &self.mesh;
        let (x_p, x_q) = (mesh.xs[diag.ip], mesh.xs[diag.iq]);
        let (j_lo, j_hi) = (diag.jp.min(diag.jq), diag.jp.max(diag.jq));
        let (y_lo, y_hi) = (mesh.ys[j_lo], mesh.ys[j_hi]);
        let dx = x_q - x_p;
        let h = y_hi - y_lo;
        let eval_point = |x: f64, y: f64| -> f64 {
            let ox = (x - x_p) + (x - x_q);
            let oy = (y - y_lo) + (y - y_hi);
            if diag.rising {
                ox * h - oy * dx
            } else {
                ox * h + oy * dx
            }
        };
        let rect_high = |c: [f64; 4]| -> bool {
            let ox = (c[0] - x_p) + (c[2] - x_q);
            let oy = (c[1] - y_lo) + (c[3] - y_hi);
            let value = if diag.rising {
                ox * h - oy * dx
            } else {
                ox * h + oy * dx
            };
            value > 0.0
        };
        let in_cert = |bi: usize, bj: usize, c: CertBox| -> bool {
            c.i0 <= bi && bi < c.i1 && c.j0 <= bj && bj < c.j1
        };
        let wholly_in_cert = |s: &SpecialNode, c: CertBox| -> bool {
            c.i0 <= s.i_min && s.i_max < c.i1 && c.j0 <= s.j_min && s.j_max < c.j1
        };
        let overlaps_cert_bbox = |s: &SpecialNode, c: CertBox| -> bool {
            s.i_min < c.i1 && c.i0 <= s.i_max && s.j_min < c.j1 && c.j0 <= s.j_max
        };
        let geom_high = |k: usize, bi: usize, bj: usize| -> bool {
            if diag.ip <= bi && bi < diag.iq && j_lo <= bj && bj < j_hi {
                rect_high(mesh.cells[k])
            } else if diag.rising {
                if (bi < diag.ip && bj >= j_lo) || (bi < diag.iq && bj >= j_hi) {
                    false
                } else if (bi >= diag.iq && bj < j_hi) || (bi >= diag.ip && bj < j_lo) {
                    true
                } else {
                    rect_high(mesh.cells[k])
                }
            } else if (bi < diag.ip && bj < j_hi) || (bi < diag.iq && bj < j_lo) {
                false
            } else if (bi >= diag.iq && bj >= j_lo) || (bi >= diag.ip && bj >= j_hi) {
                true
            } else {
                rect_high(mesh.cells[k])
            }
        };
        let special_overlaps_boxes = |s: &SpecialNode,
                                      boxes: &[CertBox],
                                      budget: &mut DiagonalBudget|
         -> Result<bool, Raised> {
            budget.take_step()?;
            if !boxes.iter().any(|&c| overlaps_cert_bbox(s, c)) {
                return Ok(false);
            }
            if boxes.iter().any(|&c| wholly_in_cert(s, c)) {
                return Ok(true);
            }
            for &(_, bi, bj) in &s.cells {
                budget.take_step()?;
                if boxes.iter().any(|&c| in_cert(bi, bj, c)) {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let special_target_high =
            |s: &SpecialNode, budget: &mut DiagonalBudget| -> Result<bool, Raised> {
                let mut has_low_ext = false;
                let mut has_high_ext = false;
                for &(k, bi, bj) in &s.cells {
                    budget.take_step()?;
                    if !(diag.ip <= bi && bi < diag.iq && j_lo <= bj && bj < j_hi) {
                        if geom_high(k, bi, bj) {
                            has_high_ext = true;
                        } else {
                            has_low_ext = true;
                        }
                    }
                }
                Ok(if has_low_ext && !has_high_ext {
                    false
                } else if has_high_ext && !has_low_ext {
                    true
                } else {
                    rect_high(s.bbox)
                })
            };

        // Rule 1: Single-node-inlet KCL bound (stops as soon as 2 distinct
        // specials overlap `lo U hi`).
        if let (Some(lo), Some(hi)) = (diag.low_cert, diag.high_cert)
            && !face_tree.any_touches(&lo.frect, budget)?
            && !face_tree.any_touches(&hi.frect, budget)?
        {
            let boxes = [lo, hi];
            let mut found_ids: Vec<usize> = Vec::with_capacity(2);
            for &c in &boxes {
                if found_ids.len() >= 2 {
                    break;
                }
                let q = Rect {
                    x0: c.i0 as i64,
                    y0: c.j0 as i64,
                    x1: c.i1 as i64,
                    y1: c.j1 as i64,
                };
                special_tree.collect_up_to(&q, 2, &mut found_ids, budget, |idx, b| {
                    special_overlaps_boxes(&specials[idx], &boxes, b)
                })?;
            }
            if found_ids.is_empty() {
                return Ok(true);
            }
            if found_ids.len() == 1 {
                let s = &specials[found_ids[0]];
                let mut all_inside = true;
                if !(wholly_in_cert(s, lo) || wholly_in_cert(s, hi)) {
                    for &(_, bi, bj) in &s.cells {
                        budget.take_step()?;
                        if !(in_cert(bi, bj, lo) || in_cert(bi, bj, hi)) {
                            all_inside = false;
                            break;
                        }
                    }
                }
                if all_inside {
                    let mut has_low_pin = false;
                    let mut has_high_pin = false;
                    for &(px2, py2) in &s.pin_points {
                        budget.take_step()?;
                        let side = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
                        if side < 0 {
                            has_low_pin = true;
                        } else if side > 0 {
                            has_high_pin = true;
                        }
                    }
                    if !(has_low_pin && has_high_pin) {
                        return Ok(true);
                    }
                }
            }
        }

        // Rule 2 (O(log S)): Orthogonal split cutset bound inside B via
        // subtree-pruned BVH binary search. Checked before the O(S log S)
        // stacked-cut pad scan so wide rails with many cuts prune in O(log S).
        if let Some(grid) = &self.split_grid
            && multi_factor.is_finite()
            && diag.ap > 0
            && diag.bp > 0
            && diag.aq > 0
            && diag.bq > 0
        {
            let box_frect = [
                mesh.xs[diag.ip],
                mesh.ys[j_lo],
                mesh.xs[diag.iq],
                mesh.ys[j_hi],
            ];
            if !face_tree.any_touches(&box_frect, budget)? {
                let box_cert = CertBox {
                    frect: box_frect,
                    i0: diag.ip,
                    i1: diag.iq,
                    j0: j_lo,
                    j1: j_hi,
                };
                let box_query = Rect {
                    x0: diag.ip as i64,
                    y0: j_lo as i64,
                    x1: diag.iq as i64,
                    y1: j_hi as i64,
                };
                let in_ambiguous = |bi: usize, bj: usize| -> bool {
                    if diag.rising {
                        (bi < diag.ip && bj < j_lo) || (bi >= diag.iq && bj >= j_hi)
                    } else {
                        (bi < diag.ip && bj >= j_hi) || (bi >= diag.iq && bj < j_lo)
                    }
                };
                let classify_leaf = |s: &SpecialNode,
                                     budget: &mut DiagonalBudget|
                 -> Result<Option<bool>, Raised> {
                    let mut in_box = wholly_in_cert(s, box_cert);
                    let mut has_low_ext = false;
                    let mut has_high_ext = false;
                    if !in_box {
                        for &(k, bi, bj) in &s.cells {
                            budget.take_step()?;
                            if in_cert(bi, bj, box_cert) {
                                in_box = true;
                            } else {
                                if in_ambiguous(bi, bj) {
                                    return Ok(None);
                                }
                                if geom_high(k, bi, bj) {
                                    has_high_ext = true;
                                } else {
                                    has_low_ext = true;
                                }
                            }
                        }
                        if !in_box {
                            // Doesn't actually overlap B (only its bbox did); safe to ignore.
                            return Ok(Some(false));
                        }
                    }
                    let mut has_low_pin = false;
                    let mut has_high_pin = false;
                    for &(px2, py2) in &s.pin_points {
                        budget.take_step()?;
                        let side = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
                        if side < 0 {
                            has_low_pin = true;
                        } else if side > 0 {
                            has_high_pin = true;
                        }
                    }
                    if has_low_pin && has_high_pin {
                        return Ok(None);
                    }
                    let target_high = if has_low_pin {
                        false
                    } else if has_high_pin {
                        true
                    } else if has_low_ext && !has_high_ext {
                        false
                    } else if has_high_ext && !has_low_ext {
                        true
                    } else {
                        rect_high(s.bbox)
                    };
                    if (!target_high && has_high_ext) || (target_high && has_low_ext) {
                        return Ok(None);
                    }
                    Ok(Some(target_high))
                };

                // Exact IEEE-754 monotonicity checks for a subtree wholly inside B
                // with zero pins: `subtree_all_low` guarantees every special in the
                // subtree has `target_high == false`; `subtree_all_high` guarantees
                // every special has `target_high == true`.
                let subtree_all_low = |c: [f64; 4]| -> bool {
                    if diag.rising {
                        eval_point(c[2], c[1]) <= 0.0
                    } else {
                        eval_point(c[2], c[3]) <= 0.0
                    }
                };
                let subtree_all_high = |c: [f64; 4]| -> bool {
                    if diag.rising {
                        eval_point(c[0], c[3]) > 0.0
                    } else {
                        eval_point(c[0], c[1]) > 0.0
                    }
                };

                #[derive(Clone, Copy)]
                enum SplitCheck {
                    Valid,
                    /// Need split coordinate `>= req` (found a low-side special at `req - 1`).
                    NeedUp(usize),
                    /// Need split coordinate `<= req` (found a high-side special at `req`).
                    NeedDown(usize),
                    /// A special in B cannot be separated by any split line.
                    Impossible,
                }

                let check_v_split =
                    |i_s: usize, budget: &mut DiagonalBudget| -> Result<SplitCheck, Raised> {
                        if special_tree.nodes.is_empty() {
                            return Ok(SplitCheck::Valid);
                        }
                        let mut stack = vec![0usize];
                        while let Some(idx) = stack.pop() {
                            budget.take_step()?;
                            let node = &special_tree.nodes[idx];
                            if !rects_overlap(&node.bbox, &box_query) {
                                continue;
                            }
                            let wholly_in_b = box_query.x0 <= node.bbox.x0
                                && node.bbox.x1 <= box_query.x1
                                && box_query.y0 <= node.bbox.y0
                                && node.bbox.y1 <= box_query.y1;
                            if !node.any_pin && wholly_in_b {
                                if node.bbox.x1 <= i_s as i64 && subtree_all_low(node.cell_bbox) {
                                    continue;
                                }
                                if node.bbox.x0 >= i_s as i64 && subtree_all_high(node.cell_bbox) {
                                    continue;
                                }
                            }
                            if node.item != usize::MAX {
                                let s = &specials[node.item];
                                if !wholly_in_cert(s, box_cert)
                                    && !special_overlaps_boxes(s, &[box_cert], budget)?
                                {
                                    continue;
                                }
                                let Some(target_high) = classify_leaf(s, budget)? else {
                                    return Ok(SplitCheck::Impossible);
                                };
                                if target_high {
                                    if s.i_min < i_s {
                                        return Ok(SplitCheck::NeedDown(s.i_min));
                                    }
                                } else if s.i_max >= i_s {
                                    return Ok(SplitCheck::NeedUp(s.i_max + 1));
                                }
                            } else {
                                stack.push(node.left);
                                stack.push(node.right);
                            }
                        }
                        Ok(SplitCheck::Valid)
                    };

                let check_h_split =
                    |j_s: usize, budget: &mut DiagonalBudget| -> Result<SplitCheck, Raised> {
                        if special_tree.nodes.is_empty() {
                            return Ok(SplitCheck::Valid);
                        }
                        let mut stack = vec![0usize];
                        while let Some(idx) = stack.pop() {
                            budget.take_step()?;
                            let node = &special_tree.nodes[idx];
                            if !rects_overlap(&node.bbox, &box_query) {
                                continue;
                            }
                            let wholly_in_b = box_query.x0 <= node.bbox.x0
                                && node.bbox.x1 <= box_query.x1
                                && box_query.y0 <= node.bbox.y0
                                && node.bbox.y1 <= box_query.y1;
                            if !node.any_pin && wholly_in_b {
                                let south_ok = if diag.rising {
                                    node.bbox.y1 <= j_s as i64 && subtree_all_high(node.cell_bbox)
                                } else {
                                    node.bbox.y1 <= j_s as i64 && subtree_all_low(node.cell_bbox)
                                };
                                let north_ok = if diag.rising {
                                    node.bbox.y0 >= j_s as i64 && subtree_all_low(node.cell_bbox)
                                } else {
                                    node.bbox.y0 >= j_s as i64 && subtree_all_high(node.cell_bbox)
                                };
                                if south_ok || north_ok {
                                    continue;
                                }
                            }
                            if node.item != usize::MAX {
                                let s = &specials[node.item];
                                if !wholly_in_cert(s, box_cert)
                                    && !special_overlaps_boxes(s, &[box_cert], budget)?
                                {
                                    continue;
                                }
                                let Some(target_high) = classify_leaf(s, budget)? else {
                                    return Ok(SplitCheck::Impossible);
                                };
                                let wants_south = if diag.rising {
                                    target_high
                                } else {
                                    !target_high
                                };
                                if wants_south {
                                    if s.j_max >= j_s {
                                        return Ok(SplitCheck::NeedUp(s.j_max + 1));
                                    }
                                } else if s.j_min < j_s {
                                    return Ok(SplitCheck::NeedDown(s.j_min));
                                }
                            } else {
                                stack.push(node.left);
                                stack.push(node.right);
                            }
                        }
                        Ok(SplitCheck::Valid)
                    };

                let (nx, ny) = (grid.gx.len() - 1, grid.gy.len() - 1);
                let coarse_cell = |a: usize, b: usize| -> bool {
                    mesh.blocks.contains_key(&(grid.gx[a].0, grid.gy[b].0))
                };
                let v_cross = |a: usize, b: usize| -> bool {
                    a > 0 && a < nx && coarse_cell(a - 1, b) && coarse_cell(a, b)
                };
                let h_cross = |a: usize, b: usize| -> bool {
                    b > 0 && b < ny && coarse_cell(a, b - 1) && coarse_cell(a, b)
                };
                let diag_len = Span::Diagonal {
                    x0: diag.x0,
                    y0: diag.y0,
                    x1: diag.x1,
                    y1: diag.y1,
                }
                .length();
                let (b_lo, b_hi) = (diag.bp.min(diag.bq), diag.bp.max(diag.bq));
                let dx_rep = grid.gx[diag.aq].1.abs_diff(grid.gx[diag.ap].1);
                let dy_rep = grid.gy[b_hi].1.abs_diff(grid.gy[b_lo].1);

                let v_cutset_ok = |a: usize, budget: &mut DiagonalBudget| -> Result<bool, Raised> {
                    budget.take_step()?;
                    let v_bot_ok = !(v_cross(a, b_lo - 1) && v_cross(a, b_lo));
                    let v_top_ok = !(v_cross(a, b_hi - 1) && v_cross(a, b_hi));
                    if !v_bot_ok || !v_top_ok {
                        return Ok(false);
                    }
                    let (h_south_ok, h_north_ok) = if diag.rising {
                        (
                            a == diag.ap || !(h_cross(a - 1, b_lo) && h_cross(a, b_lo)),
                            a == diag.aq || !(h_cross(a - 1, b_hi) && h_cross(a, b_hi)),
                        )
                    } else {
                        (
                            a == diag.aq || !(h_cross(a - 1, b_lo) && h_cross(a, b_lo)),
                            a == diag.ap || !(h_cross(a - 1, b_hi) && h_cross(a, b_hi)),
                        )
                    };
                    if !h_south_ok || !h_north_ok {
                        return Ok(false);
                    }
                    let (w_south, w_north) = if diag.rising {
                        (
                            grid.h_sum(b_lo, diag.ap, a, &coarse_cell, budget)?,
                            grid.h_sum(b_hi, a, diag.aq, &coarse_cell, budget)?,
                        )
                    } else {
                        (
                            grid.h_sum(b_lo, a, diag.aq, &coarse_cell, budget)?,
                            grid.h_sum(b_hi, diag.ap, a, &coarse_cell, budget)?,
                        )
                    };
                    let boundary = w_south + w_north;
                    if cutset_fits(dy_rep + boundary, multi_factor, diag_len) {
                        return Ok(true);
                    }
                    if b_hi - b_lo <= 64 || grid.v_pre.contains_key(&a) {
                        let w_v = grid.v_sum(a, b_lo, b_hi, &coarse_cell, budget)?;
                        if cutset_fits(w_v + boundary, multi_factor, diag_len) {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                };

                let h_cutset_ok = |b: usize, budget: &mut DiagonalBudget| -> Result<bool, Raised> {
                    budget.take_step()?;
                    let h_left_ok = !(h_cross(diag.ap - 1, b) && h_cross(diag.ap, b));
                    let h_right_ok = !(h_cross(diag.aq - 1, b) && h_cross(diag.aq, b));
                    if !h_left_ok || !h_right_ok {
                        return Ok(false);
                    }
                    let (v_west_ok, v_east_ok) = if diag.rising {
                        (
                            b == b_lo || !(v_cross(diag.ap, b - 1) && v_cross(diag.ap, b)),
                            b == b_hi || !(v_cross(diag.aq, b - 1) && v_cross(diag.aq, b)),
                        )
                    } else {
                        (
                            b == b_hi || !(v_cross(diag.ap, b - 1) && v_cross(diag.ap, b)),
                            b == b_lo || !(v_cross(diag.aq, b - 1) && v_cross(diag.aq, b)),
                        )
                    };
                    if !v_west_ok || !v_east_ok {
                        return Ok(false);
                    }
                    let (w_west, w_east) = if diag.rising {
                        (
                            grid.v_sum(diag.ap, b_lo, b, &coarse_cell, budget)?,
                            grid.v_sum(diag.aq, b, b_hi, &coarse_cell, budget)?,
                        )
                    } else {
                        (
                            grid.v_sum(diag.ap, b, b_hi, &coarse_cell, budget)?,
                            grid.v_sum(diag.aq, b_lo, b, &coarse_cell, budget)?,
                        )
                    };
                    let boundary = w_west + w_east;
                    if cutset_fits(dx_rep + boundary, multi_factor, diag_len) {
                        return Ok(true);
                    }
                    if diag.aq - diag.ap <= 64 || grid.h_pre.contains_key(&b) {
                        let w_h = grid.h_sum(b, diag.ap, diag.aq, &coarse_cell, budget)?;
                        if cutset_fits(w_h + boundary, multi_factor, diag_len) {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                };

                // Binary search a separating split line on `axis_grid[lo..=hi]`,
                // then probe up to 16 nearby grid lines if the first valid line
                // hits a tap stub. Returns `Ok(Some(true))` if pruned,
                // `Ok(Some(false))` if impossible for any split, or `Ok(None)`
                // to try the other axis.
                let search_split =
                    |lo_init: usize,
                     hi_init: usize,
                     axis_grid: &[(usize, i128)],
                     check_sep: &dyn Fn(
                        usize,
                        &mut DiagonalBudget,
                    ) -> Result<SplitCheck, Raised>,
                     cutset_ok: &dyn Fn(usize, &mut DiagonalBudget) -> Result<bool, Raised>,
                     budget: &mut DiagonalBudget|
                     -> Result<Option<bool>, Raised> {
                        let (mut lo, mut hi) = (lo_init, hi_init);
                        let mut valid_idx = None;
                        while lo <= hi {
                            let mid = lo + (hi - lo) / 2;
                            match check_sep(axis_grid[mid].0, budget)? {
                                SplitCheck::Valid => {
                                    valid_idx = Some(mid);
                                    break;
                                }
                                SplitCheck::NeedUp(req) => {
                                    budget.take_steps(binary_search_steps(axis_grid.len()))?;
                                    let next = axis_grid.partition_point(|&(idx, _)| idx < req);
                                    lo = next.max(mid + 1);
                                }
                                SplitCheck::NeedDown(req) => {
                                    budget.take_steps(binary_search_steps(axis_grid.len()))?;
                                    let pos = axis_grid.partition_point(|&(idx, _)| idx <= req);
                                    if pos == 0 || mid == 0 {
                                        break;
                                    }
                                    hi = (pos - 1).min(mid - 1);
                                }
                                SplitCheck::Impossible => return Ok(Some(false)),
                            }
                        }
                        let Some(center) = valid_idx else {
                            return Ok(None);
                        };
                        if cutset_ok(center, budget)? {
                            return Ok(Some(true));
                        }
                        let (mut left_open, mut right_open) = (true, true);
                        for step in 1..=16usize {
                            if !left_open && !right_open {
                                break;
                            }
                            if left_open {
                                if center >= lo + step {
                                    let c = center - step;
                                    if cutset_ok(c, budget)? {
                                        match check_sep(axis_grid[c].0, budget)? {
                                            SplitCheck::Valid => return Ok(Some(true)),
                                            SplitCheck::NeedUp(_) => left_open = false,
                                            SplitCheck::Impossible => return Ok(Some(false)),
                                            SplitCheck::NeedDown(_) => {}
                                        }
                                    }
                                } else {
                                    left_open = false;
                                }
                            }
                            if right_open {
                                if center + step <= hi {
                                    let c = center + step;
                                    if cutset_ok(c, budget)? {
                                        match check_sep(axis_grid[c].0, budget)? {
                                            SplitCheck::Valid => return Ok(Some(true)),
                                            SplitCheck::NeedDown(_) => right_open = false,
                                            SplitCheck::Impossible => return Ok(Some(false)),
                                            SplitCheck::NeedUp(_) => {}
                                        }
                                    }
                                } else {
                                    right_open = false;
                                }
                            }
                        }
                        Ok(None)
                    };

                // Try the shorter cross-section axis first (vertical split for
                // wide rails, horizontal split for tall rails).
                let axes = if dx_rep >= dy_rep {
                    [true, false]
                } else {
                    [false, true]
                };
                for try_vertical in axes {
                    let res = if try_vertical {
                        search_split(
                            diag.ap,
                            diag.aq,
                            &grid.gx,
                            &check_v_split,
                            &v_cutset_ok,
                            budget,
                        )?
                    } else {
                        search_split(b_lo, b_hi, &grid.gy, &check_h_split, &h_cutset_ok, budget)?
                    };
                    match res {
                        Some(true) => return Ok(true),
                        Some(false) => break,
                        None => {}
                    }
                }
            }
        }

        // Rule 3: Stacked-cut wire-pad KCL bound. `special_tree` stores each
        // special node in a unique leaf, so a single-box query returns unique
        // indices without an extra sort/dedup pass.
        if let Some(pad) = diag.pad_cert
            && !face_tree.any_touches(&pad.box_.frect, budget)?
        {
            let q = Rect {
                x0: pad.box_.i0 as i64,
                y0: pad.box_.j0 as i64,
                x1: pad.box_.i1 as i64,
                y1: pad.box_.j1 as i64,
            };
            let mut hit_ids = Vec::new();
            special_tree.collect_overlapping(&q, &mut hit_ids, budget)?;
            let mut inlets: Vec<&SpecialNode> = Vec::new();
            let mut all_cuts_inside = true;
            for idx in hit_ids {
                if !special_overlaps_boxes(&specials[idx], &[pad.box_], budget)? {
                    continue;
                }
                let s = &specials[idx];
                if !s.is_cut || !s.pin_points.is_empty() || !wholly_in_cert(s, pad.box_) {
                    all_cuts_inside = false;
                    break;
                }
                inlets.push(s);
            }
            if all_cuts_inside {
                if pad.horizontal_wire {
                    sort_budgeted_by(
                        &mut inlets,
                        |a, b| (a.i_min, a.i_max).cmp(&(b.i_min, b.i_max)),
                        || budget.take_step(),
                    )?;
                    let disjoint = inlets.windows(2).all(|w| w[0].i_max < w[1].i_min);
                    if disjoint {
                        let mut transitions = 0usize;
                        let mut prev = false;
                        for s in &inlets {
                            let cur = special_target_high(s, budget)?;
                            if cur != prev {
                                transitions += 1;
                                prev = cur;
                            }
                        }
                        if !prev {
                            transitions += 1;
                        }
                        if transitions <= 1 {
                            return Ok(true);
                        }
                    }
                } else {
                    sort_budgeted_by(
                        &mut inlets,
                        |a, b| (a.j_min, a.j_max).cmp(&(b.j_min, b.j_max)),
                        || budget.take_step(),
                    )?;
                    let disjoint = inlets.windows(2).all(|w| w[0].j_max < w[1].j_min);
                    if disjoint {
                        let start_side = diag.rising;
                        let end_side = !diag.rising;
                        let mut transitions = 0usize;
                        let mut prev = start_side;
                        for s in &inlets {
                            let cur = special_target_high(s, budget)?;
                            if cur != prev {
                                transitions += 1;
                                prev = cur;
                            }
                        }
                        if prev != end_side {
                            transitions += 1;
                        }
                        if transitions <= 1 {
                            return Ok(true);
                        }
                    }
                }
            }
        }
        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn diagonal_run(
        &self,
        layer: &str,
        net: &str,
        first: usize,
        diag: &DiagonalCut,
        root_of: &mut impl FnMut(usize) -> usize,
        specials: &[SpecialNode],
        touching: &[usize],
        budget: &mut DiagonalBudget,
    ) -> Result<BuiltDiagonal, Raised> {
        let mesh = &self.mesh;
        let (x_p, x_q) = (mesh.xs[diag.ip], mesh.xs[diag.iq]);
        let (j_lo, j_hi) = (diag.jp.min(diag.jq), diag.jp.max(diag.jq));
        let (y_lo, y_hi) = (mesh.ys[j_lo], mesh.ys[j_hi]);
        let dx = x_q - x_p;
        let h = y_hi - y_lo;
        // Evaluates the side of a rectangle inside the box relative to the box's
        // midpoint, avoiding cancellation at large coordinates: `false` is the
        // low side (SW for falling, NW for rising), `true` is the high side.
        let eval_point = |x: f64, y: f64| -> f64 {
            let ox = (x - x_p) + (x - x_q);
            let oy = (y - y_lo) + (y - y_hi);
            if diag.rising {
                ox * h - oy * dx
            } else {
                ox * h + oy * dx
            }
        };
        let rect_high = |c: [f64; 4]| -> bool {
            let ox = (c[0] - x_p) + (c[2] - x_q);
            let oy = (c[1] - y_lo) + (c[3] - y_hi);
            let value = if diag.rising {
                ox * h - oy * dx
            } else {
                ox * h + oy * dx
            };
            value > 0.0
        };
        let geom_high = |k: usize, bi: usize, bj: usize| -> bool {
            if diag.ip <= bi && bi < diag.iq && j_lo <= bj && bj < j_hi {
                rect_high(mesh.cells[k])
            } else if diag.rising {
                if (bi < diag.ip && bj >= j_lo) || (bi < diag.iq && bj >= j_hi) {
                    false
                } else if (bi >= diag.iq && bj < j_hi) || (bi >= diag.ip && bj < j_lo) {
                    true
                } else {
                    rect_high(mesh.cells[k])
                }
            } else if (bi < diag.ip && bj < j_hi) || (bi < diag.iq && bj < j_lo) {
                false
            } else if (bi >= diag.iq && bj >= j_lo) || (bi >= diag.ip && bj >= j_hi) {
                true
            } else {
                rect_high(mesh.cells[k])
            }
        };

        // Build the O(Δi + Δj) 1D strip of blocks in B that straddle or touch
        // the diagonal line `eval_point == 0`, exploiting IEEE-754 monotonicity.
        let cols = diag.iq - diag.ip;
        budget.take_steps(cols.saturating_add(2 * (j_hi - j_lo)))?;
        let mut strip_j: Vec<Range<usize>> = Vec::with_capacity(cols);
        if diag.rising {
            let (mut j_bot, mut j_top) = (j_lo, j_lo);
            for i in diag.ip..diag.iq {
                while j_bot < j_hi && eval_point(mesh.xs[i], mesh.ys[j_bot + 1]) > 0.0 {
                    j_bot += 1;
                }
                j_top = j_top.max(j_bot);
                while j_top < j_hi && eval_point(mesh.xs[i + 1], mesh.ys[j_top]) >= 0.0 {
                    j_top += 1;
                }
                strip_j.push(j_bot..j_top);
            }
        } else {
            let (mut j_top, mut j_bot) = (j_hi, j_hi);
            for i in diag.ip..diag.iq {
                while j_top > j_lo && eval_point(mesh.xs[i], mesh.ys[j_top - 1]) > 0.0 {
                    j_top -= 1;
                }
                j_bot = j_bot.min(j_top);
                while j_bot > j_lo && eval_point(mesh.xs[i + 1], mesh.ys[j_bot]) >= 0.0 {
                    j_bot -= 1;
                }
                strip_j.push(j_bot..j_top);
            }
        }
        let in_strip = |bi: usize, bj: usize| -> bool {
            diag.ip <= bi && bi < diag.iq && strip_j[bi - diag.ip].contains(&bj)
        };

        let in_ambiguous = |bi: usize, bj: usize| -> bool {
            if diag.rising {
                (bi < diag.ip && bj < j_lo) || (bi >= diag.iq && bj >= j_hi)
            } else {
                (bi < diag.ip && bj >= j_hi) || (bi >= diag.iq && bj < j_lo)
            }
        };

        // Determine any special nodes whose cells must be flipped via exact
        // coboundary so every shorted electrical node sits wholly on one side.
        let mut flips: Vec<(usize, usize, usize, i8)> = Vec::new();
        for &idx in touching {
            budget.take_step()?;
            let special = &specials[idx];
            budget.take_steps(special.cells.len())?;
            let mut in_box = false;
            let mut ambiguous = false;
            let mut has_low_ext = false;
            let mut has_high_ext = false;
            for &(k, bi, bj) in &special.cells {
                if diag.ip <= bi && bi < diag.iq && j_lo <= bj && bj < j_hi {
                    in_box = true;
                } else if in_ambiguous(bi, bj) {
                    ambiguous = true;
                } else if geom_high(k, bi, bj) {
                    has_high_ext = true;
                } else {
                    has_low_ext = true;
                }
            }
            if !in_box {
                continue;
            }
            if ambiguous {
                return Err(Raised::Electromigration(format!(
                    "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm is bridged \
                     around its concave corner by a shorted node",
                    net, layer, diag.x0, diag.y0, diag.x1, diag.y1
                )));
            }
            budget.take_steps(special.pin_points.len())?;
            let mut has_low_pin = false;
            let mut has_high_pin = false;
            for &(px2, py2) in &special.pin_points {
                let s = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
                if s < 0 {
                    has_low_pin = true;
                } else if s > 0 {
                    has_high_pin = true;
                }
            }
            if has_low_pin && has_high_pin {
                return Err(Raised::Electromigration(format!(
                    "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm has pin \
                     exits on opposite sides merged into one electrical node",
                    net, layer, diag.x0, diag.y0, diag.x1, diag.y1
                )));
            }
            let target_high = if has_low_pin {
                false
            } else if has_high_pin {
                true
            } else if has_low_ext && !has_high_ext {
                false
            } else if has_high_ext && !has_low_ext {
                true
            } else {
                rect_high(special.bbox)
            };
            budget.take_steps(special.cells.len())?;
            for &(k, bi, bj) in &special.cells {
                let init_high = geom_high(k, bi, bj);
                let delta = (target_high as i8) - (init_high as i8);
                if delta != 0 {
                    flips.push((k, bi, bj, delta));
                }
            }
        }

        let mut faces: Vec<(usize, i8)> = Vec::new();
        if flips.is_empty() {
            let mut record = |face: usize,
                              a_high: bool,
                              b_high: bool,
                              budget: &mut DiagonalBudget|
             -> Result<(), Raised> {
                if !a_high && b_high {
                    budget.take_faces(1)?;
                    faces.push((face, 1));
                } else if a_high && !b_high {
                    budget.take_faces(1)?;
                    faces.push((face, -1));
                }
                Ok(())
            };
            for (offset, range) in strip_j.iter().enumerate() {
                let i = diag.ip + offset;
                for j in range.clone() {
                    budget.take_step()?;
                    if let Some(internal) = self.block_internal.get(&(i, j)) {
                        budget.take_steps(internal.len())?;
                        for face in internal.clone() {
                            record(
                                face,
                                geom_high(mesh.a[face], i, j),
                                geom_high(mesh.b[face], i, j),
                                budget,
                            )?;
                        }
                    }
                    if i > 0
                        && let Some(fs) = self.right_faces.get(&(i - 1, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            record(
                                face,
                                geom_high(mesh.a[face], i - 1, j),
                                geom_high(mesh.b[face], i, j),
                                budget,
                            )?;
                        }
                    }
                    if j > 0
                        && let Some(fs) = self.above_faces.get(&(i, j - 1))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            record(
                                face,
                                geom_high(mesh.a[face], i, j - 1),
                                geom_high(mesh.b[face], i, j),
                                budget,
                            )?;
                        }
                    }
                    if !in_strip(i + 1, j)
                        && let Some(fs) = self.right_faces.get(&(i, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            record(
                                face,
                                geom_high(mesh.a[face], i, j),
                                geom_high(mesh.b[face], i + 1, j),
                                budget,
                            )?;
                        }
                    }
                    if !in_strip(i, j + 1)
                        && let Some(fs) = self.above_faces.get(&(i, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            record(
                                face,
                                geom_high(mesh.a[face], i, j),
                                geom_high(mesh.b[face], i, j + 1),
                                budget,
                            )?;
                        }
                    }
                }
            }
            sort_budgeted_by(&mut faces, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
        } else {
            // Start from the initial 1D geometric cut C_0, then apply exact
            // coboundary flips `c[f] += delta(b) - delta(a)` for every flipped
            // cell of every touching special node. Accumulate in deterministic
            // traversal order and fold with `sort_budgeted_by` so step counts
            // never depend on HashMap seeds and stay O(1) per face touch.
            let mut cut_entries: Vec<(usize, i8)> = Vec::new();
            let compact_cut = |entries: &mut Vec<(usize, i8)>,
                               budget: &mut DiagonalBudget|
             -> Result<(), Raised> {
                if entries.is_empty() {
                    return Ok(());
                }
                sort_budgeted_by(entries, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
                budget.take_steps(entries.len())?;
                let mut write = 0usize;
                let mut i = 0usize;
                while i < entries.len() {
                    let face = entries[i].0;
                    let mut sum = 0i32;
                    while i < entries.len() && entries[i].0 == face {
                        sum += i32::from(entries[i].1);
                        i += 1;
                    }
                    if sum != 0 {
                        entries[write] = (face, sum.clamp(-128, 127) as i8);
                        write += 1;
                    }
                }
                entries.truncate(write);
                Ok(())
            };
            let compact_limit = budget.faces_left.saturating_mul(4);
            let mut add_cut = |face: usize,
                               change: i8,
                               budget: &mut DiagonalBudget|
             -> Result<(), Raised> {
                if change == 0 {
                    return Ok(());
                }
                if budget.faces_left == 0 {
                    return Err(Raised::Memory(format!(
                        "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                    )));
                }
                cut_entries.push((face, change));
                if cut_entries.len() > compact_limit {
                    compact_cut(&mut cut_entries, budget)?;
                    if cut_entries.len() > budget.faces_left {
                        return Err(Raised::Memory(format!(
                            "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                        )));
                    }
                }
                Ok(())
            };
            for (offset, range) in strip_j.iter().enumerate() {
                let i = diag.ip + offset;
                for j in range.clone() {
                    budget.take_step()?;
                    if let Some(internal) = self.block_internal.get(&(i, j)) {
                        budget.take_steps(internal.len())?;
                        for face in internal.clone() {
                            let s = (geom_high(mesh.b[face], i, j) as i8)
                                - (geom_high(mesh.a[face], i, j) as i8);
                            add_cut(face, s, budget)?;
                        }
                    }
                    if i > 0
                        && let Some(fs) = self.right_faces.get(&(i - 1, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            let s = (geom_high(mesh.b[face], i, j) as i8)
                                - (geom_high(mesh.a[face], i - 1, j) as i8);
                            add_cut(face, s, budget)?;
                        }
                    }
                    if j > 0
                        && let Some(fs) = self.above_faces.get(&(i, j - 1))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            let s = (geom_high(mesh.b[face], i, j) as i8)
                                - (geom_high(mesh.a[face], i, j - 1) as i8);
                            add_cut(face, s, budget)?;
                        }
                    }
                    if !in_strip(i + 1, j)
                        && let Some(fs) = self.right_faces.get(&(i, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            let s = (geom_high(mesh.b[face], i + 1, j) as i8)
                                - (geom_high(mesh.a[face], i, j) as i8);
                            add_cut(face, s, budget)?;
                        }
                    }
                    if !in_strip(i, j + 1)
                        && let Some(fs) = self.above_faces.get(&(i, j))
                    {
                        budget.take_steps(fs.len())?;
                        for &face in fs {
                            let s = (geom_high(mesh.b[face], i, j + 1) as i8)
                                - (geom_high(mesh.a[face], i, j) as i8);
                            add_cut(face, s, budget)?;
                        }
                    }
                }
            }
            for (k, bi, bj, delta) in flips {
                budget.take_step()?;
                let block = mesh.blocks[&(bi, bj)];
                let local = k - block.first;
                let (s, t) = (local / block.q, local % block.q);
                if let Some(internal) = self.block_internal.get(&(bi, bj)) {
                    let base = internal.start;
                    let (p, q) = (block.p, block.q);
                    let pos = |cs: usize, ct: usize| -> usize {
                        if cs + 1 < p {
                            base + cs * (2 * q - 1) + 2 * ct
                        } else {
                            base + (p - 1) * (2 * q - 1) + ct
                        }
                    };
                    if s + 1 < p {
                        let f = pos(s, t);
                        debug_assert_eq!(mesh.a[f], k);
                        add_cut(f, -delta, budget)?;
                    }
                    if t + 1 < q {
                        let f = pos(s, t) + usize::from(s + 1 < p);
                        debug_assert_eq!(mesh.a[f], k);
                        add_cut(f, -delta, budget)?;
                    }
                    if s > 0 {
                        let f = pos(s - 1, t);
                        debug_assert_eq!(mesh.b[f], k);
                        add_cut(f, delta, budget)?;
                    }
                    if t > 0 {
                        let f = pos(s, t - 1) + usize::from(s + 1 < p);
                        debug_assert_eq!(mesh.b[f], k);
                        add_cut(f, delta, budget)?;
                    }
                }
                if s == 0
                    && bi > 0
                    && let Some(fs) = self.right_faces.get(&(bi - 1, bj))
                {
                    budget.take_steps(fs.len())?;
                    for &f in fs {
                        if mesh.b[f] == k {
                            add_cut(f, delta, budget)?;
                        }
                    }
                }
                if s + 1 == block.p
                    && let Some(fs) = self.right_faces.get(&(bi, bj))
                {
                    budget.take_steps(fs.len())?;
                    for &f in fs {
                        if mesh.a[f] == k {
                            add_cut(f, -delta, budget)?;
                        }
                    }
                }
                if t == 0
                    && bj > 0
                    && let Some(fs) = self.above_faces.get(&(bi, bj - 1))
                {
                    budget.take_steps(fs.len())?;
                    for &f in fs {
                        if mesh.b[f] == k {
                            add_cut(f, delta, budget)?;
                        }
                    }
                }
                if t + 1 == block.q
                    && let Some(fs) = self.above_faces.get(&(bi, bj))
                {
                    budget.take_steps(fs.len())?;
                    for &f in fs {
                        if mesh.a[f] == k {
                            add_cut(f, -delta, budget)?;
                        }
                    }
                }
            }
            compact_cut(&mut cut_entries, budget)?;
            budget.take_faces(cut_entries.len())?;
            faces = cut_entries;
        }

        if faces.is_empty() {
            return Err(Raised::Electromigration(format!(
                "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm has no \
                 unshorted faces separating its sides",
                net, layer, diag.x0, diag.y0, diag.x1, diag.y1
            )));
        }
        // Validate every crossing face against the final electrical nodes.
        for &(face, sign) in &faces {
            if (sign != 1 && sign != -1)
                || root_of(first + mesh.a[face]) == root_of(first + mesh.b[face])
            {
                return Err(Raised::Electromigration(format!(
                    "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm is bridged \
                     by a shorted cut, via array, or pin node across both sides",
                    net, layer, diag.x0, diag.y0, diag.x1, diag.y1
                )));
            }
        }

        // Fixed physical boundary averages on ∂B_low and ∂B_high for poly
        // layers (used by the poly DC voltage-drop check), using length-weighted
        // linear interpolation onto the box's exterior lines.
        let (low_end, high_end) = if layer == "poly" {
            let mut low_weights: Vec<(usize, f64)> = Vec::new();
            let mut high_weights: Vec<(usize, f64)> = Vec::new();
            let mut low_total = 0.0;
            let mut high_total = 0.0;
            let compact_weights = |entries: &mut Vec<(usize, f64)>,
                                   budget: &mut DiagonalBudget|
             -> Result<(), Raised> {
                if entries.is_empty() {
                    return Ok(());
                }
                sort_budgeted_by(entries, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
                budget.take_steps(entries.len())?;
                let mut write = 0usize;
                let mut i = 0usize;
                while i < entries.len() {
                    let root = entries[i].0;
                    let mut sum = 0.0;
                    while i < entries.len() && entries[i].0 == root {
                        sum += entries[i].1;
                        i += 1;
                    }
                    entries[write] = (root, sum);
                    write += 1;
                }
                entries.truncate(write);
                Ok(())
            };
            let compact_weight_limit = budget.faces_left.saturating_mul(4);
            let mut add_edge = |fs: &[usize],
                                vertical: bool,
                                is_high_end: bool,
                                budget: &mut DiagonalBudget|
             -> Result<(), Raised> {
                budget.take_steps(fs.len())?;
                let (entries, total) = if is_high_end {
                    (&mut high_weights, &mut high_total)
                } else {
                    (&mut low_weights, &mut low_total)
                };
                for &face in fs {
                    let ca = mesh.cells[mesh.a[face]];
                    let cb = mesh.cells[mesh.b[face]];
                    let (len, da, db) = if vertical {
                        let lo = max(ca[1], cb[1]);
                        let hi = min(ca[3], cb[3]);
                        (hi - lo, (ca[2] - ca[0]) * 0.5, (cb[2] - cb[0]) * 0.5)
                    } else {
                        let lo = max(ca[0], cb[0]);
                        let hi = min(ca[2], cb[2]);
                        (hi - lo, (ca[3] - ca[1]) * 0.5, (cb[3] - cb[1]) * 0.5)
                    };
                    if len <= 0.0 {
                        continue;
                    }
                    if budget.faces_left == 0 {
                        return Err(Raised::Memory(format!(
                            "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                        )));
                    }
                    let span = da + db;
                    let (wa, wb) = if span > 0.0 {
                        (db / span, da / span)
                    } else {
                        (0.5, 0.5)
                    };
                    entries.push((root_of(first + mesh.a[face]), len * wa));
                    entries.push((root_of(first + mesh.b[face]), len * wb));
                    if entries.len() > compact_weight_limit {
                        compact_weights(entries, budget)?;
                        if entries.len() > budget.faces_left {
                            return Err(Raised::Memory(format!(
                                "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                            )));
                        }
                    }
                    *total += len;
                }
                Ok(())
            };
            budget.take_steps((j_hi - j_lo).saturating_add(diag.iq - diag.ip))?;
            for j in j_lo..j_hi {
                if let Some(prev_i) = diag.ip.checked_sub(1)
                    && let Some(fs) = self.right_faces.get(&(prev_i, j))
                {
                    add_edge(fs, true, false, budget)?;
                }
                if let Some(last_i) = diag.iq.checked_sub(1)
                    && let Some(fs) = self.right_faces.get(&(last_i, j))
                {
                    add_edge(fs, true, true, budget)?;
                }
            }
            for i in diag.ip..diag.iq {
                if let Some(prev_j) = j_lo.checked_sub(1)
                    && let Some(fs) = self.above_faces.get(&(i, prev_j))
                {
                    add_edge(fs, false, diag.rising, budget)?;
                }
                if let Some(last_j) = j_hi.checked_sub(1)
                    && let Some(fs) = self.above_faces.get(&(i, last_j))
                {
                    add_edge(fs, false, !diag.rising, budget)?;
                }
            }
            let finalize_end = |mut weights: Vec<(usize, f64)>,
                                total: f64,
                                budget: &mut DiagonalBudget|
             -> Result<Vec<(usize, f64)>, Raised> {
                compact_weights(&mut weights, budget)?;
                budget.take_faces(weights.len())?;
                if total > 0.0 {
                    for (_, w) in &mut weights {
                        *w /= total;
                    }
                    Ok(weights)
                } else {
                    Ok(Vec::new())
                }
            };
            let low_end = finalize_end(low_weights, low_total, budget)?;
            let high_end = finalize_end(high_weights, high_total, budget)?;
            (low_end, high_end)
        } else {
            (Vec::new(), Vec::new())
        };

        Ok(BuiltDiagonal {
            run: Run {
                span: Span::Diagonal {
                    x0: diag.x0,
                    y0: diag.y0,
                    x1: diag.x1,
                    y1: diag.y1,
                },
                faces,
            },
            low_end,
            high_end,
        })
    }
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

/// Whether closed float rectangles `a` and `b` share any point.
fn rects_touch_f64(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Bounding union of two float rectangles.
fn rect_union_f64(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether half-open rectangles `[a.x0, a.x1) x [a.y0, a.y1)` and
/// `[b.x0, b.x1) x [b.y0, b.y1)` have non-empty intersection.
fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Exact union of two `Rect`s.
fn rect_union(a: &Rect, b: &Rect) -> Rect {
    Rect {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    }
}

/// Compact static 2D BVH over rounded mesh rectangles for fast closed-touch
/// queries without fixed-size grid bucket explosions on arbitrarily large
/// rectangles.
struct RectTree {
    nodes: Vec<RectTreeNode>,
}

struct RectTreeNode {
    bbox: [f64; 4],
    left: usize,
    right: usize,
    /// `usize::MAX` for internal nodes, otherwise the stored item value.
    item: usize,
}

/// Exact worst-case comparison count for `slice::partition_point` /
/// `slice::binary_search_by` on a slice of length `len`: `ceil(log2(len)) + 1`
/// (0 for an empty slice).
pub(crate) fn binary_search_steps(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (usize::BITS - (len - 1).leading_zeros()) as usize + 1
    }
}

/// Natural merge sort charging `charge()` on every element comparison so
/// sorting stops immediately on budget exhaustion, takes `n - 1` comparisons
/// with zero scratch allocation on already-sorted input, bounds total work to
/// `O(comparisons)` (merging only the shorter run into a reusable buffer), and
/// uses `O(n log n)` comparisons on any input or toolchain.
pub(crate) fn sort_budgeted_by<T: Copy>(
    slice: &mut [T],
    mut cmp: impl FnMut(&T, &T) -> Ordering,
    mut charge: impl FnMut() -> Result<(), Raised>,
) -> Result<(), Raised> {
    let n = slice.len();
    if n <= 1 {
        return Ok(());
    }
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut buf: Vec<T> = Vec::new();
    let merge_at = |slice: &mut [T],
                    stack: &mut Vec<(usize, usize)>,
                    idx: usize,
                    buf: &mut Vec<T>,
                    cmp: &mut dyn FnMut(&T, &T) -> Ordering,
                    charge: &mut dyn FnMut() -> Result<(), Raised>|
     -> Result<(), Raised> {
        let (a, len1) = stack[idx];
        let (b, len2) = stack[idx + 1];
        let c = b + len2;
        if len1 <= len2 {
            buf.clear();
            buf.extend_from_slice(&slice[a..b]);
            let (mut li, mut ri, mut out) = (0usize, b, a);
            while li < len1 && ri < c {
                charge()?;
                if cmp(&slice[ri], &buf[li]) == Ordering::Less {
                    slice[out] = slice[ri];
                    ri += 1;
                } else {
                    slice[out] = buf[li];
                    li += 1;
                }
                out += 1;
            }
            if li < len1 {
                slice[out..c].copy_from_slice(&buf[li..len1]);
            }
        } else {
            buf.clear();
            buf.extend_from_slice(&slice[b..c]);
            let (mut li, mut ri, mut out) = (b, len2, c);
            while li > a && ri > 0 {
                charge()?;
                if cmp(&buf[ri - 1], &slice[li - 1]) == Ordering::Less {
                    out -= 1;
                    li -= 1;
                    slice[out] = slice[li];
                } else {
                    out -= 1;
                    ri -= 1;
                    slice[out] = buf[ri];
                }
            }
            if ri > 0 {
                slice[a..a + ri].copy_from_slice(&buf[..ri]);
            }
        }
        stack[idx].1 = len1 + len2;
        stack.remove(idx + 1);
        Ok(())
    };

    let mut i = 0usize;
    while i < n {
        let start = i;
        if i + 1 == n {
            i = n;
        } else {
            charge()?;
            if cmp(&slice[i + 1], &slice[i]) == Ordering::Less {
                i += 2;
                while i < n {
                    charge()?;
                    if cmp(&slice[i], &slice[i - 1]) == Ordering::Less {
                        i += 1;
                    } else {
                        break;
                    }
                }
                slice[start..i].reverse();
            } else {
                i += 2;
                while i < n {
                    charge()?;
                    if cmp(&slice[i], &slice[i - 1]) != Ordering::Less {
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        stack.push((start, i - start));
        while stack.len() > 1 {
            let m = stack.len();
            if (m >= 3 && stack[m - 3].1 <= stack[m - 2].1 + stack[m - 1].1)
                || (m >= 4 && stack[m - 4].1 <= stack[m - 3].1 + stack[m - 2].1)
            {
                let target = if stack[m - 3].1 < stack[m - 1].1 {
                    m - 3
                } else {
                    m - 2
                };
                merge_at(slice, &mut stack, target, &mut buf, &mut cmp, &mut charge)?;
            } else if stack[m - 2].1 <= stack[m - 1].1 {
                merge_at(slice, &mut stack, m - 2, &mut buf, &mut cmp, &mut charge)?;
            } else {
                break;
            }
        }
    }
    while stack.len() > 1 {
        let mut m = stack.len() - 2;
        if m > 0 && stack[m - 1].1 < stack[m + 1].1 {
            m -= 1;
        }
        merge_at(slice, &mut stack, m, &mut buf, &mut cmp, &mut charge)?;
    }
    Ok(())
}

/// Exact total item visits across every slice of a balanced binary split
/// (`mid = len / 2`) over `n` items: `n * (floor(log2(n)) + 1) + 2 * (n - 2^floor(log2(n)))`.
fn bvh_build_steps(n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let k = (usize::BITS - 1 - n.leading_zeros()) as usize;
    n.saturating_mul(k + 1)
        .saturating_add(2usize.saturating_mul(n - (1usize << k)))
}

impl RectTree {
    fn build_precharged(mut items: Vec<([f64; 4], usize)>) -> Self {
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [([f64; 4], usize)],
        nodes: &mut Vec<RectTreeNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let idx = nodes.len();
            nodes.push(RectTreeNode {
                bbox: items[0].0,
                left: 0,
                right: 0,
                item: items[0].1,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        for &(r, _) in &items[1..] {
            bbox = rect_union_f64(&bbox, &r);
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                a.0[0] + a.0[2]
            } else {
                a.0[1] + a.0[3]
            };
            let kb = if split_x {
                b.0[0] + b.0[2]
            } else {
                b.0[1] + b.0[3]
            };
            ka.total_cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(RectTreeNode {
            bbox,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }

    fn any_touches(&self, query: &[f64; 4], budget: &mut DiagonalBudget) -> Result<bool, Raised> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_touch_f64(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                return Ok(true);
            }
            stack.push(node.left);
            stack.push(node.right);
        }
        Ok(false)
    }
}

/// Lazily constructed static 2D BVH over rounded mesh rectangles. Checks and
/// charges both collection and BVH build steps against `DiagonalBudget` before
/// allocating either the item or node buffers.
type LazyRectSource<'a> = Box<dyn FnOnce() -> Vec<[f64; 4]> + 'a>;

pub(crate) struct LazyRectTree<'a> {
    count: usize,
    source: Option<LazyRectSource<'a>>,
    tree: Option<RectTree>,
}

impl<'a> LazyRectTree<'a> {
    pub(crate) fn empty() -> Self {
        Self {
            count: 0,
            source: None,
            tree: Some(RectTree { nodes: Vec::new() }),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_rects(rects: Vec<[f64; 4]>) -> Self {
        let count = rects.len();
        Self::lazy(count, move || rects)
    }

    pub(crate) fn lazy(count: usize, source: impl FnOnce() -> Vec<[f64; 4]> + 'a) -> Self {
        Self {
            count,
            source: Some(Box::new(source)),
            tree: None,
        }
    }

    pub(crate) fn any_touches(
        &mut self,
        query: &[f64; 4],
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if self.tree.is_none() {
            let needed = self.count.saturating_add(bvh_build_steps(self.count));
            budget.take_steps(needed)?;
            let rects = self.source.take().expect("initialized once")();
            debug_assert_eq!(rects.len(), self.count);
            let tree = RectTree::build_precharged(
                rects.into_iter().enumerate().map(|(i, r)| (r, i)).collect(),
            );
            self.tree = Some(tree);
        }
        self.tree
            .as_ref()
            .expect("built")
            .any_touches(query, budget)
    }
}

/// Static 2D BVH over `SpecialNode`s storing each subtree's block-index bbox,
/// cell-coordinate bbox, and whether any special in the subtree holds a pin,
/// enabling `O(log S)` subtree-pruned split checks on rails with many contacts.
struct SpecialTree {
    nodes: Vec<SpecialTreeNode>,
}

struct SpecialTreeNode {
    bbox: Rect,
    cell_bbox: [f64; 4],
    any_pin: bool,
    left: usize,
    right: usize,
    item: usize,
}

impl SpecialTree {
    fn build(specials: &[SpecialNode], budget: &mut DiagonalBudget) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(specials.len()))?;
        let mut items: Vec<(Rect, [f64; 4], bool, usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                (
                    Rect {
                        x0: s.i_min as i64,
                        y0: s.j_min as i64,
                        x1: (s.i_max + 1) as i64,
                        y1: (s.j_max + 1) as i64,
                    },
                    s.bbox,
                    !s.pin_points.is_empty(),
                    idx,
                )
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Ok(Self { nodes })
    }

    fn build_slice(
        items: &mut [(Rect, [f64; 4], bool, usize)],
        nodes: &mut Vec<SpecialTreeNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, cell_bbox, any_pin, item) = items[0];
            let idx = nodes.len();
            nodes.push(SpecialTreeNode {
                bbox,
                cell_bbox,
                any_pin,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let (mut bbox, mut cell_bbox, mut any_pin, _) = items[0];
        for &(r, cb, pin, _) in &items[1..] {
            bbox = rect_union(&bbox, &r);
            cell_bbox[0] = cell_bbox[0].min(cb[0]);
            cell_bbox[1] = cell_bbox[1].min(cb[1]);
            cell_bbox[2] = cell_bbox[2].max(cb[2]);
            cell_bbox[3] = cell_bbox[3].max(cb[3]);
            any_pin |= pin;
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                i128::from(a.0.x0) + i128::from(a.0.x1)
            } else {
                i128::from(a.0.y0) + i128::from(a.0.y1)
            };
            let kb = if split_x {
                i128::from(b.0.x0) + i128::from(b.0.x1)
            } else {
                i128::from(b.0.y0) + i128::from(b.0.y1)
            };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(SpecialTreeNode {
            bbox,
            cell_bbox,
            any_pin,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }

    fn collect_overlapping(
        &self,
        query: &Rect,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }

    /// Collects every special overlapping `box_query` that could possibly have
    /// exterior cells, pin points, or cells on both sides of the diagonal line
    /// `eval_point == 0`. Skips entire pin-free subtrees wholly inside
    /// `box_query` whose `cell_bbox` lies strictly on one side of the diagonal,
    /// since every cell in such a subtree has `delta == 0`.
    fn collect_straddling(
        &self,
        box_query: &Rect,
        rising: bool,
        eval_point: &impl Fn(f64, f64) -> f64,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, box_query) {
                continue;
            }
            let wholly_in_b = box_query.x0 <= node.bbox.x0
                && node.bbox.x1 <= box_query.x1
                && box_query.y0 <= node.bbox.y0
                && node.bbox.y1 <= box_query.y1;
            if !node.any_pin && wholly_in_b {
                let c = node.cell_bbox;
                let all_low = if rising {
                    eval_point(c[2], c[1]) <= 0.0
                } else {
                    eval_point(c[2], c[3]) <= 0.0
                };
                let all_high = if rising {
                    eval_point(c[0], c[3]) > 0.0
                } else {
                    eval_point(c[0], c[1]) > 0.0
                };
                if all_low || all_high {
                    continue;
                }
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }

    fn collect_up_to(
        &self,
        query: &Rect,
        limit: usize,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
        mut keep: impl FnMut(usize, &mut DiagonalBudget) -> Result<bool, Raised>,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() || out.len() >= limit {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                if !out.contains(&node.item) && keep(node.item, budget)? {
                    out.push(node.item);
                    if out.len() >= limit {
                        return Ok(());
                    }
                }
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }
}

/// Smallest `f64` strictly greater than positive finite `x` (or `INFINITY`
/// if `x` is already `f64::MAX` or non-finite).
pub(crate) fn next_up_pos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::INFINITY;
    }
    if x <= 0.0 {
        return f64::from_bits(1);
    }
    f64::from_bits(x.to_bits() + 1)
}

/// Upper-bound conversion of `w: u128` to `f64` (rounding toward `+∞`).
fn u128_to_f64_up(w: u128) -> f64 {
    let f = w as f64;
    if !f.is_finite() {
        return f64::INFINITY;
    }
    if (f as u128) < w { next_up_pos(f) } else { f }
}

/// Sound upper-bound test guaranteeing `factor * sum_i Span::Axis::length(S_i) <= diag_len`,
/// where `w_reported` is the exact integer sum of `high - low` across the
/// cutset's reported mesh lines (`xs`/`ys`, each exact integers as `i128`).
fn cutset_fits(w_reported: u128, factor: f64, diag_len: f64) -> bool {
    if !factor.is_finite() || factor < 1.0 || !diag_len.is_finite() || diag_len <= 0.0 {
        return false;
    }
    if w_reported == 0 {
        return true;
    }
    let w_f = if w_reported <= (1u128 << 53) {
        w_reported as f64
    } else {
        next_up_pos(u128_to_f64_up(w_reported))
    };
    let scaled = if factor == 1.0 {
        w_f
    } else {
        next_up_pos(w_f * factor)
    };
    scaled <= diag_len
}

/// Exact product `u * v` as `(hi, lo)` where `u < 2^65` and `v: u64`.
fn mul_u65_u64(u: u128, v: u64) -> (u128, u128) {
    let u_hi = u >> 64;
    let u_lo = u as u64 as u128;
    let p0 = u_lo * u128::from(v);
    if u_hi == 0 {
        (0, p0)
    } else {
        let (lo, c) = p0.overflowing_add(u128::from(v) << 64);
        (u128::from(c), lo)
    }
}

/// Exact product `a * b` as `(hi, lo)` where `val = hi * 2^128 + lo`, for any
/// `a, b <= 2^64` (such as differences between `f64`-rounded `i64` coordinates).
fn mul_u65_u65(a: u128, b: u128) -> (u128, u128) {
    let (a_hi, a_lo) = (a >> 64, a as u64 as u128);
    let (b_hi, b_lo) = (b >> 64, b as u64 as u128);
    let lo_lo = a_lo * b_lo;
    let mid = a_hi * b_lo + b_hi * a_lo + (lo_lo >> 64);
    let hi = a_hi * b_hi + (mid >> 64);
    let lo = ((mid & u128::from(u64::MAX)) << 64) | (lo_lo as u64 as u128);
    (hi, lo)
}

/// Exact positive run/rise ratio `(dx, dy)` (`dy > 0`, both `<= 2^64`).
type Ray = (u128, u128);

/// Exact comparison of two run/rise ratios `a.0 / a.1` vs `b.0 / b.1`
/// (`a.1 > 0`, `b.1 > 0`, all `<= 2^64`) with zero overflow.
fn cmp_ray(a: Ray, b: Ray) -> Ordering {
    mul_u65_u65(a.0, b.1).cmp(&mul_u65_u65(b.0, a.1))
}

/// Exact sign (-1 low, 0 on line, +1 high) of a point given in doubled integer
/// coordinates `(px2, py2) = (2 * x, 2 * y)` relative to the diagonal segment
/// `(x0, y0) -> (x1, y1)` (`x0 < x1`, `y0 != y1`), with zero overflow for any
/// `i64` coordinates.
fn sign_side_doubled(px2: i128, py2: i128, x0: i64, y0: i64, x1: i64, y1: i64) -> i8 {
    let dx = x1.abs_diff(x0);
    let dy = y1.abs_diff(y0);
    let a = px2 - 2 * i128::from(x0);
    let c = if y1 > y0 {
        py2 - 2 * i128::from(y0)
    } else {
        2 * i128::from(y0) - py2
    };
    let (sa, sc) = (a.signum(), c.signum());
    let ord = match sa.cmp(&sc) {
        Ordering::Equal if sa == 0 => Ordering::Equal,
        Ordering::Equal => {
            let lhs = mul_u65_u64(a.unsigned_abs(), dy);
            let rhs = mul_u65_u64(c.unsigned_abs(), dx);
            if sa > 0 { lhs.cmp(&rhs) } else { rhs.cmp(&lhs) }
        }
        other => other,
    };
    match ord {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// A concave corner of the merged union on the coarse edge grid: its edge-grid
/// indices `(a, b)`, its mesh grid indices `(ix, iy)`, its exact coordinates
/// `(x, y)` in nm, and the far end of each of the two orthogonal cross-sections
/// of the union that end at it.
#[derive(Clone, Copy)]
struct Concave {
    a: usize,
    b: usize,
    ix: usize,
    iy: usize,
    x: i64,
    y: i64,
    /// Far edge-grid index of the horizontal cross-section ending at this corner
    /// (`a_hi` for NW-out / SW-out; `a_lo` for SE-out / NE-out).
    h_end: usize,
    /// Far edge-grid index of the vertical cross-section ending at this corner
    /// (`b_lo` for NW-out / NE-out; `b_hi` for SE-out / SW-out).
    v_end: usize,
}

/// A geometrically closed region on one side of a diagonal bounded by
/// orthogonal cross-sections of total width `<= |pq|`, in both rounded mesh
/// coordinates and mesh grid indices.
#[derive(Clone, Copy)]
pub(crate) struct CertBox {
    pub frect: [f64; 4],
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
}

/// A straight wire segment with dead-end pad enclosure lips on both sides
/// whose full pad width is `<= |pq|`.
#[derive(Clone, Copy)]
pub(crate) struct PadCert {
    pub box_: CertBox,
    pub horizontal_wire: bool,
}

impl SplitGrid {
    fn v_sum(
        &self,
        a: usize,
        b0: usize,
        b1: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if b0 >= b1 {
            return Ok(0);
        }
        if let Some(pre) = self.v_pre.get(&a) {
            return Ok(pre[b1] - pre[b0]);
        }
        let mut sum = 0u128;
        for b in b0..b1 {
            budget.take_step()?;
            if cell(a - 1, b) && cell(a, b) {
                sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
            }
        }
        Ok(sum)
    }

    fn h_sum(
        &self,
        b: usize,
        a0: usize,
        a1: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if a0 >= a1 {
            return Ok(0);
        }
        if let Some(pre) = self.h_pre.get(&b) {
            return Ok(pre[a1] - pre[a0]);
        }
        let mut sum = 0u128;
        for a in a0..a1 {
            budget.take_step()?;
            if cell(a, b - 1) && cell(a, b) {
                sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
            }
        }
        Ok(sum)
    }
}

/// A diagonal cross-section between two opposing concave corners, by their
/// coarse edge-grid indices `(ap, bp)`, `(aq, bq)`, mesh grid indices `(ip, jp)`
/// and `(iq, jq)` with `ip < iq`, and exact mesh-grid integer coordinates
/// `(x0, y0) -> (x1, y1)`. `rising` is true for `SW-out -> NE-out` (`jp < jq`)
/// and false for `NW-out -> SE-out` (`jp > jq`).
#[derive(Clone, Copy)]
pub(crate) struct DiagonalCut {
    pub ap: usize,
    pub bp: usize,
    pub aq: usize,
    pub bq: usize,
    pub ip: usize,
    pub jp: usize,
    pub iq: usize,
    pub jq: usize,
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
    pub rising: bool,
    pub low_cert: Option<CertBox>,
    pub high_cert: Option<CertBox>,
    pub pad_cert: Option<PadCert>,
}

/// Whether `v` converts losslessly to IEEE-754 `f64` (true for every `i64`
/// with `|v| <= 2^53`).
fn is_exact_f64(v: i64) -> bool {
    (v as f64) as i128 == i128::from(v)
}

/// Whether `r` reaches coordinates at or past `2^53` nm where `f64` ULP exceeds
/// 1 nm and interior seams, buried shapes, or fallback step sizes can collapse
/// distinct nanometre grid lines onto one float.
pub(crate) fn near_f64_limit(r: &Rect) -> bool {
    const LIMIT: u64 = 1u64 << 53;
    r.x0.unsigned_abs() >= LIMIT
        || r.x1.unsigned_abs() >= LIMIT
        || r.y0.unsigned_abs() >= LIMIT
        || r.y1.unsigned_abs() >= LIMIT
}

/// Each original edge mapped to its first index in `lines`, deduplicated so
/// mesh indices and reported mesh-line coordinates (`lines[idx] as i128`)
/// strictly increase. Also returns whether every input `i64` edge was
/// represented losslessly in `f64`. Charges `budget` before allocating or
/// binary searching.
fn edge_grid(
    edges: &[i64],
    lines: &[f64],
    count: usize,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<(usize, i128)>, bool), Raised> {
    budget.take_steps(
        edges
            .len()
            .saturating_mul(binary_search_steps(lines.len()).max(1)),
    )?;
    let mut all_exact = true;
    let mut grid: Vec<(usize, i128)> = Vec::new();
    for &e in edges {
        if !is_exact_f64(e) {
            all_exact = false;
        }
        let idx = searchsorted(lines, e as f64, false).min(count);
        if grid.last().is_none_or(|&(last_idx, _)| last_idx != idx) {
            grid.push((idx, lines[idx] as i128));
        }
    }
    Ok((grid, all_exact))
}

/// Lazily cached prefix-sum or budgeted direct-scan evaluator for coarse-grid
/// orthogonal cross-section reported lengths along `x = gx[a]` and `y = gy[b]`.
/// A grid line's prefix table is built on demand only once direct scans on that
/// line would exceed its length (capped at `MOST_PREFIX_ENTRIES` total entries),
/// so unqueried or single-cell lines never waste budget or evict hot lines.
struct CrossingSums<'a, F: Fn(usize, usize) -> bool> {
    gx: &'a [(usize, i128)],
    gy: &'a [(usize, i128)],
    cell: &'a F,
    /// Cached prefix sums for hot vertical grid lines `a`.
    v_pre: HashMap<usize, Vec<u128>>,
    /// Cached prefix sums for hot horizontal grid lines `b`.
    h_pre: HashMap<usize, Vec<u128>>,
    /// Cumulative direct-scan cells evaluated per uncached vertical/horizontal line.
    v_work: HashMap<usize, usize>,
    h_work: HashMap<usize, usize>,
    entries_used: usize,
}

impl<'a, F: Fn(usize, usize) -> bool> CrossingSums<'a, F> {
    fn new(gx: &'a [(usize, i128)], gy: &'a [(usize, i128)], cell: &'a F) -> Self {
        Self {
            gx,
            gy,
            cell,
            v_pre: HashMap::new(),
            h_pre: HashMap::new(),
            v_work: HashMap::new(),
            h_work: HashMap::new(),
            entries_used: 0,
        }
    }

    fn v_cross(&self, a: usize, b: usize) -> bool {
        (self.cell)(a - 1, b) && (self.cell)(a, b)
    }

    fn h_cross(&self, a: usize, b: usize) -> bool {
        (self.cell)(a, b - 1) && (self.cell)(a, b)
    }

    fn v_sum(
        &mut self,
        a: usize,
        b0: usize,
        b1: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if b0 >= b1 {
            return Ok(0);
        }
        if let Some(pre) = self.v_pre.get(&a) {
            return Ok(pre[b1] - pre[b0]);
        }
        let ny = self.gy.len() - 1;
        let span = b1 - b0;
        let work = self.v_work.entry(a).or_insert(0);
        *work = work.saturating_add(span);
        if *work >= ny && self.entries_used.saturating_add(ny + 1) <= MOST_PREFIX_ENTRIES {
            budget.take_steps(ny + 1)?;
            let mut pre = Vec::with_capacity(ny + 1);
            let mut sum = 0u128;
            pre.push(0);
            for b in 0..ny {
                if (self.cell)(a - 1, b) && (self.cell)(a, b) {
                    sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
                }
                pre.push(sum);
            }
            self.entries_used += ny + 1;
            let ans = pre[b1] - pre[b0];
            self.v_pre.insert(a, pre);
            return Ok(ans);
        }
        let mut sum = 0u128;
        for b in b0..b1 {
            budget.take_step()?;
            if self.v_cross(a, b) {
                sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
            }
        }
        Ok(sum)
    }

    fn h_sum(
        &mut self,
        b: usize,
        a0: usize,
        a1: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if a0 >= a1 {
            return Ok(0);
        }
        if let Some(pre) = self.h_pre.get(&b) {
            return Ok(pre[a1] - pre[a0]);
        }
        let nx = self.gx.len() - 1;
        let span = a1 - a0;
        let work = self.h_work.entry(b).or_insert(0);
        *work = work.saturating_add(span);
        if *work >= nx && self.entries_used.saturating_add(nx + 1) <= MOST_PREFIX_ENTRIES {
            budget.take_steps(nx + 1)?;
            let mut pre = Vec::with_capacity(nx + 1);
            let mut sum = 0u128;
            pre.push(0);
            for a in 0..nx {
                if (self.cell)(a, b - 1) && (self.cell)(a, b) {
                    sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
                }
                pre.push(sum);
            }
            self.entries_used += nx + 1;
            let ans = pre[a1] - pre[a0];
            self.h_pre.insert(b, pre);
            return Ok(ans);
        }
        let mut sum = 0u128;
        for a in a0..a1 {
            budget.take_step()?;
            if self.h_cross(a, b) {
                sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
            }
        }
        Ok(sum)
    }
}

/// All four concave corner families on the coarse edge grid, each sorted
/// strictly ascending by `(a, b)`.
struct ConcaveCorners {
    nw_out: Vec<Concave>,
    se_out: Vec<Concave>,
    sw_out: Vec<Concave>,
    ne_out: Vec<Concave>,
}

/// Visits every occupied coarse cell `(a, b)` in strict lexicographical
/// `(a, b)` order using `divided_blocks`, jumping across fine subdivisions
/// inside each coarse row in `O(K_a (log ny + log col))` and switching to a
/// linear column scan when a column becomes dense.
fn for_each_occupied_coarse_cell<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
    mut visit: impl FnMut(usize, usize),
) -> Result<(), Raised> {
    if divided_blocks.is_empty() {
        return Ok(());
    }
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let log_y = binary_search_steps(ny);
    let log_c = binary_search_steps(divided_blocks.len());
    let binary_col_steps = nx.saturating_mul(2 * log_c);
    let use_binary_col = divided_blocks.len() > binary_col_steps;
    if use_binary_col {
        budget.take_steps(binary_col_steps)?;
    } else {
        budget.take_steps(nx.saturating_add(divided_blocks.len()))?;
    }

    let mut pos = 0usize;
    for (a, &(ix, _)) in gx.iter().enumerate().take(nx) {
        if use_binary_col {
            pos += divided_blocks[pos..].partition_point(|&(i, _, _, _)| i < ix);
        } else {
            while pos < divided_blocks.len() && divided_blocks[pos].0 < ix {
                pos += 1;
            }
        }
        if pos >= divided_blocks.len() || divided_blocks[pos].0 != ix {
            continue;
        }
        let end = if use_binary_col {
            pos + divided_blocks[pos..].partition_point(|&(i, _, _, _)| i == ix)
        } else {
            let mut end = pos;
            while end < divided_blocks.len() && divided_blocks[end].0 == ix {
                end += 1;
            }
            end
        };
        let col = &divided_blocks[pos..end];
        pos = end;

        let log_col = binary_search_steps(col.len());
        let step_cost = log_y.saturating_add(log_col);
        let mut b = 0usize;
        let mut cpos = 0usize;
        let mut spent = 0usize;
        while cpos < col.len() && b < ny {
            if spent.saturating_mul(4) >= ny - b {
                budget.take_steps(ny - b)?;
                for bb in b..ny {
                    if cell(a, bb) {
                        visit(a, bb);
                    }
                }
                break;
            }
            budget.take_steps(step_cost)?;
            spent = spent.saturating_add(step_cost);
            let j = col[cpos].1;
            if j >= gy[ny].0 {
                break;
            }
            let off = gy[b..ny].partition_point(|item| item.0 <= j);
            if off == 0 {
                cpos += col[cpos..].partition_point(|&(_, jj, _, _)| jj < gy[b].0);
                continue;
            }
            let found_b = b + off - 1;
            if cell(a, found_b) {
                visit(a, found_b);
            }
            b = found_b + 1;
            if b >= ny {
                break;
            }
            let next_j = gy[b].0;
            cpos += col[cpos..].partition_point(|&(_, jj, _, _)| jj < next_j);
        }
    }
    Ok(())
}

/// Discovers all four concave corner families (`nw_out`, `se_out`, `sw_out`,
/// `ne_out`) on the coarse edge grid, each sorted strictly ascending by `(a, b)`.
/// Uses a dense `(nx - 1) * (ny - 1)` vertex scan when the coarse grid is
/// smaller than `divided_blocks`, and otherwise visits only occupied coarse
/// cells via `divided_blocks` so sparse nets never pay `O(nx * ny)` steps.
fn collect_concave_corners<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
) -> Result<ConcaveCorners, Raised> {
    let mut nw_out = Vec::new();
    let mut se_out = Vec::new();
    let mut sw_out = Vec::new();
    let mut ne_out = Vec::new();
    if divided_blocks.is_empty() {
        return Ok(ConcaveCorners {
            nw_out,
            se_out,
            sw_out,
            ne_out,
        });
    }
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let dense_steps = (nx - 1).saturating_mul(ny - 1);
    if dense_steps <= divided_blocks.len() {
        budget.take_steps(dense_steps)?;
        for (a, &(ix, x_rep)) in gx.iter().enumerate().take(nx).skip(1) {
            let x = x_rep as i64;
            for (b, &(iy, y_rep)) in gy.iter().enumerate().take(ny).skip(1) {
                let sw = cell(a - 1, b - 1);
                let se = cell(a, b - 1);
                let nw = cell(a - 1, b);
                let ne = cell(a, b);
                let c = Concave {
                    a,
                    b,
                    ix,
                    iy,
                    x,
                    y: y_rep as i64,
                    h_end: usize::MAX,
                    v_end: usize::MAX,
                };
                if !nw && sw && se && ne {
                    nw_out.push(c);
                } else if !se && sw && nw && ne {
                    se_out.push(c);
                } else if !sw && se && nw && ne {
                    sw_out.push(c);
                } else if !ne && sw && se && nw {
                    ne_out.push(c);
                }
            }
        }
        return Ok(ConcaveCorners {
            nw_out,
            se_out,
            sw_out,
            ne_out,
        });
    }

    // Sparse path: every concave corner has a unique diagonally-opposite
    // occupied coarse cell `(a, b)`, so visiting every occupied `(a, b)` in
    // lexicographical order produces the exact same four `(a, b)`-sorted lists.
    for_each_occupied_coarse_cell(gx, gy, divided_blocks, cell, budget, |a, b| {
        // NW-out at `(a, b + 1)`: `cell(a, b)` is its SE cell.
        if a > 0 && b + 1 < ny && !cell(a - 1, b + 1) && cell(a - 1, b) && cell(a, b + 1) {
            nw_out.push(Concave {
                a,
                b: b + 1,
                ix: gx[a].0,
                iy: gy[b + 1].0,
                x: gx[a].1 as i64,
                y: gy[b + 1].1 as i64,
                h_end: usize::MAX,
                v_end: usize::MAX,
            });
        }
        // SE-out at `(a + 1, b)`: `cell(a, b)` is its NW cell.
        if a + 1 < nx && b > 0 && !cell(a + 1, b - 1) && cell(a, b - 1) && cell(a + 1, b) {
            se_out.push(Concave {
                a: a + 1,
                b,
                ix: gx[a + 1].0,
                iy: gy[b].0,
                x: gx[a + 1].1 as i64,
                y: gy[b].1 as i64,
                h_end: usize::MAX,
                v_end: usize::MAX,
            });
        }
        // SW-out at `(a, b)`: `cell(a, b)` is its NE cell.
        if a > 0 && b > 0 && !cell(a - 1, b - 1) && cell(a, b - 1) && cell(a - 1, b) {
            sw_out.push(Concave {
                a,
                b,
                ix: gx[a].0,
                iy: gy[b].0,
                x: gx[a].1 as i64,
                y: gy[b].1 as i64,
                h_end: usize::MAX,
                v_end: usize::MAX,
            });
        }
        // NE-out at `(a + 1, b + 1)`: `cell(a, b)` is its SW cell.
        if a + 1 < nx && b + 1 < ny && !cell(a + 1, b + 1) && cell(a + 1, b) && cell(a, b + 1) {
            ne_out.push(Concave {
                a: a + 1,
                b: b + 1,
                ix: gx[a + 1].0,
                iy: gy[b + 1].0,
                x: gx[a + 1].1 as i64,
                y: gy[b + 1].1 as i64,
                h_end: usize::MAX,
                v_end: usize::MAX,
            });
        }
    })?;
    Ok(ConcaveCorners {
        nw_out,
        se_out,
        sw_out,
        ne_out,
    })
}

#[derive(Clone, Copy)]
struct Trap {
    a0: usize,
    a1: usize,
    b0: usize,
    b1: usize,
}

#[derive(Clone, Copy)]
struct Portal {
    upper: usize,
    lower: usize,
    a0: usize,
    a1: usize,
    b: usize,
}

#[derive(Clone, Copy)]
struct DirPortal {
    a0: usize,
    a1: usize,
    b: usize,
    next: usize,
}

struct PortalHull {
    /// Upper-right convex hull of `(L_i, y_i)` (strictly increasing `L` and
    /// distance from the corridor's entry edge), maximizing `(L - x_p) / |y - y_p|`.
    left_hull: Vec<(i128, i128)>,
    /// Lower-left convex hull of `(R_i, y_i)` (strictly increasing `R` and
    /// distance from the corridor's entry edge), minimizing `(R - x_p) / |y - y_p|`.
    right_hull: Vec<(i128, i128)>,
}

fn build_left_hull(pts: impl Iterator<Item = (i128, i128)>) -> Vec<(i128, i128)> {
    let mut left_hull: Vec<(i128, i128)> = Vec::new();
    for (l, y) in pts {
        if let Some(&(prev_l, _)) = left_hull.last()
            && l <= prev_l
        {
            continue;
        }
        while left_hull.len() >= 2 {
            let (la, ya) = left_hull[left_hull.len() - 2];
            let (lb, yb) = left_hull[left_hull.len() - 1];
            let lhs = mul_u65_u65(lb.abs_diff(la), y.abs_diff(yb));
            let rhs = mul_u65_u65(l.abs_diff(lb), yb.abs_diff(ya));
            if lhs <= rhs {
                left_hull.pop();
            } else {
                break;
            }
        }
        left_hull.push((l, y));
    }
    left_hull
}

fn build_right_hull(pts_rev: impl Iterator<Item = (i128, i128)>) -> Vec<(i128, i128)> {
    let mut right_filtered: Vec<(i128, i128)> = Vec::new();
    for (r, y) in pts_rev {
        if let Some(&(next_r, _)) = right_filtered.last()
            && r >= next_r
        {
            continue;
        }
        right_filtered.push((r, y));
    }
    right_filtered.reverse();
    let mut right_hull: Vec<(i128, i128)> = Vec::new();
    for (r, y) in right_filtered {
        while right_hull.len() >= 2 {
            let (ra, ya) = right_hull[right_hull.len() - 2];
            let (rb, yb) = right_hull[right_hull.len() - 1];
            let lhs = mul_u65_u65(rb.abs_diff(ra), y.abs_diff(yb));
            let rhs = mul_u65_u65(r.abs_diff(rb), yb.abs_diff(ya));
            if lhs >= rhs {
                right_hull.pop();
            } else {
                break;
            }
        }
        right_hull.push((r, y));
    }
    right_hull
}

fn build_portal_hull(rows: &[CorridorRow]) -> PortalHull {
    PortalHull {
        left_hull: build_left_hull(rows.iter().map(|r| (r.l, r.y))),
        right_hull: build_right_hull(rows.iter().rev().map(|r| (r.r, r.y))),
    }
}

/// Exact comparison of two signed/unsigned products `a * b` vs `c * d` where
/// `|a|, |c|, b, d <= 2^64`, with zero overflow.
fn cmp_signed_prod(a: i128, b: u128, c: i128, d: u128) -> Ordering {
    match (a < 0, c < 0) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => mul_u65_u65(a.unsigned_abs(), b).cmp(&mul_u65_u65(c.unsigned_abs(), d)),
        (true, true) => mul_u65_u65(c.unsigned_abs(), d).cmp(&mul_u65_u65(a.unsigned_abs(), b)),
    }
}

/// Exact linear lower bound `L(D) = (c_num - dx * D) / dt` (`dt > 0`) on source
/// coordinate `x_p` (or `-x_p` for right targets) as a function of positive
/// distance `D = |y_ref - y_p| > 0` before a corridor subtree's reference row.
/// A target clears all earlier corridor walls in its scope iff `x_p > L(D)`.
#[derive(Clone, Copy)]
struct ShadowLine {
    dx: i128,
    dt: u128,
    c_num: S384,
}

fn cmp_shadow_line_at(a: &ShadowLine, b: &ShadowLine, d: u128) -> Ordering {
    let val_a = a
        .c_num
        .sub(S384::from_i128(a.dx).mul_u384(U384::from_u128(d)));
    let val_b = b
        .c_num
        .sub(S384::from_i128(b.dx).mul_u384(U384::from_u128(d)));
    val_a
        .mul_u384(U384::from_u128(b.dt))
        .cmp(&val_b.mul_u384(U384::from_u128(a.dt)))
}

/// Exact lower envelope of `ShadowLine`s over `D > 0` (`y_ref.abs_diff(y_p)`).
/// Tests in `O(log |lines|)` exact steps whether any covered target clears every
/// earlier portal wall in the envelope's scope.
struct ShadowEnvelope {
    y_ref: i128,
    lines: Vec<ShadowLine>,
}

impl ShadowEnvelope {
    fn empty(y_ref: i128) -> Self {
        Self {
            y_ref,
            lines: Vec::new(),
        }
    }

    fn build(
        y_ref: i128,
        mut lines: Vec<ShadowLine>,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        if lines.is_empty() {
            return Ok(Self::empty(y_ref));
        }
        sort_budgeted_by(
            &mut lines,
            |a, b| {
                cmp_signed_prod(a.dx, b.dt, b.dx, a.dt).then_with(|| {
                    a.c_num
                        .mul_u384(U384::from_u128(b.dt))
                        .cmp(&b.c_num.mul_u384(U384::from_u128(a.dt)))
                })
            },
            || budget.take_step(),
        )?;
        budget.take_steps(lines.len().saturating_mul(2))?;
        let mut env: Vec<ShadowLine> = Vec::with_capacity(lines.len());
        for line in lines {
            if let Some(&last) = env.last()
                && cmp_signed_prod(last.dx, line.dt, line.dx, last.dt) == Ordering::Equal
            {
                continue;
            }
            loop {
                let n = env.len();
                if n == 0 {
                    break;
                }
                let b = env[n - 1];
                let num_bl = line
                    .c_num
                    .mul_u384(U384::from_u128(b.dt))
                    .sub(b.c_num.mul_u384(U384::from_u128(line.dt)));
                if num_bl <= S384::ZERO {
                    env.pop();
                    continue;
                }
                if n < 2 {
                    break;
                }
                let a = env[n - 2];
                let num_ab = b
                    .c_num
                    .mul_u384(U384::from_u128(a.dt))
                    .sub(a.c_num.mul_u384(U384::from_u128(b.dt)));
                let den_ab = S384::from_i128(b.dx)
                    .mul_u384(U384::from_u128(a.dt))
                    .sub(S384::from_i128(a.dx).mul_u384(U384::from_u128(b.dt)));
                let den_bl = S384::from_i128(line.dx)
                    .mul_u384(U384::from_u128(b.dt))
                    .sub(S384::from_i128(b.dx).mul_u384(U384::from_u128(line.dt)));
                if num_bl.mul(den_ab) <= num_ab.mul(den_bl) {
                    env.pop();
                } else {
                    break;
                }
            }
            env.push(line);
        }
        Ok(Self { y_ref, lines: env })
    }

    fn any_clears(
        &self,
        x_p: i128,
        y_p: i128,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if self.lines.is_empty() {
            return Ok(false);
        }
        let d = self.y_ref.abs_diff(y_p);
        budget.take_steps(binary_search_steps(self.lines.len()))?;
        let mut lo = 0usize;
        let mut hi = self.lines.len() - 1;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if cmp_shadow_line_at(&self.lines[mid + 1], &self.lines[mid], d) == Ordering::Less {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let best = self.lines[lo];
        let lhs = S384::from_i128(x_p).mul_u384(U384::from_u128(best.dt));
        let rhs = best
            .c_num
            .sub(S384::from_i128(best.dx).mul_u384(U384::from_u128(d)));
        Ok(lhs > rhs)
    }
}

/// Appends `(t, w)` (strictly increasing `t`) to the upper convex hull of
/// earlier portal walls (strictly decreasing edge slopes).
fn push_upper_hull(hull: &mut Vec<(u128, i128)>, t: u128, w: i128) {
    while hull.len() >= 2 {
        let (t1, w1) = hull[hull.len() - 2];
        let (t2, w2) = hull[hull.len() - 1];
        if cmp_signed_prod(w2 - w1, t - t2, w - w2, t2 - t1) != Ordering::Greater {
            hull.pop();
        } else {
            break;
        }
    }
    hull.push((t, w));
}

/// Finds `(t_j, w_j)` on the non-empty upper convex hull `hull` (`t_j < t`)
/// minimizing the slope `(x - w_j) / (t - t_j)` in `O(log |hull|)` steps.
fn min_tangent_on_upper_hull(
    hull: &[(u128, i128)],
    t: u128,
    x: i128,
    budget: &mut DiagonalBudget,
) -> Result<(u128, i128), Raised> {
    budget.take_steps(binary_search_steps(hull.len()))?;
    let mut lo = 0usize;
    let mut hi = hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (t0, w0) = hull[mid];
        let (t1, w1) = hull[mid + 1];
        if cmp_signed_prod(x - w1, t - t0, x - w0, t - t1) == Ordering::Less {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(hull[lo])
}

struct CorridorRow {
    tid: usize,
    l: i128,
    r: i128,
    y: i128,
    max_target_a: usize,
    left_target: Option<(i128, i128)>,
    right_target: Option<(i128, i128)>,
}

struct CorridorNode {
    start: usize,
    end: usize,
    left: usize,
    right: usize,
    hull: PortalHull,
    max_target_a: usize,
    first_left: Option<(i128, i128)>,
    first_right: Option<(i128, i128)>,
    left_target_hull: Vec<(i128, i128)>,
    right_target_hull: Vec<(i128, i128)>,
    /// Lower envelope of shadow bounds for rows `[start + 1 .. end)` against
    /// portals in `[start .. k)`, used when `offset` starts inside `node`'s
    /// left sibling (or `node` is a left child / root).
    own_left_shadow: ShadowEnvelope,
    own_right_shadow: ShadowEnvelope,
    /// Lower envelope of shadow bounds for right-child rows `[start .. end)`
    /// against portals in `[parent.start .. k)`, used whenever traversal passed
    /// through all of `parent.left` (`from_left_sibling == true`).
    parent_left_shadow: ShadowEnvelope,
    parent_right_shadow: ShadowEnvelope,
}

/// Segment tree of portal, target, and exact shadow-tangent envelopes over a
/// heavy path of out-degree-1 trapezoids. Because every right child also carries
/// its shadow envelope against its full parent prefix, an internal node with
/// zero visible targets can descend into at most one child, keeping traversal
/// polylogarithmic in `len` per source even under arbitrary shadowed blockers.
struct CorridorTree {
    dest: usize,
    chain_nodes: Vec<usize>,
    nodes: Vec<CorridorNode>,
}

impl CorridorTree {
    fn build(
        rows: &[CorridorRow],
        dest: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(rows.len()).saturating_mul(8))?;
        let chain_nodes = rows.iter().map(|r| r.tid).collect();
        let mut nodes = Vec::with_capacity(rows.len().saturating_mul(2));
        Self::build_node(
            rows,
            0,
            rows.len(),
            &mut nodes,
            ShadowEnvelope::empty(rows[0].y),
            ShadowEnvelope::empty(rows[0].y),
            budget,
        )?;
        Ok(Self {
            dest,
            chain_nodes,
            nodes,
        })
    }

    fn build_node(
        rows: &[CorridorRow],
        start: usize,
        end: usize,
        nodes: &mut Vec<CorridorNode>,
        parent_left_shadow: ShadowEnvelope,
        parent_right_shadow: ShadowEnvelope,
        budget: &mut DiagonalBudget,
    ) -> Result<usize, Raised> {
        let idx = nodes.len();
        let slice = &rows[start..end];
        let hull = build_portal_hull(slice);
        let max_target_a = slice.iter().map(|r| r.max_target_a).max().unwrap_or(0);
        let left_target_hull = build_left_hull(slice.iter().filter_map(|r| r.left_target));
        let right_target_hull = build_right_hull(slice.iter().rev().filter_map(|r| r.right_target));
        let y_ref = slice[0].y;
        let rel_mid = (end - start) / 2;

        let any_later_left = slice.len() > 1 && slice[1..].iter().any(|r| r.left_target.is_some());
        let any_later_right =
            slice.len() > 1 && slice[1..].iter().any(|r| r.right_target.is_some());
        let mut own_left_lines: Vec<ShadowLine> = Vec::new();
        let mut own_right_lines: Vec<ShadowLine> = Vec::new();
        let mut right_parent_left_lines: Vec<ShadowLine> = Vec::new();
        let mut right_parent_right_lines: Vec<ShadowLine> = Vec::new();

        if any_later_left || any_later_right {
            budget.take_steps(slice.len().saturating_mul(4))?;
            let mut left_wall_hull: Vec<(u128, i128)> = Vec::new();
            let mut right_wall_hull: Vec<(u128, i128)> = Vec::new();
            for (k, row) in slice.iter().enumerate() {
                let t_k = row.y.abs_diff(y_ref);
                if k > 0 {
                    if any_later_left && let Some((x_t, _)) = row.left_target {
                        let (t_j, l_j) =
                            min_tangent_on_upper_hull(&left_wall_hull, t_k, x_t, budget)?;
                        let dx = x_t - l_j;
                        // Left targets require `x_p < x_t`; if `l_j >= x_t` then
                        // `ray(l_j) > ray(x_t)` for every `x_p < x_t`, permanently
                        // shadowing this target for all sources at or before `start`.
                        if dx > 0 {
                            let dt = t_k - t_j;
                            let c_num = S384::from_i128(l_j)
                                .mul_u384(U384::from_u128(t_k))
                                .sub(S384::from_i128(x_t).mul_u384(U384::from_u128(t_j)));
                            let line = ShadowLine { dx, dt, c_num };
                            own_left_lines.push(line);
                            if k >= rel_mid {
                                right_parent_left_lines.push(line);
                            }
                        }
                    }
                    if any_later_right && let Some((x_t, _)) = row.right_target {
                        let nx_t = -x_t;
                        let (t_j, nr_j) =
                            min_tangent_on_upper_hull(&right_wall_hull, t_k, nx_t, budget)?;
                        let dx = nx_t - nr_j;
                        let dt = t_k - t_j;
                        let c_num = S384::from_i128(nr_j)
                            .mul_u384(U384::from_u128(t_k))
                            .sub(S384::from_i128(nx_t).mul_u384(U384::from_u128(t_j)));
                        let line = ShadowLine { dx, dt, c_num };
                        own_right_lines.push(line);
                        if k >= rel_mid {
                            right_parent_right_lines.push(line);
                        }
                    }
                }
                if any_later_left {
                    push_upper_hull(&mut left_wall_hull, t_k, row.l);
                }
                if any_later_right {
                    push_upper_hull(&mut right_wall_hull, t_k, -row.r);
                }
            }
        }

        let own_left_shadow = ShadowEnvelope::build(y_ref, own_left_lines, budget)?;
        let own_right_shadow = ShadowEnvelope::build(y_ref, own_right_lines, budget)?;
        let right_parent_left_shadow = if end - start > 1 {
            ShadowEnvelope::build(y_ref, right_parent_left_lines, budget)?
        } else {
            ShadowEnvelope::empty(y_ref)
        };
        let right_parent_right_shadow = if end - start > 1 {
            ShadowEnvelope::build(y_ref, right_parent_right_lines, budget)?
        } else {
            ShadowEnvelope::empty(y_ref)
        };

        nodes.push(CorridorNode {
            start,
            end,
            left: usize::MAX,
            right: usize::MAX,
            hull,
            max_target_a,
            first_left: slice[0].left_target,
            first_right: slice[0].right_target,
            left_target_hull,
            right_target_hull,
            own_left_shadow,
            own_right_shadow,
            parent_left_shadow,
            parent_right_shadow,
        });
        if end - start > 1 {
            let mid = start + rel_mid;
            let left = Self::build_node(
                rows,
                start,
                mid,
                nodes,
                ShadowEnvelope::empty(y_ref),
                ShadowEnvelope::empty(y_ref),
                budget,
            )?;
            let right = Self::build_node(
                rows,
                mid,
                end,
                nodes,
                right_parent_left_shadow,
                right_parent_right_shadow,
                budget,
            )?;
            nodes[idx].left = left;
            nodes[idx].right = right;
        }
        Ok(idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn traverse_suffix(
        &self,
        node_idx: usize,
        offset: usize,
        pa: usize,
        x_p: i128,
        y_p: i128,
        min_ray: Ray,
        max_ray: Option<Ray>,
        from_left_sibling: bool,
        targets: &[Vec<(usize, usize)>],
        active_out: &[Vec<DirPortal>],
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        budget: &mut DiagonalBudget,
        visit_target: &mut impl FnMut(usize, &mut DiagonalBudget) -> Result<(), Raised>,
    ) -> Result<Option<(Ray, Option<Ray>)>, Raised> {
        budget.take_step()?;
        let node = &self.nodes[node_idx];
        if offset <= node.start {
            let maybe_target = if pa < node.max_target_a {
                let hit_left_hull = if let Some(cand) =
                    left_hull_max_ray(&node.left_target_hull, x_p, y_p, budget)?
                {
                    cmp_ray(cand, min_ray) == Ordering::Greater
                } else {
                    false
                };
                let hit_left = if !hit_left_hull {
                    false
                } else if from_left_sibling {
                    node.parent_left_shadow.any_clears(x_p, y_p, budget)?
                } else {
                    let first_ok = node.first_left.is_some_and(|(x_t, y_t)| {
                        x_t > x_p
                            && cmp_ray((x_t.abs_diff(x_p), y_t.abs_diff(y_p)), min_ray)
                                == Ordering::Greater
                    });
                    first_ok || node.own_left_shadow.any_clears(x_p, y_p, budget)?
                };
                if hit_left {
                    true
                } else {
                    let hit_right_hull = if node.right_target_hull.is_empty() {
                        false
                    } else if let Some(mr) = max_ray {
                        if node.right_target_hull[0].0 <= x_p {
                            true
                        } else {
                            let cand =
                                right_hull_min_ray(&node.right_target_hull, x_p, y_p, budget)?;
                            cmp_ray(cand, mr) == Ordering::Less
                        }
                    } else {
                        true
                    };
                    if !hit_right_hull {
                        false
                    } else if from_left_sibling {
                        node.parent_right_shadow.any_clears(-x_p, y_p, budget)?
                    } else {
                        let first_ok = node.first_right.is_some_and(|(x_t, y_t)| {
                            x_t <= x_p
                                || match max_ray {
                                    None => true,
                                    Some(mr) => {
                                        cmp_ray((x_t.abs_diff(x_p), y_t.abs_diff(y_p)), mr)
                                            == Ordering::Less
                                    }
                                }
                        });
                        first_ok || node.own_right_shadow.any_clears(-x_p, y_p, budget)?
                    }
                }
            } else {
                false
            };
            if !maybe_target {
                return narrow_hull_wedge(&node.hull, x_p, y_p, min_ray, max_ray, budget);
            }
            if node.end - node.start == 1 {
                let tid = self.chain_nodes[node.start];
                let e = active_out[tid][0];
                let dy = gy[e.b].1.abs_diff(y_p);
                visit_row_targets(
                    &targets[tid],
                    x_p,
                    dy,
                    min_ray,
                    max_ray,
                    gx,
                    budget,
                    visit_target,
                )?;
                return Ok(narrow_single_portal(
                    gx[e.a0].1, gx[e.a1].1, x_p, dy, min_ray, max_ray,
                ));
            }
            let Some((lmin, lmax)) = self.traverse_suffix(
                node.left,
                offset,
                pa,
                x_p,
                y_p,
                min_ray,
                max_ray,
                false,
                targets,
                active_out,
                gx,
                gy,
                budget,
                visit_target,
            )?
            else {
                return Ok(None);
            };
            return self.traverse_suffix(
                node.right,
                offset,
                pa,
                x_p,
                y_p,
                lmin,
                lmax,
                true,
                targets,
                active_out,
                gx,
                gy,
                budget,
                visit_target,
            );
        }
        let mid = node.start + (node.end - node.start) / 2;
        if offset >= mid {
            return self.traverse_suffix(
                node.right,
                offset,
                pa,
                x_p,
                y_p,
                min_ray,
                max_ray,
                false,
                targets,
                active_out,
                gx,
                gy,
                budget,
                visit_target,
            );
        }
        let Some((lmin, lmax)) = self.traverse_suffix(
            node.left,
            offset,
            pa,
            x_p,
            y_p,
            min_ray,
            max_ray,
            false,
            targets,
            active_out,
            gx,
            gy,
            budget,
            visit_target,
        )?
        else {
            return Ok(None);
        };
        self.traverse_suffix(
            node.right,
            mid,
            pa,
            x_p,
            y_p,
            lmin,
            lmax,
            false,
            targets,
            active_out,
            gx,
            gy,
            budget,
            visit_target,
        )
    }
}

struct DirectionIndex {
    sources: Vec<(usize, usize, usize, usize)>,
    targets: Vec<Vec<(usize, usize)>>,
    active_out: Vec<Vec<DirPortal>>,
    max_target_a: Vec<usize>,
    corridors: Vec<CorridorTree>,
    corridor_ref: Vec<Option<(usize, usize)>>,
}

/// Horizontal trapezoidal decomposition of the coarse-grid union: maximal
/// horizontal runs merged across identical consecutive rows, plus the planar
/// DAG of horizontal portals between vertically adjacent trapezoids.
struct TrapezoidMap {
    traps: Vec<Trap>,
    portals: Vec<Portal>,
    by_b0: HashMap<usize, Vec<usize>>,
    by_b1: HashMap<usize, Vec<usize>>,
}

impl TrapezoidMap {
    fn build<F: Fn(usize, usize) -> bool>(
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        divided_blocks: &[(usize, usize, usize, usize)],
        cell: &F,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        let (nx, ny) = (gx.len() - 1, gy.len() - 1);
        let mut row_runs: Vec<(usize, usize, usize)> = Vec::new();
        let dense_cells = nx.saturating_mul(ny);
        if dense_cells <= divided_blocks.len() {
            budget.take_steps(dense_cells)?;
            for b in 0..ny {
                let mut a = 0usize;
                while a < nx {
                    if !cell(a, b) {
                        a += 1;
                        continue;
                    }
                    let a0 = a;
                    a += 1;
                    while a < nx && cell(a, b) {
                        a += 1;
                    }
                    row_runs.push((b, a0, a));
                }
            }
        } else {
            let mut open_start: HashMap<usize, usize> = HashMap::new();
            for_each_occupied_coarse_cell(gx, gy, divided_blocks, cell, budget, |a, b| {
                if a == 0 || !cell(a - 1, b) {
                    open_start.insert(b, a);
                }
                if a + 1 == nx || !cell(a + 1, b) {
                    let a0 = open_start.remove(&b).expect("open horizontal run");
                    row_runs.push((b, a0, a + 1));
                }
            })?;
            sort_budgeted_by(&mut row_runs, Ord::cmp, || budget.take_step())?;
        }

        budget.take_steps(row_runs.len().saturating_mul(5))?;
        let mut traps: Vec<Trap> = Vec::new();
        let mut portals: Vec<Portal> = Vec::new();
        let mut by_b0: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut by_b1: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut prev_row: Vec<usize> = Vec::new();
        let mut prev_b: Option<usize> = None;

        let mut i = 0usize;
        while i < row_runs.len() {
            let b = row_runs[i].0;
            let row_start = i;
            while i < row_runs.len() && row_runs[i].0 == b {
                i += 1;
            }
            let cur_runs = &row_runs[row_start..i];
            if let Some(pb) = prev_b
                && b != pb + 1
            {
                by_b1.entry(pb + 1).or_default().extend(&prev_row);
                prev_row.clear();
            }

            let mut merged = vec![false; prev_row.len()];
            let mut cur_row: Vec<usize> = Vec::with_capacity(cur_runs.len());
            let mut p = 0usize;
            for &(_, a0, a1) in cur_runs {
                while p < prev_row.len() && traps[prev_row[p]].a1 <= a0 {
                    p += 1;
                }
                if p < prev_row.len() && traps[prev_row[p]].a0 == a0 && traps[prev_row[p]].a1 == a1
                {
                    let tid = prev_row[p];
                    traps[tid].b1 = b + 1;
                    merged[p] = true;
                    cur_row.push(tid);
                    p += 1;
                    continue;
                }
                let tid = traps.len();
                traps.push(Trap {
                    a0,
                    a1,
                    b0: b,
                    b1: b + 1,
                });
                by_b0.entry(b).or_default().push(tid);
                cur_row.push(tid);
                while p < prev_row.len() && traps[prev_row[p]].a0 < a1 {
                    let lower = prev_row[p];
                    let ol = a0.max(traps[lower].a0);
                    let or = a1.min(traps[lower].a1);
                    if ol < or {
                        portals.push(Portal {
                            upper: tid,
                            lower,
                            a0: ol,
                            a1: or,
                            b,
                        });
                    }
                    if traps[lower].a1 <= a1 {
                        p += 1;
                    } else {
                        break;
                    }
                }
            }
            if !prev_row.is_empty() {
                let ended = by_b1.entry(b).or_default();
                for (&tid, &was_merged) in prev_row.iter().zip(&merged) {
                    if !was_merged {
                        ended.push(tid);
                    }
                }
            }
            prev_row = cur_row;
            prev_b = Some(b);
        }
        if let Some(pb) = prev_b {
            by_b1.entry(pb + 1).or_default().extend(&prev_row);
        }
        Ok(Self {
            traps,
            portals,
            by_b0,
            by_b1,
        })
    }

    fn find_on_edge(
        &self,
        map: &HashMap<usize, Vec<usize>>,
        a: usize,
        b: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<usize, Raised> {
        let list = &map[&b];
        budget.take_steps(binary_search_steps(list.len()))?;
        let idx = list.partition_point(|&tid| self.traps[tid].a0 < a) - 1;
        Ok(list[idx])
    }

    fn index_direction(
        &self,
        left: &[Concave],
        right: &[Concave],
        rising: bool,
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        budget: &mut DiagonalBudget,
    ) -> Result<DirectionIndex, Raised> {
        let n = self.traps.len();
        budget.take_steps(
            n.saturating_mul(4)
                .saturating_add(self.portals.len().saturating_mul(2))
                .saturating_add(left.len())
                .saturating_add(right.len()),
        )?;

        let mut targets: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        let target_map = if rising { &self.by_b1 } else { &self.by_b0 };
        for (ri, q) in right.iter().enumerate() {
            let tid = self.find_on_edge(target_map, q.a, q.b, budget)?;
            targets[tid].push((q.a, ri));
        }

        let mut raw_out: Vec<Vec<DirPortal>> = vec![Vec::new(); n];
        for &p in &self.portals {
            if rising {
                raw_out[p.lower].push(DirPortal {
                    a0: p.a0,
                    a1: p.a1,
                    b: p.b,
                    next: p.upper,
                });
            } else {
                raw_out[p.upper].push(DirPortal {
                    a0: p.a0,
                    a1: p.a1,
                    b: p.b,
                    next: p.lower,
                });
            }
        }

        // `lower < upper` always holds in `traps`, so `0..n` is a valid
        // bottom-up topological order for falling and `(0..n).rev()` for rising.
        // Because every diagonal ray moves strictly right (`x_q > x_* > gx[e.a0]`),
        // a portal `e` can reach a target only when `e.a0 < max_target_a[e.next]`.
        let mut has_target = vec![false; n];
        let mut max_target_a = vec![0usize; n];
        let mut active_out: Vec<Vec<DirPortal>> = vec![Vec::new(); n];
        for step in 0..n {
            let tid = if rising { n - 1 - step } else { step };
            if let Some(&(last_a, _)) = targets[tid].last() {
                has_target[tid] = true;
                max_target_a[tid] = last_a;
            }
            let mut kept = Vec::new();
            for &e in &raw_out[tid] {
                if has_target[e.next] && e.a0 < max_target_a[e.next] {
                    has_target[tid] = true;
                    max_target_a[tid] = max_target_a[tid].max(max_target_a[e.next]);
                    kept.push(e);
                }
            }
            active_out[tid] = kept;
        }

        let mut sources: Vec<(usize, usize, usize, usize)> = Vec::new();
        let source_map = if rising { &self.by_b0 } else { &self.by_b1 };
        for (li, p) in left.iter().enumerate() {
            let tid = self.find_on_edge(source_map, p.a, p.b, budget)?;
            if has_target[tid] && p.a < max_target_a[tid] {
                sources.push((tid, p.a, p.b, li));
            }
        }

        // Heavy-light decomposition of the out-degree-1 forest: every node with
        // `active_out[u].len() == 1` lies on a unique heavy path compressed into
        // a target-aware `CorridorTree`. Any root-to-branch path crosses at most
        // `floor(log2(n))` light transitions between corridors.
        budget.take_steps(n.saturating_mul(2).saturating_add(right.len()))?;
        let mut sub_size = vec![1usize; n];
        let mut heavy_child = vec![usize::MAX; n];
        for step in 0..n {
            let u = if rising { step } else { n - 1 - step };
            if active_out[u].len() != 1 {
                continue;
            }
            let p = active_out[u][0].next;
            if active_out[p].len() == 1 {
                sub_size[p] += sub_size[u];
                if heavy_child[p] == usize::MAX || sub_size[u] > sub_size[heavy_child[p]] {
                    heavy_child[p] = u;
                }
            }
        }
        let mut corridors: Vec<CorridorTree> = Vec::new();
        let mut corridor_ref: Vec<Option<(usize, usize)>> = vec![None; n];
        let mut chain_rows: Vec<CorridorRow> = Vec::new();
        for start in 0..n {
            if active_out[start].len() != 1 || heavy_child[start] != usize::MAX {
                continue;
            }
            chain_rows.clear();
            let mut cur = start;
            let dest = loop {
                let e = active_out[cur][0];
                let y = gy[e.b].1;
                let tgts = &targets[cur];
                let row_max_a = tgts.last().map_or(0, |&(qa, _)| qa);
                let mut left_target = None;
                let mut right_target = None;
                for &(qa, _) in tgts {
                    if qa < e.a0 {
                        left_target = Some((gx[qa].1, y));
                    } else {
                        debug_assert!(qa >= e.a1);
                        if right_target.is_none() {
                            right_target = Some((gx[qa].1, y));
                        }
                    }
                }
                chain_rows.push(CorridorRow {
                    tid: cur,
                    l: gx[e.a0].1,
                    r: gx[e.a1].1,
                    y,
                    max_target_a: row_max_a,
                    left_target,
                    right_target,
                });
                let next = e.next;
                if active_out[next].len() == 1 && heavy_child[next] == cur {
                    cur = next;
                } else {
                    break next;
                }
            };
            if chain_rows.len() < 2 {
                continue;
            }
            let cid = corridors.len();
            corridors.push(CorridorTree::build(&chain_rows, dest, budget)?);
            for (offset, row) in chain_rows.iter().enumerate() {
                corridor_ref[row.tid] = Some((cid, offset));
            }
        }

        Ok(DirectionIndex {
            sources,
            targets,
            active_out,
            max_target_a,
            corridors,
            corridor_ref,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn visit_visible(
        &self,
        index: &DirectionIndex,
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        rising: bool,
        budget: &mut DiagonalBudget,
        mut visit: impl FnMut(usize, usize, &mut DiagonalBudget) -> Result<(), Raised>,
    ) -> Result<(), Raised> {
        let mut stack: Vec<(usize, Ray, Option<Ray>)> = Vec::new();
        for &(start_tid, pa, pb, li) in &index.sources {
            let x_p = gx[pa].1;
            let y_p = gy[pb].1;
            stack.clear();
            stack.push((start_tid, (0u128, 1u128), None));
            while let Some((tid, min_ray, max_ray)) = stack.pop() {
                budget.take_step()?;
                if pa >= index.max_target_a[tid] {
                    continue;
                }
                if let Some((cid, offset)) = index.corridor_ref[tid] {
                    let corridor = &index.corridors[cid];
                    if let Some((nmin, nmax)) = corridor.traverse_suffix(
                        0,
                        offset,
                        pa,
                        x_p,
                        y_p,
                        min_ray,
                        max_ray,
                        false,
                        &index.targets,
                        &index.active_out,
                        gx,
                        gy,
                        budget,
                        &mut |ri, budget| visit(li, ri, budget),
                    )? && pa < index.max_target_a[corridor.dest]
                    {
                        stack.push((corridor.dest, nmin, nmax));
                    }
                    continue;
                }
                let tgts = &index.targets[tid];
                if !tgts.is_empty() {
                    let y_t = gy[if rising {
                        self.traps[tid].b1
                    } else {
                        self.traps[tid].b0
                    }]
                    .1;
                    let dy = y_t.abs_diff(y_p);
                    visit_row_targets(
                        tgts,
                        x_p,
                        dy,
                        min_ray,
                        max_ray,
                        gx,
                        budget,
                        &mut |ri, budget| visit(li, ri, budget),
                    )?;
                }
                let portals = &index.active_out[tid];
                if portals.is_empty() {
                    continue;
                }
                let y_e = gy[portals[0].b].1;
                let dy = y_e.abs_diff(y_p);
                budget.take_steps(2 * binary_search_steps(portals.len()))?;
                let lo = portals.partition_point(|e| {
                    let r = gx[e.a1].1;
                    r <= x_p || cmp_ray((r.abs_diff(x_p), dy), min_ray) != Ordering::Greater
                });
                let hi = match max_ray {
                    None => portals.len(),
                    Some(mr) => {
                        lo + portals[lo..].partition_point(|e| {
                            let l = gx[e.a0].1;
                            l <= x_p || cmp_ray((l.abs_diff(x_p), dy), mr) == Ordering::Less
                        })
                    }
                };
                for e in &portals[lo..hi] {
                    budget.take_step()?;
                    if pa >= index.max_target_a[e.next] {
                        continue;
                    }
                    if let Some((nmin, nmax)) =
                        narrow_single_portal(gx[e.a0].1, gx[e.a1].1, x_p, dy, min_ray, max_ray)
                    {
                        stack.push((e.next, nmin, nmax));
                    }
                }
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn visit_row_targets(
    tgts: &[(usize, usize)],
    x_p: i128,
    dy: u128,
    min_ray: Ray,
    max_ray: Option<Ray>,
    gx: &[(usize, i128)],
    budget: &mut DiagonalBudget,
    visit_target: &mut impl FnMut(usize, &mut DiagonalBudget) -> Result<(), Raised>,
) -> Result<(), Raised> {
    if tgts.is_empty() {
        return Ok(());
    }
    budget.take_steps(2 * binary_search_steps(tgts.len()))?;
    let lo = tgts.partition_point(|&(qa, _)| {
        let xq = gx[qa].1;
        xq <= x_p || cmp_ray((xq.abs_diff(x_p), dy), min_ray) != Ordering::Greater
    });
    let hi = match max_ray {
        None => tgts.len(),
        Some(mr) => {
            lo + tgts[lo..].partition_point(|&(qa, _)| {
                let xq = gx[qa].1;
                cmp_ray((xq.abs_diff(x_p), dy), mr) == Ordering::Less
            })
        }
    };
    for &(_, ri) in &tgts[lo..hi] {
        budget.take_step()?;
        visit_target(ri, budget)?;
    }
    Ok(())
}

fn narrow_single_portal(
    l: i128,
    r: i128,
    x_p: i128,
    dy: u128,
    min_ray: Ray,
    max_ray: Option<Ray>,
) -> Option<(Ray, Option<Ray>)> {
    if r <= x_p {
        return None;
    }
    let nmin = if l > x_p {
        let cand = (l.abs_diff(x_p), dy);
        if cmp_ray(cand, min_ray) == Ordering::Greater {
            cand
        } else {
            min_ray
        }
    } else {
        min_ray
    };
    let r_ray = (r.abs_diff(x_p), dy);
    let nmax = Some(match max_ray {
        None => r_ray,
        Some(cur) if cmp_ray(r_ray, cur) == Ordering::Less => r_ray,
        Some(cur) => cur,
    });
    if let Some(mr) = nmax
        && cmp_ray(nmin, mr) == Ordering::Less
    {
        Some((nmin, nmax))
    } else {
        None
    }
}

fn left_hull_max_ray(
    left_hull: &[(i128, i128)],
    x_p: i128,
    y_p: i128,
    budget: &mut DiagonalBudget,
) -> Result<Option<Ray>, Raised> {
    let Some(&(last_l, _)) = left_hull.last() else {
        return Ok(None);
    };
    if last_l <= x_p {
        return Ok(None);
    }
    budget.take_steps(binary_search_steps(left_hull.len()))?;
    let mut lo = 0usize;
    let mut hi = left_hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (l0, y0) = left_hull[mid];
        let (l1, y1) = left_hull[mid + 1];
        let go_right = l1 <= x_p
            || l0 <= x_p
            || cmp_ray(
                (l1.abs_diff(x_p), y1.abs_diff(y_p)),
                (l0.abs_diff(x_p), y0.abs_diff(y_p)),
            ) == Ordering::Greater;
        if go_right {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let (l_best, y_best) = left_hull[lo];
    Ok(Some((l_best.abs_diff(x_p), y_best.abs_diff(y_p))))
}

fn right_hull_min_ray(
    right_hull: &[(i128, i128)],
    x_p: i128,
    y_p: i128,
    budget: &mut DiagonalBudget,
) -> Result<Ray, Raised> {
    budget.take_steps(binary_search_steps(right_hull.len()))?;
    let mut lo = 0usize;
    let mut hi = right_hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (r0, y0) = right_hull[mid];
        let (r1, y1) = right_hull[mid + 1];
        if cmp_ray(
            (r1.abs_diff(x_p), y1.abs_diff(y_p)),
            (r0.abs_diff(x_p), y0.abs_diff(y_p)),
        ) == Ordering::Less
        {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let (r_best, y_best) = right_hull[lo];
    Ok((r_best.abs_diff(x_p), y_best.abs_diff(y_p)))
}

/// Narrows an open visibility wedge `(min_ray, max_ray)` from `(x_p, y_p)`
/// through a `PortalHull` via binary search on its left and right convex
/// hulls. Returns `None` if the narrowed open wedge is empty.
fn narrow_hull_wedge(
    hull: &PortalHull,
    x_p: i128,
    y_p: i128,
    mut min_ray: Ray,
    mut max_ray: Option<Ray>,
    budget: &mut DiagonalBudget,
) -> Result<Option<(Ray, Option<Ray>)>, Raised> {
    if hull.right_hull[0].0 <= x_p {
        return Ok(None);
    }
    if let Some(cand) = left_hull_max_ray(&hull.left_hull, x_p, y_p, budget)?
        && cmp_ray(cand, min_ray) == Ordering::Greater
    {
        min_ray = cand;
    }
    let cand = right_hull_min_ray(&hull.right_hull, x_p, y_p, budget)?;
    max_ray = Some(match max_ray {
        None => cand,
        Some(cur) if cmp_ray(cand, cur) == Ordering::Less => cand,
        Some(cur) => cur,
    });
    if let Some(mr) = max_ray
        && cmp_ray(min_ray, mr) != Ordering::Less
    {
        return Ok(None);
    }
    Ok(Some((min_ray, max_ray)))
}

fn walk_down(
    a: usize,
    b: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = 0usize;
        let mut hi = b - 1;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo) / 2;
            if empty_grid.is_solid_box(a - 1, mid, a + 1, b) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return Ok(lo);
    }
    let mut b_lo = b - 1;
    while b_lo > 0 && cell(a - 1, b_lo - 1) && cell(a, b_lo - 1) {
        budget.take_step()?;
        b_lo -= 1;
    }
    Ok(b_lo)
}

fn walk_up(
    a: usize,
    b: usize,
    ny: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = b + 1;
        let mut hi = ny;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo).div_ceil(2);
            if empty_grid.is_solid_box(a - 1, b, a + 1, mid) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return Ok(lo);
    }
    let mut b_hi = b + 1;
    while b_hi < ny && cell(a - 1, b_hi) && cell(a, b_hi) {
        budget.take_step()?;
        b_hi += 1;
    }
    Ok(b_hi)
}

fn walk_left(
    a: usize,
    b: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = 0usize;
        let mut hi = a - 1;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo) / 2;
            if empty_grid.is_solid_box(mid, b - 1, a, b + 1) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return Ok(lo);
    }
    let mut a_lo = a - 1;
    while a_lo > 0 && cell(a_lo - 1, b - 1) && cell(a_lo - 1, b) {
        budget.take_step()?;
        a_lo -= 1;
    }
    Ok(a_lo)
}

fn walk_right(
    a: usize,
    b: usize,
    nx: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = a + 1;
        let mut hi = nx;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo).div_ceil(2);
            if empty_grid.is_solid_box(a, b - 1, mid, b + 1) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return Ok(lo);
    }
    let mut a_hi = a + 1;
    while a_hi < nx && cell(a_hi, b - 1) && cell(a_hi, b) {
        budget.take_step()?;
        a_hi += 1;
    }
    Ok(a_hi)
}

/// Opposing concave corners of the merged union whose open segment stays inside
/// the union and is not guaranteed to be bounded in current density by a
/// source-free orthogonal cutset satisfying its figure-safe reported-width bound.
#[allow(clippy::too_many_arguments)]
fn find_diagonals(
    rects: &[Rect],
    already_canonical: bool,
    x_edges: &[i64],
    y_edges: &[i64],
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    divided_blocks: &[(usize, usize, usize, usize)],
    columns: usize,
    rows: usize,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<DiagonalCut>, Option<SplitGrid>), Raised> {
    if x_edges.len() < 3 || y_edges.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let (gx, all_exact_x) = edge_grid(x_edges, xs, columns, budget)?;
    let (gy, all_exact_y) = edge_grid(y_edges, ys, rows, budget)?;
    if !all_exact_x || !all_exact_y {
        return find_diagonals_exact_i64(
            rects,
            already_canonical,
            xs,
            ys,
            inside,
            columns,
            rows,
            gx,
            gy,
            cuts,
            extra_obstacles,
            sections,
            budget,
        );
    }
    if gx.len() < 3 || gy.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let cell = |a: usize, b: usize| -> bool { inside[gx[a].0 * rows + gy[b].0] };

    let ConcaveCorners {
        mut nw_out,
        mut se_out,
        mut sw_out,
        mut ne_out,
    } = collect_concave_corners(&gx, &gy, divided_blocks, &cell, budget)?;

    let has_falling = has_staggered_pair(&nw_out, &se_out, false, budget)?;
    let has_rising = has_staggered_pair(&sw_out, &ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok((Vec::new(), None));
    }

    let traps = TrapezoidMap::build(&gx, &gy, divided_blocks, &cell, budget)?;
    let mut found = Vec::new();
    let split_grid = match sections {
        LayerSections::None => None,
        LayerSections::KeepAllDiagonals => {
            if has_falling {
                let index = traps.index_direction(&nw_out, &se_out, false, &gx, &gy, budget)?;
                traps.visit_visible(&index, &gx, &gy, false, budget, |li, ri, budget| {
                    let (p, q) = (nw_out[li], se_out[ri]);
                    budget.take_raw_diagonal()?;
                    found.push(DiagonalCut {
                        ap: p.a,
                        bp: p.b,
                        aq: q.a,
                        bq: q.b,
                        ip: p.ix,
                        jp: p.iy,
                        iq: q.ix,
                        jq: q.iy,
                        x0: p.x,
                        y0: p.y,
                        x1: q.x,
                        y1: q.y,
                        rising: false,
                        low_cert: None,
                        high_cert: None,
                        pad_cert: None,
                    });
                    Ok(())
                })?;
            }
            if has_rising {
                let index = traps.index_direction(&sw_out, &ne_out, true, &gx, &gy, budget)?;
                traps.visit_visible(&index, &gx, &gy, true, budget, |li, ri, budget| {
                    let (p, q) = (sw_out[li], ne_out[ri]);
                    budget.take_raw_diagonal()?;
                    found.push(DiagonalCut {
                        ap: p.a,
                        bp: p.b,
                        aq: q.a,
                        bq: q.b,
                        ip: p.ix,
                        jp: p.iy,
                        iq: q.ix,
                        jq: q.iy,
                        x0: p.x,
                        y0: p.y,
                        x1: q.x,
                        y1: q.y,
                        rising: true,
                        low_cert: None,
                        high_cert: None,
                        pad_cert: None,
                    });
                    Ok(())
                })?;
            }
            None
        }
        LayerSections::CurrentDensity(multi_factor) => {
            let mut empty_grid: Option<EmptyGrid> = None;
            let mut cut_tree: Option<RectTree> = None;
            let mut sums = CrossingSums::new(&gx, &gy, &cell);
            if has_falling {
                pair_visible_pruned(
                    &traps,
                    &mut nw_out,
                    &mut se_out,
                    false,
                    &gx,
                    &gy,
                    xs,
                    ys,
                    &cell,
                    cuts,
                    &mut empty_grid,
                    &mut cut_tree,
                    &mut sums,
                    extra_obstacles,
                    multi_factor,
                    budget,
                    &mut found,
                )?;
            }
            if has_rising {
                pair_visible_pruned(
                    &traps,
                    &mut sw_out,
                    &mut ne_out,
                    true,
                    &gx,
                    &gy,
                    xs,
                    ys,
                    &cell,
                    cuts,
                    &mut empty_grid,
                    &mut cut_tree,
                    &mut sums,
                    extra_obstacles,
                    multi_factor,
                    budget,
                    &mut found,
                )?;
            }
            if found.is_empty() {
                None
            } else {
                let CrossingSums { v_pre, h_pre, .. } = sums;
                Some(SplitGrid {
                    gx,
                    gy,
                    v_pre,
                    h_pre,
                })
            }
        }
    };
    sort_budgeted_by(
        &mut found,
        |a, b| (a.x0, a.y0, a.x1, a.y1).cmp(&(b.x0, b.y0, b.x1, b.y1)),
        || budget.take_step(),
    )?;
    Ok((found, split_grid))
}

#[derive(Clone, Copy, Default)]
struct CoverNode {
    cover: u32,
    full: bool,
    any: bool,
}

fn cover_collect_uncovered(
    tree: &[CoverNode],
    node: usize,
    l: usize,
    r: usize,
    out: &mut Vec<(usize, usize)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    budget.take_step()?;
    let cur = tree[node];
    if cur.full {
        return Ok(());
    }
    if !cur.any {
        if let Some(last) = out.last_mut()
            && last.1 == l
        {
            last.1 = r;
        } else {
            out.push((l, r));
        }
        return Ok(());
    }
    let mid = l + (r - l) / 2;
    cover_collect_uncovered(tree, node * 2, l, mid, out, budget)?;
    cover_collect_uncovered(tree, node * 2 + 1, mid, r, out, budget)
}

#[allow(clippy::too_many_arguments)]
fn cover_update(
    tree: &mut [CoverNode],
    node: usize,
    l: usize,
    r: usize,
    ql: usize,
    qr: usize,
    delta: i32,
    anc_covered: bool,
    flipped: &mut Vec<(usize, usize)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    budget.take_step()?;
    if ql <= l && r <= qr {
        if delta > 0 {
            if !anc_covered && tree[node].cover == 0 && !tree[node].full {
                cover_collect_uncovered(tree, node, l, r, flipped, budget)?;
            }
            tree[node].cover += 1;
            tree[node].full = true;
            tree[node].any = true;
        } else {
            tree[node].cover -= 1;
            if tree[node].cover > 0 {
                tree[node].full = true;
                tree[node].any = true;
            } else if r - l == 1 {
                tree[node].full = false;
                tree[node].any = false;
            } else {
                let left = tree[node * 2];
                let right = tree[node * 2 + 1];
                tree[node].full = left.full && right.full;
                tree[node].any = left.any || right.any;
            }
            if !anc_covered && tree[node].cover == 0 && !tree[node].full {
                cover_collect_uncovered(tree, node, l, r, flipped, budget)?;
            }
        }
        return Ok(());
    }
    let child_anc = anc_covered || tree[node].cover > 0;
    let mid = l + (r - l) / 2;
    if ql < mid {
        cover_update(
            tree,
            node * 2,
            l,
            mid,
            ql,
            qr,
            delta,
            child_anc,
            flipped,
            budget,
        )?;
    }
    if qr > mid {
        cover_update(
            tree,
            node * 2 + 1,
            mid,
            r,
            ql,
            qr,
            delta,
            child_anc,
            flipped,
            budget,
        )?;
    }
    if tree[node].cover > 0 {
        tree[node].full = true;
        tree[node].any = true;
    } else {
        let left = tree[node * 2];
        let right = tree[node * 2 + 1];
        tree[node].full = left.full && right.full;
        tree[node].any = left.any || right.any;
    }
    Ok(())
}

/// Computes the exact canonical horizontal trapezoidal decomposition of the
/// union of `rects` via a budgeted `O((N + S) log N)` incremental y-sweep.
/// At each distinct `y`, `+1` events run before `-1` events so `added` and
/// `removed` capture the exact symmetric difference `C_after \ C_before` and
/// `C_before \ C_after` with zero cancellation, updating only the affected runs
/// in `active` so buried shapes or persistent comb teeth never rescan unchanged
/// intervals.
pub(crate) fn canonical_union_strips(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Vec<Rect>, Raised> {
    budget.take_steps(rects.len().saturating_mul(2))?;
    let mut ex: Vec<i64> = Vec::with_capacity(rects.len().saturating_mul(2));
    let mut non_empty = 0usize;
    for r in rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            non_empty += 1;
        }
    }
    if non_empty == 0 {
        return Ok(Vec::new());
    }
    sort_budgeted_by(&mut ex, Ord::cmp, || budget.take_step())?;
    ex.dedup();
    if ex.len() < 2 {
        return Ok(Vec::new());
    }
    let nx = ex.len() - 1;
    let search_cost = 2 * binary_search_steps(ex.len());
    let mut events: Vec<(i64, i32, usize, usize)> = Vec::with_capacity(non_empty.saturating_mul(2));
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        budget.take_steps(search_cost)?;
        let i0 = ex.binary_search(&r.x0).expect("x0 in ex");
        let i1 = ex.binary_search(&r.x1).expect("x1 in ex");
        events.push((r.y0, 1, i0, i1));
        events.push((r.y1, -1, i0, i1));
    }
    // Sort by `y` ascending, `+1` before `-1` at equal `y` so abutting or
    // overlapping entries and exits never spuriously flip coverage, then
    // tie-break deterministically by `(i0, i1)`.
    sort_budgeted_by(
        &mut events,
        |a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        },
        || budget.take_step(),
    )?;

    let tree_size = nx.saturating_mul(4).max(4);
    budget.take_steps(tree_size)?;
    let mut tree = vec![CoverNode::default(); tree_size];
    // Disjoint, non-adjacent active maximal covered runs `a0 -> (a1, y_start)`.
    let mut active: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    let mut added: Vec<(usize, usize)> = Vec::new();
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut strips: Vec<Rect> = Vec::new();

    let mut idx = 0usize;
    while idx < events.len() {
        let y_cur = events[idx].0;
        added.clear();
        removed.clear();
        while idx < events.len() && events[idx].0 == y_cur {
            let (_, delta, i0, i1) = events[idx];
            let flipped = if delta > 0 { &mut added } else { &mut removed };
            cover_update(&mut tree, 1, 0, nx, i0, i1, delta, false, flipped, budget)?;
            idx += 1;
        }
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        for &(rl, rr) in &removed {
            let op_cost = binary_search_steps(active.len().max(1))
                .saturating_mul(3)
                .max(1);
            budget.take_steps(op_cost)?;
            let (&a0, &(a1, y_start)) = active
                .range(..=rl)
                .next_back()
                .expect("removed interval lies in an active run");
            debug_assert!(a0 <= rl && rr <= a1);
            active.remove(&a0);
            if y_start < y_cur {
                strips.push(Rect {
                    x0: ex[a0],
                    y0: y_start,
                    x1: ex[a1],
                    y1: y_cur,
                });
            }
            if a0 < rl {
                active.insert(a0, (rl, y_cur));
            }
            if rr < a1 {
                active.insert(rr, (a1, y_cur));
            }
        }
        for &(al, ar) in &added {
            let op_cost = binary_search_steps(active.len().max(1))
                .saturating_mul(3)
                .max(1);
            budget.take_steps(op_cost)?;
            let mut new_l = al;
            let mut new_r = ar;
            if let Some((&prev_a0, &(prev_a1, prev_y))) = active.range(..al).next_back()
                && prev_a1 == al
            {
                active.remove(&prev_a0);
                if prev_y < y_cur {
                    strips.push(Rect {
                        x0: ex[prev_a0],
                        y0: prev_y,
                        x1: ex[prev_a1],
                        y1: y_cur,
                    });
                }
                new_l = prev_a0;
            }
            if let Some((next_a1, next_y)) = active.remove(&ar) {
                if next_y < y_cur {
                    strips.push(Rect {
                        x0: ex[ar],
                        y0: next_y,
                        x1: ex[next_a1],
                        y1: y_cur,
                    });
                }
                new_r = next_a1;
            }
            active.insert(new_l, (new_r, y_cur));
        }
    }
    debug_assert!(active.is_empty());
    Ok(strips)
}

/// Canonical minimum orthogonal feature width of the exact integer union of
/// `rects`: the minimum over every maximal horizontal run's width and every
/// maximal vertical run's height. Invariant to splitting rectangles, adding
/// buried shapes, or small corner overlaps, used as the fallback mesh size when
/// a layer has no configured `min_width_nm` at or past `2^53` nm.
pub(crate) fn canonical_min_feature_nm(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Option<i128>, Raised> {
    let h_strips = canonical_union_strips(rects, budget)?;
    if h_strips.is_empty() {
        return Ok(None);
    }
    budget.take_steps(h_strips.len().saturating_mul(2))?;
    let min_h = h_strips
        .iter()
        .map(|r| i128::from(r.x1) - i128::from(r.x0))
        .min()
        .expect("non-empty h_strips");
    let transposed: Vec<Rect> = h_strips
        .iter()
        .map(|r| Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        })
        .collect();
    let v_strips = canonical_union_strips(&transposed, budget)?;
    budget.take_steps(v_strips.len())?;
    let min_v = v_strips
        .iter()
        .map(|r| i128::from(r.x1) - i128::from(r.x0))
        .min()
        .unwrap_or(min_h);
    Ok(Some(min_h.min(min_v)))
}

enum ExactGrid {
    Dense { ny: usize, inside: Vec<bool> },
    Sparse(std::collections::HashSet<(usize, usize)>),
}

/// Exact `i64` coordinate-compressed union of pairwise-disjoint canonical
/// strips and its horizontal trapezoidal decomposition, used for exact
/// concave-corner visibility discovery when any edge rounds in `f64`.
struct ExactUnion {
    ex: Vec<i64>,
    ey: Vec<i64>,
    egx: Vec<(usize, i128)>,
    egy: Vec<(usize, i128)>,
    exact_grid: ExactGrid,
    exact_blocks: Vec<(usize, usize, usize, usize)>,
    traps: Option<TrapezoidMap>,
}

impl ExactUnion {
    fn cell(&self, a: usize, b: usize) -> bool {
        match &self.exact_grid {
            ExactGrid::Dense { ny, inside } => inside[a * *ny + b],
            ExactGrid::Sparse(set) => set.contains(&(a, b)),
        }
    }
}

fn build_exact_union(
    disjoint_rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<ExactUnion, Raised> {
    budget.take_steps(disjoint_rects.len().saturating_mul(2))?;
    let mut ex: Vec<i64> = Vec::with_capacity(disjoint_rects.len().saturating_mul(2));
    let mut ey: Vec<i64> = Vec::with_capacity(disjoint_rects.len().saturating_mul(2));
    for r in disjoint_rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            ey.push(r.y0);
            ey.push(r.y1);
        }
    }
    sort_budgeted_by(&mut ex, Ord::cmp, || budget.take_step())?;
    ex.dedup();
    sort_budgeted_by(&mut ey, Ord::cmp, || budget.take_step())?;
    ey.dedup();
    if ex.len() < 2 || ey.len() < 2 {
        return Ok(ExactUnion {
            ex,
            ey,
            egx: Vec::new(),
            egy: Vec::new(),
            exact_grid: ExactGrid::Dense {
                ny: 0,
                inside: Vec::new(),
            },
            exact_blocks: Vec::new(),
            traps: None,
        });
    }
    let (enx, eny) = (ex.len() - 1, ey.len() - 1);
    let grid_cells = enx.saturating_mul(eny);
    let mut exact_grid = if grid_cells <= MOST_PREFIX_ENTRIES {
        budget.take_steps(grid_cells)?;
        ExactGrid::Dense {
            ny: eny,
            inside: vec![false; grid_cells],
        }
    } else {
        ExactGrid::Sparse(std::collections::HashSet::new())
    };
    let mut exact_blocks: Vec<(usize, usize, usize, usize)> = Vec::new();
    let rect_search = 2 * binary_search_steps(ex.len()) + 2 * binary_search_steps(ey.len());
    for r in disjoint_rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        budget.take_steps(rect_search)?;
        let i0 = ex.binary_search(&r.x0).expect("x0 in ex");
        let i1 = ex.binary_search(&r.x1).expect("x1 in ex");
        let j0 = ey.binary_search(&r.y0).expect("y0 in ey");
        let j1 = ey.binary_search(&r.y1).expect("y1 in ey");
        budget.take_steps((i1 - i0).saturating_mul(j1 - j0))?;
        match &mut exact_grid {
            ExactGrid::Dense { ny, inside } => {
                for i in i0..i1 {
                    for j in j0..j1 {
                        let slot = &mut inside[i * *ny + j];
                        if !*slot {
                            *slot = true;
                            exact_blocks.push((i, j, 1, 1));
                        }
                    }
                }
            }
            ExactGrid::Sparse(set) => {
                for i in i0..i1 {
                    for j in j0..j1 {
                        if set.insert((i, j)) {
                            exact_blocks.push((i, j, 1, 1));
                        }
                    }
                }
            }
        }
    }
    sort_budgeted_by(
        &mut exact_blocks,
        |a, b| (a.0, a.1).cmp(&(b.0, b.1)),
        || budget.take_step(),
    )?;
    budget.take_steps(ex.len().saturating_add(ey.len()))?;
    let egx: Vec<(usize, i128)> = ex
        .iter()
        .enumerate()
        .map(|(a, &x)| (a, i128::from(x)))
        .collect();
    let egy: Vec<(usize, i128)> = ey
        .iter()
        .enumerate()
        .map(|(b, &y)| (b, i128::from(y)))
        .collect();
    let traps = if exact_blocks.is_empty() {
        None
    } else {
        let cell = |a: usize, b: usize| -> bool {
            match &exact_grid {
                ExactGrid::Dense { ny, inside } => inside[a * *ny + b],
                ExactGrid::Sparse(set) => set.contains(&(a, b)),
            }
        };
        Some(TrapezoidMap::build(
            &egx,
            &egy,
            &exact_blocks,
            &cell,
            budget,
        )?)
    };
    Ok(ExactUnion {
        ex,
        ey,
        egx,
        egy,
        exact_grid,
        exact_blocks,
        traps,
    })
}

/// Exact `i64` union discovery used when any input coordinate exceeds `2^53` nm
/// and rounds in `f64`. Discovers concave corners and strict-interior visibility
/// on the exact integer union of `rects` (so buried shapes, split rectangles,
/// colliding cuts, and `f64` rounding never alter endpoints or visibility), then
/// maps each visible diagonal onto the solved mesh grid for sound KCL pruning.
#[allow(clippy::too_many_arguments)]
fn find_diagonals_exact_i64(
    rects: &[Rect],
    already_canonical: bool,
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    columns: usize,
    rows: usize,
    gx: Vec<(usize, i128)>,
    gy: Vec<(usize, i128)>,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<DiagonalCut>, Option<SplitGrid>), Raised> {
    let owned_strips;
    let disjoint_rects = if already_canonical || rects.len() < 2 {
        rects
    } else {
        owned_strips = canonical_union_strips(rects, budget)?;
        &owned_strips
    };
    let exact = build_exact_union(disjoint_rects, budget)?;
    if exact.ex.len() < 3 || exact.ey.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let Some(traps) = &exact.traps else {
        return Ok((Vec::new(), None));
    };
    let egx = &exact.egx;
    let egy = &exact.egy;
    let exact_cell = |a: usize, b: usize| -> bool { exact.cell(a, b) };

    let ConcaveCorners {
        nw_out,
        se_out,
        sw_out,
        ne_out,
    } = collect_concave_corners(egx, egy, &exact.exact_blocks, &exact_cell, budget)?;

    let has_falling = has_staggered_pair(&nw_out, &se_out, false, budget)?;
    let has_rising = has_staggered_pair(&sw_out, &ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok((Vec::new(), None));
    }

    let mut found = Vec::new();
    let mesh_grid_ready = gx.len() >= 3 && gy.len() >= 3;
    let mesh_cell = |a: usize, b: usize| -> bool { inside[gx[a].0 * rows + gy[b].0] };
    let mesh_lookup_cost = 2 * binary_search_steps(xs.len())
        + 2 * binary_search_steps(ys.len())
        + 2 * binary_search_steps(gx.len())
        + 2 * binary_search_steps(gy.len());
    // Reject any visible exact diagonal whose endpoints collapse onto each
    // other, onto an outer piece boundary, or lose the occupied mesh blocks
    // adjacent to either concave corner due to `f64` rounding.
    let endpoints_collapsed = |ip: usize, jp: usize, iq: usize, jq: usize, rising: bool| {
        let (j_lo, j_hi) = if rising { (jp, jq) } else { (jq, jp) };
        if ip == 0
            || iq >= columns
            || j_lo == 0
            || j_hi >= rows
            || ip >= iq
            || xs[ip] >= xs[iq]
            || xs[ip] <= xs[0]
            || xs[iq] >= xs[columns]
            || (rising && (jp >= jq || ys[jp] >= ys[jq]))
            || (!rising && (jp <= jq || ys[jp] <= ys[jq]))
            || ys[j_lo] <= ys[0]
            || ys[j_hi] >= ys[rows]
        {
            return true;
        }
        let has_neighbors = if rising {
            inside[(ip - 1) * rows + jp]
                && inside[ip * rows + (jp - 1)]
                && inside[ip * rows + jp]
                && inside[(iq - 1) * rows + (jq - 1)]
                && inside[(iq - 1) * rows + jq]
                && inside[iq * rows + (jq - 1)]
        } else {
            inside[(ip - 1) * rows + (jp - 1)]
                && inside[ip * rows + (jp - 1)]
                && inside[ip * rows + jp]
                && inside[(iq - 1) * rows + (jq - 1)]
                && inside[(iq - 1) * rows + jq]
                && inside[iq * rows + jq]
        };
        !has_neighbors
    };

    let split_grid = match sections {
        LayerSections::None => None,
        LayerSections::KeepAllDiagonals => {
            for (left, right, rising) in [(&nw_out, &se_out, false), (&sw_out, &ne_out, true)] {
                if (rising && !has_rising) || (!rising && !has_falling) {
                    continue;
                }
                let index = traps.index_direction(left, right, rising, egx, egy, budget)?;
                traps.visit_visible(&index, egx, egy, rising, budget, |li, ri, budget| {
                    let (p, q) = (left[li], right[ri]);
                    budget.take_steps(mesh_lookup_cost)?;
                    let ip = searchsorted(xs, p.x as f64, false).min(columns);
                    let jp = searchsorted(ys, p.y as f64, false).min(rows);
                    let iq = searchsorted(xs, q.x as f64, false).min(columns);
                    let jq = searchsorted(ys, q.y as f64, false).min(rows);
                    if endpoints_collapsed(ip, jp, iq, jq, rising) {
                        return Err(Raised::Overflow(
                            "a mesh's diagonal endpoints round to one float, its coordinates \
                             past what a float holds to the nanometre"
                                .to_string(),
                        ));
                    }
                    budget.take_raw_diagonal()?;
                    found.push(DiagonalCut {
                        ap: 0,
                        bp: 0,
                        aq: 0,
                        bq: 0,
                        ip,
                        jp,
                        iq,
                        jq,
                        x0: p.x,
                        y0: p.y,
                        x1: q.x,
                        y1: q.y,
                        rising,
                        low_cert: None,
                        high_cert: None,
                        pad_cert: None,
                    });
                    Ok(())
                })?;
            }
            None
        }
        LayerSections::CurrentDensity(multi_factor) => {
            let mut empty_grid: Option<EmptyGrid> = None;
            let mut cut_tree: Option<RectTree> = None;
            let mut sums = CrossingSums::new(&gx, &gy, &mesh_cell);
            let mut any_mesh_valid = false;
            for (left, right, rising) in [(&nw_out, &se_out, false), (&sw_out, &ne_out, true)] {
                if (rising && !has_rising) || (!rising && !has_falling) {
                    continue;
                }
                let index = traps.index_direction(left, right, rising, egx, egy, budget)?;
                traps.visit_visible(&index, egx, egy, rising, budget, |li, ri, budget| {
                    let (p, q) = (left[li], right[ri]);
                    budget.take_steps(mesh_lookup_cost)?;
                    let ip = searchsorted(xs, p.x as f64, false).min(columns);
                    let jp = searchsorted(ys, p.y as f64, false).min(rows);
                    let iq = searchsorted(xs, q.x as f64, false).min(columns);
                    let jq = searchsorted(ys, q.y as f64, false).min(rows);
                    if endpoints_collapsed(ip, jp, iq, jq, rising) {
                        return Err(Raised::Overflow(
                            "a mesh's diagonal endpoints round to one float, its coordinates \
                             past what a float holds to the nanometre"
                                .to_string(),
                        ));
                    }

                    let mesh_pair = if mesh_grid_ready {
                        let (mnx, mny) = (gx.len() - 1, gy.len() - 1);
                        match (
                            gx.binary_search_by_key(&ip, |g| g.0),
                            gy.binary_search_by_key(&jp, |g| g.0),
                            gx.binary_search_by_key(&iq, |g| g.0),
                            gy.binary_search_by_key(&jq, |g| g.0),
                        ) {
                            (Ok(ap), Ok(bp), Ok(aq), Ok(bq))
                                if ap > 0
                                    && ap < mnx
                                    && aq > 0
                                    && aq < mnx
                                    && bp > 0
                                    && bp < mny
                                    && bq > 0
                                    && bq < mny
                                    && ap < aq
                                    && ((rising && bp < bq) || (!rising && bp > bq)) =>
                            {
                                let p_ok = if rising {
                                    !mesh_cell(ap - 1, bp - 1)
                                        && mesh_cell(ap, bp - 1)
                                        && mesh_cell(ap - 1, bp)
                                        && mesh_cell(ap, bp)
                                } else {
                                    !mesh_cell(ap - 1, bp)
                                        && mesh_cell(ap - 1, bp - 1)
                                        && mesh_cell(ap, bp - 1)
                                        && mesh_cell(ap, bp)
                                };
                                let q_ok = if rising {
                                    !mesh_cell(aq, bq)
                                        && mesh_cell(aq - 1, bq - 1)
                                        && mesh_cell(aq, bq - 1)
                                        && mesh_cell(aq - 1, bq)
                                } else {
                                    !mesh_cell(aq, bq - 1)
                                        && mesh_cell(aq - 1, bq - 1)
                                        && mesh_cell(aq - 1, bq)
                                        && mesh_cell(aq, bq)
                                };
                                (p_ok && q_ok).then_some((ap, bp, aq, bq))
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };

                    if let Some((ap, bp, aq, bq)) = mesh_pair {
                        let (mnx, mny) = (gx.len() - 1, gy.len() - 1);
                        if empty_grid.is_none() {
                            empty_grid = Some(EmptyGrid::build(mnx, mny, &mesh_cell, budget)?);
                        }
                        if cut_tree.is_none() {
                            budget.take_steps(
                                cuts.len().saturating_add(bvh_build_steps(cuts.len())),
                            )?;
                            cut_tree = Some(RectTree::build_precharged(
                                cuts.iter()
                                    .enumerate()
                                    .map(|(i, r)| {
                                        ([r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64], i)
                                    })
                                    .collect(),
                            ));
                        }
                        let eg = empty_grid.as_ref().expect("initialized");
                        let (p_vend, p_hend, q_vend, q_hend) = if rising {
                            (
                                walk_up(ap, bp, mny, &mesh_cell, eg, budget)?,
                                walk_right(ap, bp, mnx, &mesh_cell, eg, budget)?,
                                walk_down(aq, bq, &mesh_cell, eg, budget)?,
                                walk_left(aq, bq, &mesh_cell, eg, budget)?,
                            )
                        } else {
                            (
                                walk_down(ap, bp, &mesh_cell, eg, budget)?,
                                walk_right(ap, bp, mnx, &mesh_cell, eg, budget)?,
                                walk_up(aq, bq, mny, &mesh_cell, eg, budget)?,
                                walk_left(aq, bq, &mesh_cell, eg, budget)?,
                            )
                        };
                        let mp = Concave {
                            a: ap,
                            b: bp,
                            ix: ip,
                            iy: jp,
                            x: p.x,
                            y: p.y,
                            h_end: p_hend,
                            v_end: p_vend,
                        };
                        let mq = Concave {
                            a: aq,
                            b: bq,
                            ix: iq,
                            iy: jq,
                            x: q.x,
                            y: q.y,
                            h_end: q_hend,
                            v_end: q_vend,
                        };
                        let certs = pair_certificates(
                            mp,
                            mq,
                            rising,
                            &gx,
                            &gy,
                            xs,
                            ys,
                            &mut sums,
                            cut_tree.as_ref().expect("initialized"),
                            extra_obstacles,
                            multi_factor,
                            budget,
                        )?;
                        if certs.pruned {
                            return Ok(());
                        }
                        any_mesh_valid = true;
                        budget.take_raw_diagonal()?;
                        found.push(DiagonalCut {
                            ap,
                            bp,
                            aq,
                            bq,
                            ip,
                            jp,
                            iq,
                            jq,
                            x0: p.x,
                            y0: p.y,
                            x1: q.x,
                            y1: q.y,
                            rising,
                            low_cert: certs.low_cert,
                            high_cert: certs.high_cert,
                            pad_cert: certs.pad_cert,
                        });
                    } else {
                        budget.take_raw_diagonal()?;
                        found.push(DiagonalCut {
                            ap: 0,
                            bp: 0,
                            aq: 0,
                            bq: 0,
                            ip,
                            jp,
                            iq,
                            jq,
                            x0: p.x,
                            y0: p.y,
                            x1: q.x,
                            y1: q.y,
                            rising,
                            low_cert: None,
                            high_cert: None,
                            pad_cert: None,
                        });
                    }
                    Ok(())
                })?;
            }
            if found.is_empty() || !any_mesh_valid {
                None
            } else {
                let CrossingSums { v_pre, h_pre, .. } = sums;
                Some(SplitGrid {
                    gx,
                    gy,
                    v_pre,
                    h_pre,
                })
            }
        }
    };
    sort_budgeted_by(
        &mut found,
        |a, b| (a.x0, a.y0, a.x1, a.y1).cmp(&(b.x0, b.y0, b.x1, b.y1)),
        || budget.take_step(),
    )?;
    Ok((found, split_grid))
}

fn extend_up<F: Fn(usize, usize) -> bool>(
    a0: usize,
    a1: usize,
    mut b_top: usize,
    ny: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while b_top < ny && sums.h_sum(b_top, a0, a1, budget)? > 0 {
        budget.take_step()?;
        if sums.v_cross(a0, b_top) || sums.v_cross(a1, b_top) {
            return Ok(None);
        }
        b_top += 1;
    }
    Ok(Some(b_top))
}

fn extend_down<F: Fn(usize, usize) -> bool>(
    a0: usize,
    a1: usize,
    mut b_bot: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while b_bot > 0 && sums.h_sum(b_bot, a0, a1, budget)? > 0 {
        budget.take_step()?;
        if sums.v_cross(a0, b_bot - 1) || sums.v_cross(a1, b_bot - 1) {
            return Ok(None);
        }
        b_bot -= 1;
    }
    Ok(Some(b_bot))
}

fn extend_right<F: Fn(usize, usize) -> bool>(
    b0: usize,
    b1: usize,
    mut a_right: usize,
    nx: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while a_right < nx && sums.v_sum(a_right, b0, b1, budget)? > 0 {
        budget.take_step()?;
        if sums.h_cross(a_right, b0) || sums.h_cross(a_right, b1) {
            return Ok(None);
        }
        a_right += 1;
    }
    Ok(Some(a_right))
}

fn extend_left<F: Fn(usize, usize) -> bool>(
    b0: usize,
    b1: usize,
    mut a_left: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while a_left > 0 && sums.v_sum(a_left, b0, b1, budget)? > 0 {
        budget.take_step()?;
        if sums.h_cross(a_left - 1, b0) || sums.h_cross(a_left - 1, b1) {
            return Ok(None);
        }
        a_left -= 1;
    }
    Ok(Some(a_left))
}

struct PairCerts {
    pruned: bool,
    low_cert: Option<CertBox>,
    high_cert: Option<CertBox>,
    pad_cert: Option<PadCert>,
}

/// Evaluates the exact KCL orthogonal-cutset certificates for `p -> q` on both
/// sides (including dead-end pad-lip extensions) using the reported `Span::Axis`
/// widths and `multi_factor` for multi-section or sign-reversing cutsets.
/// Sets `pruned = true` whenever a certificate region is already free of all
/// cuts, faces, and pins; otherwise retains the geometric certificates for
/// post-cut final-node checks.
#[allow(clippy::too_many_arguments)]
fn pair_certificates<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    sums: &mut CrossingSums<'_, F>,
    cut_tree: &RectTree,
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
) -> Result<PairCerts, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let diag_len = Span::Diagonal {
        x0: p.x,
        y0: p.y,
        x1: q.x,
        y1: q.y,
    }
    .length();
    let (j_lo, j_hi) = if rising { (p.iy, q.iy) } else { (q.iy, p.iy) };
    let cert_box = |i0: usize, i1: usize, j0: usize, j1: usize| CertBox {
        frect: [xs[i0], ys[j0], xs[i1], ys[j1]],
        i0,
        i1,
        j0,
        j1,
    };
    let box_cert = cert_box(p.ix, q.ix, j_lo, j_hi);
    let mut low_cert: Option<CertBox> = None;
    let mut high_cert: Option<CertBox> = None;
    let mut box_touched: Option<bool> = None;
    let mut record = |slot: &mut Option<CertBox>,
                      cert: CertBox,
                      budget: &mut DiagonalBudget|
     -> Result<bool, Raised> {
        let touched = if box_touched == Some(true) {
            true
        } else {
            let hit = cut_tree.any_touches(&cert.frect, budget)?
                || extra_obstacles.any_touches(&cert.frect, budget)?;
            if cert.i0 == box_cert.i0
                && cert.i1 == box_cert.i1
                && cert.j0 == box_cert.j0
                && cert.j1 == box_cert.j1
            {
                box_touched = Some(hit);
            }
            hit
        };
        if !touched {
            return Ok(true);
        }
        if slot.is_none() {
            *slot = Some(cert);
        }
        Ok(false)
    };

    if !rising {
        // Falling: p = NW-out (a_p, b_p), q = SE-out (a_q, b_q), b_q < b_p.
        // 1. SW box-boundary multi-section cutset (low side).
        let west_contained = !(q.b > 0 && sums.v_cross(p.a, q.b - 1) && sums.v_cross(p.a, q.b));
        let south_contained = !(p.a > 0 && sums.h_cross(p.a - 1, q.b) && sums.h_cross(p.a, q.b));
        if west_contained && south_contained {
            let w = sums.v_sum(p.a, q.b, p.b, budget)? + sums.h_sum(q.b, p.a, q.a, budget)?;
            if cutset_fits(w, multi_factor, diag_len) && record(&mut low_cert, box_cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
        }
        // 2. NE box-boundary multi-section cutset (high side).
        let north_contained = !(q.a < nx && sums.h_cross(q.a - 1, p.b) && sums.h_cross(q.a, p.b));
        let east_contained = !(p.b < ny && sums.v_cross(q.a, p.b - 1) && sums.v_cross(q.a, p.b));
        if north_contained && east_contained {
            let w = sums.h_sum(p.b, p.a, q.a, budget)? + sums.v_sum(q.a, q.b, p.b, budget)?;
            if cutset_fits(w, multi_factor, diag_len) && record(&mut high_cert, box_cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
        }
        // 3. West overhang S_W = [p.v_end, p.b) on x = p.x (low side, same sign I_diag = +I_W).
        let mut west_cert: Option<(CertBox, usize)> = None;
        let w_west = gy[p.b].1.abs_diff(gy[p.v_end].1);
        if cutset_fits(w_west, 1.0, diag_len)
            && sums.v_sum(p.a, q.b, p.v_end, budget)? == 0
            && sums.v_sum(q.a, p.v_end, q.b, budget)? == 0
            && let Some(b_bot) = extend_down(p.a, q.a, p.v_end.min(q.b), sums, budget)?
        {
            let cert = cert_box(p.ix, q.ix, gy[b_bot].0, p.iy);
            if record(&mut low_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            west_cert = Some((cert, b_bot));
        }
        // 4. South overhang S_S = [q.h_end, q.a) on y = q.y (low side, same sign I_diag = +I_S).
        let mut south_cert: Option<(CertBox, usize)> = None;
        let w_south = gx[q.a].1.abs_diff(gx[q.h_end].1);
        if cutset_fits(w_south, 1.0, diag_len)
            && sums.h_sum(q.b, p.a, q.h_end, budget)? == 0
            && sums.h_sum(p.b, q.h_end, p.a, budget)? == 0
            && let Some(a_left) = extend_left(q.b, p.b, q.h_end.min(p.a), sums, budget)?
        {
            let cert = cert_box(gx[a_left].0, q.ix, q.iy, p.iy);
            if record(&mut low_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            south_cert = Some((cert, a_left));
        }
        // 5. North overhang S_N = [p.a, p.h_end) on y = p.y (high side, same sign I_diag = +I_N).
        let mut north_cert: Option<(CertBox, usize)> = None;
        let w_north = gx[p.h_end].1.abs_diff(gx[p.a].1);
        if cutset_fits(w_north, 1.0, diag_len)
            && sums.h_sum(p.b, p.h_end, q.a, budget)? == 0
            && sums.h_sum(q.b, q.a, p.h_end, budget)? == 0
            && let Some(a_right) = extend_right(q.b, p.b, p.h_end.max(q.a), nx, sums, budget)?
        {
            let cert = cert_box(p.ix, gx[a_right].0, q.iy, p.iy);
            if record(&mut high_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            north_cert = Some((cert, a_right));
        }
        // 6. East overhang S_E = [q.b, q.v_end) on x = q.x (high side, same sign I_diag = +I_E).
        let mut east_cert: Option<(CertBox, usize)> = None;
        let w_east = gy[q.v_end].1.abs_diff(gy[q.b].1);
        if cutset_fits(w_east, 1.0, diag_len)
            && sums.v_sum(q.a, q.v_end, p.b, budget)? == 0
            && sums.v_sum(p.a, p.b, q.v_end, budget)? == 0
            && let Some(b_top) = extend_up(p.a, q.a, q.v_end.max(p.b), ny, sums, budget)?
        {
            let cert = cert_box(p.ix, q.ix, q.iy, gy[b_top].0);
            if record(&mut high_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            east_cert = Some((cert, b_top));
        }
        let h_pad = west_cert
            .zip(east_cert)
            .and_then(|((w, b_bot), (e, b_top))| {
                let w_rep = gy[b_top].1.abs_diff(gy[b_bot].1);
                cutset_fits(w_rep, multi_factor, diag_len).then_some(PadCert {
                    box_: cert_box(
                        w.i0.min(e.i0),
                        w.i1.max(e.i1),
                        w.j0.min(e.j0),
                        w.j1.max(e.j1),
                    ),
                    horizontal_wire: true,
                })
            });
        let v_pad = south_cert
            .zip(north_cert)
            .and_then(|((s, a_left), (n, a_right))| {
                let w_rep = gx[a_right].1.abs_diff(gx[a_left].1);
                cutset_fits(w_rep, multi_factor, diag_len).then_some(PadCert {
                    box_: cert_box(
                        s.i0.min(n.i0),
                        s.i1.max(n.i1),
                        s.j0.min(n.j0),
                        s.j1.max(n.j1),
                    ),
                    horizontal_wire: false,
                })
            });
        let pad_cert = h_pad.or(v_pad);
        Ok(PairCerts {
            pruned: false,
            low_cert,
            high_cert,
            pad_cert,
        })
    } else {
        // Rising: p = SW-out (a_p, b_p), q = NE-out (a_q, b_q), b_p < b_q.
        // 1. NW box-boundary multi-section cutset (low side).
        let west_contained = !(q.b < ny && sums.v_cross(p.a, q.b - 1) && sums.v_cross(p.a, q.b));
        let north_contained = !(p.a > 0 && sums.h_cross(p.a - 1, q.b) && sums.h_cross(p.a, q.b));
        if west_contained && north_contained {
            let w = sums.v_sum(p.a, p.b, q.b, budget)? + sums.h_sum(q.b, p.a, q.a, budget)?;
            if cutset_fits(w, multi_factor, diag_len) && record(&mut low_cert, box_cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
        }
        // 2. SE box-boundary multi-section cutset (high side).
        let south_contained = !(q.a < nx && sums.h_cross(q.a - 1, p.b) && sums.h_cross(q.a, p.b));
        let east_contained = !(p.b > 0 && sums.v_cross(q.a, p.b - 1) && sums.v_cross(q.a, p.b));
        if south_contained && east_contained {
            let w = sums.h_sum(p.b, p.a, q.a, budget)? + sums.v_sum(q.a, p.b, q.b, budget)?;
            if cutset_fits(w, multi_factor, diag_len) && record(&mut high_cert, box_cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
        }
        // 3. West overhang S_W = [p.b, p.v_end) on x = p.x (low side, same sign I_diag = +I_W).
        let mut west_cert: Option<(CertBox, usize)> = None;
        let w_west = gy[p.v_end].1.abs_diff(gy[p.b].1);
        if cutset_fits(w_west, 1.0, diag_len)
            && sums.v_sum(p.a, p.v_end, q.b, budget)? == 0
            && sums.v_sum(q.a, q.b, p.v_end, budget)? == 0
            && let Some(b_top) = extend_up(p.a, q.a, p.v_end.max(q.b), ny, sums, budget)?
        {
            let cert = cert_box(p.ix, q.ix, p.iy, gy[b_top].0);
            if record(&mut low_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            west_cert = Some((cert, b_top));
        }
        // 4. North overhang S_N = [q.h_end, q.a) on y = q.y (low side, opposite sign I_diag = -I_N).
        let mut north_cert: Option<(CertBox, usize)> = None;
        let w_north = gx[q.a].1.abs_diff(gx[q.h_end].1);
        if cutset_fits(w_north, multi_factor, diag_len)
            && sums.h_sum(q.b, p.a, q.h_end, budget)? == 0
            && sums.h_sum(p.b, q.h_end, p.a, budget)? == 0
            && let Some(a_left) = extend_left(p.b, q.b, q.h_end.min(p.a), sums, budget)?
        {
            let cert = cert_box(gx[a_left].0, q.ix, p.iy, q.iy);
            if record(&mut low_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            north_cert = Some((cert, a_left));
        }
        // 5. South overhang S_S = [p.a, p.h_end) on y = p.y (high side, opposite sign I_diag = -I_S).
        let mut south_cert: Option<(CertBox, usize)> = None;
        let w_south = gx[p.h_end].1.abs_diff(gx[p.a].1);
        if cutset_fits(w_south, multi_factor, diag_len)
            && sums.h_sum(p.b, p.h_end, q.a, budget)? == 0
            && sums.h_sum(q.b, q.a, p.h_end, budget)? == 0
            && let Some(a_right) = extend_right(p.b, q.b, p.h_end.max(q.a), nx, sums, budget)?
        {
            let cert = cert_box(p.ix, gx[a_right].0, p.iy, q.iy);
            if record(&mut high_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            south_cert = Some((cert, a_right));
        }
        // 6. East overhang S_E = [q.v_end, q.b) on x = q.x (high side, same sign I_diag = +I_E).
        let mut east_cert: Option<(CertBox, usize)> = None;
        let w_east = gy[q.b].1.abs_diff(gy[q.v_end].1);
        if cutset_fits(w_east, 1.0, diag_len)
            && sums.v_sum(q.a, p.b, q.v_end, budget)? == 0
            && sums.v_sum(p.a, q.v_end, p.b, budget)? == 0
            && let Some(b_bot) = extend_down(p.a, q.a, q.v_end.min(p.b), sums, budget)?
        {
            let cert = cert_box(p.ix, q.ix, gy[b_bot].0, q.iy);
            if record(&mut high_cert, cert, budget)? {
                return Ok(PairCerts {
                    pruned: true,
                    low_cert: None,
                    high_cert: None,
                    pad_cert: None,
                });
            }
            east_cert = Some((cert, b_bot));
        }
        let h_pad = west_cert
            .zip(east_cert)
            .and_then(|((w, b_top), (e, b_bot))| {
                let w_rep = gy[b_top].1.abs_diff(gy[b_bot].1);
                cutset_fits(w_rep, multi_factor, diag_len).then_some(PadCert {
                    box_: cert_box(
                        w.i0.min(e.i0),
                        w.i1.max(e.i1),
                        w.j0.min(e.j0),
                        w.j1.max(e.j1),
                    ),
                    horizontal_wire: true,
                })
            });
        let v_pad = north_cert
            .zip(south_cert)
            .and_then(|((n, a_left), (s, a_right))| {
                let w_rep = gx[a_right].1.abs_diff(gx[a_left].1);
                cutset_fits(w_rep, multi_factor, diag_len).then_some(PadCert {
                    box_: cert_box(
                        n.i0.min(s.i0),
                        n.i1.max(s.i1),
                        n.j0.min(s.j0),
                        n.j1.max(s.j1),
                    ),
                    horizontal_wire: false,
                })
            });
        let pad_cert = h_pad.or(v_pad);
        Ok(PairCerts {
            pruned: false,
            low_cert,
            high_cert,
            pad_cert,
        })
    }
}

/// 2D prefix sum of outside (`!cell(a, b)`) coarse-grid cells, giving `O(1)`
/// solid-box visibility checks whenever `(nx + 1) * (ny + 1) <= MOST_PREFIX_ENTRIES`.
struct EmptyGrid {
    stride: usize,
    pre: Vec<u32>,
}

impl EmptyGrid {
    fn build(
        nx: usize,
        ny: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        let stride = ny + 1;
        let entries = (nx + 1).saturating_mul(stride);
        if entries > MOST_PREFIX_ENTRIES {
            return Ok(Self {
                stride: 0,
                pre: Vec::new(),
            });
        }
        budget.take_steps(entries)?;
        let mut pre = vec![0u32; entries];
        for a in 0..nx {
            let mut row_sum = 0u32;
            let prev_row = a * stride;
            let cur_row = (a + 1) * stride;
            for b in 0..ny {
                row_sum += u32::from(!cell(a, b));
                pre[cur_row + b + 1] = pre[prev_row + b + 1] + row_sum;
            }
        }
        Ok(Self { stride, pre })
    }

    fn has_table(&self) -> bool {
        !self.pre.is_empty()
    }

    fn is_solid_box(&self, a0: usize, b0: usize, a1: usize, b1: usize) -> bool {
        if self.pre.is_empty() {
            return false;
        }
        let s = self.stride;
        let empty = self.pre[a1 * s + b1] + self.pre[a0 * s + b0]
            - self.pre[a0 * s + b1]
            - self.pre[a1 * s + b0];
        empty == 0
    }
}

/// Exact `O(L + R)` check for whether any staggered pair `(p, q)` exists with
/// `p.a < q.a` and `q.b > p.b` (`rising`) or `q.b < p.b` (`!rising`), given
/// `left` and `right` sorted ascending by `(a, b)`.
fn has_staggered_pair(
    left: &[Concave],
    right: &[Concave],
    rising: bool,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    if left.is_empty() || right.is_empty() {
        return Ok(false);
    }
    if left[0].a >= right[right.len() - 1].a {
        return Ok(false);
    }
    budget.take_steps(left.len().saturating_add(right.len()))?;
    let mut r = right.len();
    let mut extreme_b: Option<usize> = None;
    for p in left.iter().rev() {
        while r > 0 && right[r - 1].a > p.a {
            r -= 1;
            let b = right[r].b;
            extreme_b = Some(match extreme_b {
                None => b,
                Some(cur) if rising => cur.max(b),
                Some(cur) => cur.min(b),
            });
        }
        if let Some(eb) = extreme_b
            && ((rising && eb > p.b) || (!rising && eb < p.b))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Evaluates sound KCL orthogonal-cutset pruning on every strictly visible
/// diagonal pair emitted by the trapezoidal funnel, lazily building
/// `empty_grid`, `cut_tree`, and per-corner overhangs only for corners that
/// actually participate in a visible pair.
#[allow(clippy::too_many_arguments)]
fn pair_visible_pruned<F: Fn(usize, usize) -> bool>(
    traps: &TrapezoidMap,
    left: &mut [Concave],
    right: &mut [Concave],
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    cell: &F,
    cuts: &[Rect],
    empty_grid: &mut Option<EmptyGrid>,
    cut_tree: &mut Option<RectTree>,
    sums: &mut CrossingSums<'_, F>,
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let index = traps.index_direction(left, right, rising, gx, gy, budget)?;
    traps.visit_visible(&index, gx, gy, rising, budget, |li, ri, budget| {
        if empty_grid.is_none() {
            *empty_grid = Some(EmptyGrid::build(nx, ny, cell, budget)?);
        }
        if cut_tree.is_none() {
            budget.take_steps(cuts.len().saturating_add(bvh_build_steps(cuts.len())))?;
            *cut_tree = Some(RectTree::build_precharged(
                cuts.iter()
                    .enumerate()
                    .map(|(i, r)| ([r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64], i))
                    .collect(),
            ));
        }
        let eg = empty_grid.as_ref().expect("initialized");
        if left[li].h_end == usize::MAX {
            left[li].v_end = if rising {
                walk_up(left[li].a, left[li].b, ny, cell, eg, budget)?
            } else {
                walk_down(left[li].a, left[li].b, cell, eg, budget)?
            };
            left[li].h_end = walk_right(left[li].a, left[li].b, nx, cell, eg, budget)?;
        }
        if right[ri].h_end == usize::MAX {
            right[ri].v_end = if rising {
                walk_down(right[ri].a, right[ri].b, cell, eg, budget)?
            } else {
                walk_up(right[ri].a, right[ri].b, ny, cell, eg, budget)?
            };
            right[ri].h_end = walk_left(right[ri].a, right[ri].b, cell, eg, budget)?;
        }
        let p = left[li];
        let q = right[ri];
        let certs = pair_certificates(
            p,
            q,
            rising,
            gx,
            gy,
            xs,
            ys,
            sums,
            cut_tree.as_ref().expect("initialized"),
            extra_obstacles,
            multi_factor,
            budget,
        )?;
        if !certs.pruned {
            budget.take_raw_diagonal()?;
            found.push(DiagonalCut {
                ap: p.a,
                bp: p.b,
                aq: q.a,
                bq: q.b,
                ip: p.ix,
                jp: p.iy,
                iq: q.ix,
                jq: q.iy,
                x0: p.x,
                y0: p.y,
                x1: q.x,
                y1: q.y,
                rising,
                low_cert: certs.low_cert,
                high_cert: certs.high_cert,
                pad_cert: certs.pad_cert,
            });
        }
        Ok(())
    })
}

/// Reference brute-force strict-interior visibility check on the exact integer
/// union of `rects`, for test verification against [`TrapezoidMap::visit_visible`].
#[cfg(test)]
pub(crate) fn brute_force_visible_diagonals(
    rects: &[Rect],
    _size: f64,
    _aspect: f64,
) -> Vec<(i64, i64, i64, i64, bool)> {
    let mut ex: Vec<i64> = Vec::new();
    let mut ey: Vec<i64> = Vec::new();
    for r in rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            ey.push(r.y0);
            ey.push(r.y1);
        }
    }
    ex.sort_unstable();
    ex.dedup();
    ey.sort_unstable();
    ey.dedup();
    if ex.len() < 3 || ey.len() < 3 {
        return Vec::new();
    }
    let (nx, ny) = (ex.len() - 1, ey.len() - 1);
    let mut inside = vec![false; nx * ny];
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        let i0 = ex.binary_search(&r.x0).expect("x0");
        let i1 = ex.binary_search(&r.x1).expect("x1");
        let j0 = ey.binary_search(&r.y0).expect("y0");
        let j1 = ey.binary_search(&r.y1).expect("y1");
        for i in i0..i1 {
            for j in j0..j1 {
                inside[i * ny + j] = true;
            }
        }
    }
    let gx: Vec<(usize, i128)> = ex
        .iter()
        .enumerate()
        .map(|(a, &x)| (a, i128::from(x)))
        .collect();
    let gy: Vec<(usize, i128)> = ey
        .iter()
        .enumerate()
        .map(|(b, &y)| (b, i128::from(y)))
        .collect();
    let cell = |a: usize, b: usize| -> bool { inside[a * ny + b] };
    let mut nw = Vec::new();
    let mut se = Vec::new();
    let mut sw = Vec::new();
    let mut ne = Vec::new();
    for a in 1..nx {
        for b in 1..ny {
            let (c_sw, c_se, c_nw, c_ne) = (
                cell(a - 1, b - 1),
                cell(a, b - 1),
                cell(a - 1, b),
                cell(a, b),
            );
            if !c_nw && c_sw && c_se && c_ne {
                nw.push((a, b));
            } else if !c_se && c_sw && c_nw && c_ne {
                se.push((a, b));
            } else if !c_sw && c_se && c_nw && c_ne {
                sw.push((a, b));
            } else if !c_ne && c_sw && c_se && c_nw {
                ne.push((a, b));
            }
        }
    }
    let mut out = Vec::new();
    for &(a0, b0) in &nw {
        for &(a1, b1) in &se {
            if a0 < a1 && b0 > b1 && visible_falling(&gx, &gy, &cell, a0, b0, a1, b1) {
                out.push((ex[a0], ey[b0], ex[a1], ey[b1], false));
            }
        }
    }
    for &(a0, b0) in &sw {
        for &(a1, b1) in &ne {
            if a0 < a1 && b0 < b1 && visible_rising(&gx, &gy, &cell, a0, b0, a1, b1) {
                out.push((ex[a0], ey[b0], ex[a1], ey[b1], true));
            }
        }
    }
    out.sort_unstable();
    out
}

/// Whether the open segment from `(a0, b0)` to `(a1, b1)` (`a0 < a1`,
/// `b0 > b1`) lies strictly inside the union on the edge grid.
#[cfg(test)]
fn visible_falling(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    cell: &impl Fn(usize, usize) -> bool,
    a0: usize,
    b0: usize,
    a1: usize,
    b1: usize,
) -> bool {
    let (x0, y0) = (gx[a0].1, gy[b0].1);
    let dx = gx[a1].1.abs_diff(x0);
    let dy = y0.abs_diff(gy[b1].1);
    let (mut i, mut j) = (a0, b0 - 1);
    while i < a1 - 1 || j > b1 {
        let lhs = mul_u65_u65(gx[i + 1].1.abs_diff(x0), dy);
        let rhs = mul_u65_u65(y0.abs_diff(gy[j].1), dx);
        match lhs.cmp(&rhs) {
            Ordering::Less => {
                i += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Greater => {
                j -= 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Equal => {
                if !cell(i + 1, j) || !cell(i, j - 1) || !cell(i + 1, j - 1) {
                    return false;
                }
                i += 1;
                j -= 1;
            }
        }
    }
    true
}

/// Whether the open segment from `(a0, b0)` to `(a1, b1)` (`a0 < a1`,
/// `b0 < b1`) lies strictly inside the union on the edge grid.
#[cfg(test)]
fn visible_rising(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    cell: &impl Fn(usize, usize) -> bool,
    a0: usize,
    b0: usize,
    a1: usize,
    b1: usize,
) -> bool {
    let (x0, y0) = (gx[a0].1, gy[b0].1);
    let dx = gx[a1].1.abs_diff(x0);
    let dy = gy[b1].1.abs_diff(y0);
    let (mut i, mut j) = (a0, b0);
    while i < a1 - 1 || j < b1 - 1 {
        let lhs = mul_u65_u65(gx[i + 1].1.abs_diff(x0), dy);
        let rhs = mul_u65_u65(gy[j + 1].1.abs_diff(y0), dx);
        match lhs.cmp(&rhs) {
            Ordering::Less => {
                i += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Greater => {
                j += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Equal => {
                if !cell(i + 1, j) || !cell(i, j + 1) || !cell(i + 1, j + 1) {
                    return false;
                }
                i += 1;
                j += 1;
            }
        }
    }
    true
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
fn min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// Python's `max` of two floats: the first unless the second is greater.
fn max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}
