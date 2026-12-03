// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mesh of a piece of a net's metal on a layer (mesh.py's `meshed` and
//! `Mesh`): the union of its shapes as cells on the grid of the lines
//! through every shape's edge and every edge of the cuts that join it to
//! another layer, refined within bounds of size and aspect; the faces
//! between neighbouring cells; and the cross-sections, the runs of faces
//! along each grid line from edge to edge of the union. Each float is the
//! one that mesh.py computed: its ints' arithmetic exact, each division of
//! two ints correctly rounded, and each float operation in its order.
//!
//! Where mesh.py's arithmetic raised, the mesh raises as it did (`Raised`):
//! a count of lines or cells that isn't finite, as `math.ceil` refused it,
//! where coordinates past 2^53 nm round two grid lines to one float; and a
//! size of zero. Where mesh.py would have counted on until memory ran out,
//! the mesh refuses a count past its bounds (`MOST_LINES`, `MOST_CELLS`,
//! `MOST_BLOCKS`) before it allocates, with a MemoryError.

use std::collections::BTreeMap;

use geometry::Rect;

use crate::Raised;

/// The most grid lines along an axis of a mesh.
pub const MOST_LINES: usize = 1 << 24;

/// The most cells of the meshes of a cell, all its nets' together: some 37
/// times the largest network of any block (445,914 nodes).
pub const MOST_CELLS: usize = 1 << 24;

/// The most rectangles of a mesh's grid, which it marks inside the union
/// or not, a byte each.
pub const MOST_BLOCKS: usize = 1 << 28;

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

/// A cross-section's run: its line's axis and place, its span, and its
/// faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub axis: Axis,
    pub at: f64,
    pub low: f64,
    pub high: f64,
    pub faces: Vec<usize>,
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

/// `meshed`: the mesh of the union of `rects`, the edges of `cuts`, the
/// cuts that join it to another layer, among its grid lines, of at most
/// `most` cells. Raises as `lines` does; an OverflowError or a ValueError
/// where a grid rectangle's count of cells isn't finite, as `math.ceil`
/// raised where two lines round to one float; an OverflowError of the
/// crate's own where the lines fall, past 2^60 nm, where mesh.py meshed
/// cells of other rectangles; a ValueError for a negative `aspect`, which
/// no caller passes, after the size's errors, which keep the Python's
/// precedence; and a MemoryError for a grid of more than `MOST_BLOCKS`
/// rectangles or more than `most` cells. Every count is made before what
/// it counts: the lines' and their product before any line, and the
/// cells' before any cell.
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
    let spans = |along_x: bool, of: &[Rect]| -> Vec<(i64, i64)> {
        of.iter()
            .map(|r| if along_x { (r.x0, r.x1) } else { (r.y0, r.y1) })
            .collect()
    };
    let x_edges = edges(&spans(true, rects), &spans(true, cuts));
    let y_edges = edges(&spans(false, rects), &spans(false, cuts));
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
    for r in rects {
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
    drop(inside);
    let mut mesh = Mesh {
        xs,
        ys,
        cells: Vec::with_capacity(cells as usize),
        ..Mesh::default()
    };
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
    }
    // The runs of faces along each grid line, by (axis, line).
    let mut runs: BTreeMap<(Axis, usize), Vec<Along>> = BTreeMap::new();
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
            add_overlaps(
                &mut mesh,
                &left,
                &right_cells,
                gap,
                with_sections.then_some((&mut runs, (Axis::X, i + 1))),
            );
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
            add_overlaps(
                &mut mesh,
                &lower,
                &upper,
                gap,
                with_sections.then_some((&mut runs, (Axis::Y, j + 1))),
            );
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
    Ok(mesh)
}

fn run(axis: Axis, at: f64, span: &[(f64, f64, usize)]) -> Run {
    Run {
        axis,
        at,
        low: span[0].0,
        high: span[span.len() - 1].1,
        faces: span.iter().map(|f| f.2).collect(),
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
