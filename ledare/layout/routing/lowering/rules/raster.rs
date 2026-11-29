// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays' rule's raster (decisions/routing.md, "Where the
//! lowering's cuts, with those drawn before the routing, make a cluster
//! ..."): cuts closed as the PDK's decks close them, grown, merged and
//! shrunk back on the grid that their coordinates share ([`closing`]), by
//! filters of the least and the greatest along an axis with zeros beyond
//! the edge, as SciPy's `minimum_filter1d` and `maximum_filter1d`, and the
//! four-connected clusters, numbered in the order that a scan in C order
//! meets them, as SciPy's `label`; the test of a cluster's narrow parts
//! ([`narrow`]); and the opening that keeps a cluster's cores
//! ([`opened`]). A grid is stored as NumPy stores an array of shape
//! (width, height), indexed by x and then y, in C order.
//!
//! A cut's coordinates are i64, and what the closing derives of them, the
//! grid's origin, its step and its size, i128, as its margin may take them
//! past 64 bits (proposals/done/lowering_in_rust.md, "Exactness"); the
//! crate's overflow checks make an overflow panic rather than wrap.
//! Division rounds down (floors) and the step is a greatest common divisor,
//! both `exact`'s: a raster's size, which [`held`] reads before a half
//! below 0 is refused, may be below 0.

use std::collections::VecDeque;
use std::ops::Range;

use exact::{floor_div_wide, gcd_wide};
use geometry::Rect;

/// A raster of `width` by `height` squares, indexed by x and then y and
/// stored as NumPy stores an array of shape (width, height) in C order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid<T> {
    width: usize,
    height: usize,
    cells: Vec<T>,
}

impl<T: Copy + Default> Grid<T> {
    /// A grid of zeros, as `np.zeros`.
    pub fn new(width: usize, height: usize) -> Grid<T> {
        let cells = width.checked_mul(height).expect("a grid's squares");
        Grid {
            width,
            height,
            cells: vec![T::default(); cells],
        }
    }

    /// The grid of `rows`, each a line of squares along y at one x.
    pub fn from_rows(rows: &[Vec<T>]) -> Grid<T> {
        let height = rows.first().map_or(0, Vec::len);
        assert!(rows.iter().all(|row| row.len() == height), "rows alike");
        Grid {
            width: rows.len(),
            height,
            cells: rows.concat(),
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn get(&self, x: usize, y: usize) -> T {
        assert!(x < self.width && y < self.height, "({x}, {y})");
        self.cells[x * self.height + y]
    }

    pub fn set(&mut self, x: usize, y: usize, value: T) {
        assert!(x < self.width && y < self.height, "({x}, {y})");
        self.cells[x * self.height + y] = value;
    }

    /// The squares in C order, by x and then y.
    pub fn cells(&self) -> &[T] {
        &self.cells
    }

    /// Each square mapped, as NumPy's elementwise operations.
    pub fn map<U: Copy + Default>(&self, f: impl Fn(T) -> U) -> Grid<U> {
        Grid {
            width: self.width,
            height: self.height,
            cells: self.cells.iter().map(|&v| f(v)).collect(),
        }
    }
}

/// SciPy's `minimum_filter1d(grid, size, axis, mode="constant")`: each
/// square the least of the `size` squares along `axis` centred on it, a
/// zero standing beyond the edge. `size` is odd, and it panics on an even
/// one: SciPy's even window reaches a square further towards the lower
/// indices than the higher, which no caller asks for, as the closing's and
/// the opening's windows are `2 * k + 1` squares.
pub fn minimum_filter1d(grid: &Grid<u8>, size: usize, axis: usize) -> Grid<u8> {
    filtered(grid, size, axis, |a, b| a <= b)
}

/// SciPy's `maximum_filter1d(grid, size, axis, mode="constant")`, the
/// greatest, a zero standing beyond the edge; of an odd `size` alone, as
/// [`minimum_filter1d`].
pub fn maximum_filter1d(grid: &Grid<u8>, size: usize, axis: usize) -> Grid<u8> {
    filtered(grid, size, axis, |a, b| a >= b)
}

/// The extreme of each window of `size` squares along `axis`, centred, by
/// `keeps(a, b)`, whether `a` is as extreme as `b`: a window's extreme
/// kept at the front of a queue of the squares that a later one could
/// still be, one pass a line.
fn filtered(grid: &Grid<u8>, size: usize, axis: usize, keeps: impl Fn(u8, u8) -> bool) -> Grid<u8> {
    assert!(size % 2 == 1, "an odd size, {size}");
    assert!(axis < 2, "axis {axis}");
    let half = size / 2;
    let (lines, length) = if axis == 0 {
        (grid.height, grid.width)
    } else {
        (grid.width, grid.height)
    };
    let at = |line: usize, i: usize| {
        if axis == 0 { (i, line) } else { (line, i) }
    };
    let mut out = Grid::new(grid.width, grid.height);
    for line in 0..lines {
        // The line with `half` zeros either side, its squares numbered
        // from the first zero: `value(j)`.
        let value = |j: usize| {
            if j < half || j >= half + length {
                0
            } else {
                let (x, y) = at(line, j - half);
                grid.get(x, y)
            }
        };
        let mut queue: VecDeque<usize> = VecDeque::new();
        for j in 0..length + 2 * half {
            let v = value(j);
            while queue.back().is_some_and(|&b| keeps(v, value(b))) {
                queue.pop_back();
            }
            queue.push_back(j);
            if j + 1 >= size {
                // The window of squares j + 1 - size to j, centred on the
                // line's square j - 2 * half.
                let start = j + 1 - size;
                while queue.front().is_some_and(|&f| f < start) {
                    queue.pop_front();
                }
                let (x, y) = at(line, start);
                out.set(x, y, value(*queue.front().expect("a square")));
            }
        }
    }
    out
}

/// SciPy's `label(grid)`: the four-connected clusters of the squares that
/// aren't 0, each numbered from 1 in the order that a scan in C order, by
/// x and then y, meets its first square, 0 where none is; and how many.
pub fn label(grid: &Grid<u8>) -> (Grid<u32>, u32) {
    let mut labels: Grid<u32> = Grid::new(grid.width, grid.height);
    let mut count = 0_u32;
    let mut queue = VecDeque::new();
    for x in 0..grid.width {
        for y in 0..grid.height {
            if grid.get(x, y) == 0 || labels.get(x, y) != 0 {
                continue;
            }
            count += 1;
            labels.set(x, y, count);
            queue.push_back((x, y));
            while let Some((x, y)) = queue.pop_front() {
                let neighbours = [
                    x.checked_sub(1).map(|x| (x, y)),
                    (x + 1 < grid.width).then_some((x + 1, y)),
                    y.checked_sub(1).map(|y| (x, y)),
                    (y + 1 < grid.height).then_some((x, y + 1)),
                ];
                for (u, v) in neighbours.into_iter().flatten() {
                    if grid.get(u, v) != 0 && labels.get(u, v) == 0 {
                        labels.set(u, v, count);
                        queue.push_back((u, v));
                    }
                }
            }
        }
    }
    (labels, count)
}

/// Cuts closed as the decks close them ([`closing`]): the clusters,
/// numbered from 1 on the grid's squares, 0 where none is; each cut's
/// cluster, numbered from 0; the grid's origin and its step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Closing {
    pub labels: Grid<u32>,
    pub of: Vec<usize>,
    /// The grid's origin and step, exact past 64 bits, as the closing's
    /// margin of twice `half` may take them beyond a cut's own edges.
    pub x0: i128,
    pub y0: i128,
    pub step: i128,
}

/// The most squares that a closing's raster takes: a raster past them is
/// refused before it is built, as its size follows the arrays' reach
/// against the grid that the cuts share, not the cuts' count
/// (decisions/routing.md, "The lowering's requests and its results
/// ... are messages ...").
pub const MOST_SQUARES: i128 = 1_000_000_000;

/// A closing's raster past [`MOST_SQUARES`], which [`closing`] refuses to
/// build: its squares along x and along y, and their side, exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unbounded {
    pub width: i128,
    pub height: i128,
    pub step: i128,
}

/// Why [`closing`] builds no raster: past [`MOST_SQUARES`] squares
/// ([`held`]), or of cuts grown by a half below 0, which would shrink them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unbounded(Unbounded),
    BelowZero,
}

/// A raster of `width` by `height` squares of `step`, refused where it has
/// more than [`MOST_SQUARES`] squares; a product past 128 bits is past them
/// too.
pub fn held(width: i128, height: i128, step: i128) -> Result<(), Unbounded> {
    if width.checked_mul(height).is_none_or(|n| n > MOST_SQUARES) {
        return Err(Unbounded {
            width,
            height,
            step,
        });
    }
    Ok(())
}

impl Closing {
    /// The grid's squares that `r`, one of the rectangles closed, covers,
    /// along x and along y.
    pub fn squares(&self, r: &Rect) -> (Range<usize>, Range<usize>) {
        let square = |v: i64, origin: i128| {
            usize::try_from(floor_div_wide(i128::from(v) - origin, self.step))
                .expect("a square of the grid")
        };
        (
            square(r.x0, self.x0)..square(r.x1, self.x0),
            square(r.y0, self.y0)..square(r.y1, self.y0),
        )
    }
}

/// `rects` grown by `half` each way, merged and shrunk back by as much: a
/// morphological closing, computed on the grid that their coordinates,
/// `half` and `lengths` share, where a cut is joined to another across a
/// gap of at most twice `half` that they face, or through what other cuts'
/// grown squares fill between them, but not where their grown squares
/// meet only at a corner. Refused where the raster would have more than
/// [`MOST_SQUARES`] squares, before it is built. A `half` below 0 is refused
/// first: it defines no growth, so its computed dimensions would not count
/// raster squares. For a nonnegative half, panics on no rectangles: its
/// callers close a cluster's cuts, one at least.
pub fn closing(rects: &[Rect], half: i64, lengths: &[i64]) -> Result<Closing, Refused> {
    if half < 0 {
        return Err(Refused::BelowZero);
    }
    // In i128: the margin may take the grid past a cut's 64-bit edges.
    let edges = |r: &Rect| [r.x0, r.y0, r.x1, r.y1].map(i128::from);
    let half = i128::from(half);
    let x0 = rects
        .iter()
        .map(|r| edges(r)[0])
        .min()
        .expect("cuts to close")
        - 2 * half;
    let y0 = rects
        .iter()
        .map(|r| edges(r)[1])
        .min()
        .expect("cuts to close")
        - 2 * half;
    let step = rects
        .iter()
        .flat_map(|r| {
            let [a, b, c, d] = edges(r);
            [a - x0, b - y0, c - x0, d - y0]
        })
        .fold(
            lengths.iter().fold(half, |a, &b| gcd_wide(a, b.into())),
            gcd_wide,
        );
    let width = floor_div_wide(
        rects.iter().map(|r| edges(r)[2]).max().expect("cuts") + 2 * half - x0,
        step,
    );
    let height = floor_div_wide(
        rects.iter().map(|r| edges(r)[3]).max().expect("cuts") + 2 * half - y0,
        step,
    );
    held(width, height, step).map_err(Refused::Unbounded)?;
    let squares = |v: i128| usize::try_from(floor_div_wide(v, step)).expect("a square of the grid");
    let to_usize = |v: i128| usize::try_from(v).expect("a square of the grid");
    let mut grown: Grid<u8> = Grid::new(to_usize(width), to_usize(height));
    let k = squares(half);
    for r in rects {
        let [rx0, ry0, rx1, ry1] = edges(r);
        for x in squares(rx0 - x0) - k..squares(rx1 - x0) + k {
            for y in squares(ry0 - y0) - k..squares(ry1 - y0) + k {
                grown.set(x, y, 1);
            }
        }
    }
    let shrunk = minimum_filter1d(&grown, 2 * k + 1, 0);
    let shrunk = minimum_filter1d(&shrunk, 2 * k + 1, 1);
    let (labels, _) = label(&shrunk);
    let of = rects
        .iter()
        .map(|r| {
            let [rx0, ry0, _, _] = edges(r);
            let cluster = labels.get(squares(rx0 - x0), squares(ry0 - y0));
            usize::try_from(cluster).expect("a cluster") - 1
        })
        .collect();
    Ok(Closing {
        labels,
        of,
        x0,
        y0,
        step,
    })
}

/// Which of the clusters that growing `rects` by `half` each way, merging
/// them and shrinking them back by as much makes each of them stands in,
/// numbered from 0 ([`closing`]), refused as it refuses.
pub fn closed(rects: &[Rect], half: i64) -> Result<Vec<usize>, Refused> {
    Ok(closing(rects, half, &[])?.of)
}

/// Whether `cluster`, a closed cluster's squares on its grid, has a part
/// narrower than `width` squares as a width check with projection limits
/// reads one: two of its edges, on either side of its inside, nearer than
/// `width` and facing each other along `width` or more.
pub fn narrow(cluster: &Grid<bool>, width: i64) -> bool {
    let (w, h) = (cluster.width, cluster.height);
    narrow_along(w, h, |x, y| cluster.get(x, y), width)
        || narrow_along(h, w, |x, y| cluster.get(y, x), width)
}

/// [`narrow`] across the lines along y of a mask `w` by `h` squares:
/// where along each line the inside starts and ends, and the runs of
/// lines along x that start or end it at one place.
fn narrow_along(w: usize, h: usize, inside: impl Fn(usize, usize) -> bool, width: i64) -> bool {
    // The mask with a square outside it either side along y, as NumPy's
    // `pad`: `filled(x, j)` for j from 0 to h + 1.
    let filled = |x: usize, j: usize| j >= 1 && j <= h && inside(x, j - 1);
    // Each edge: where along y it stands, as a place between squares, and
    // the run of lines along x, from the first to past the last, that it
    // bounds.
    let mut starts: Vec<(i64, i64, i64)> = Vec::new();
    let mut ends: Vec<(i64, i64, i64)> = Vec::new();
    for (edges, rising) in [(&mut starts, true), (&mut ends, false)] {
        for at in 0..=h {
            let edge = |x: usize| {
                if rising {
                    filled(x, at + 1) && !filled(x, at)
                } else {
                    filled(x, at) && !filled(x, at + 1)
                }
            };
            let mut x = 0;
            while x < w {
                if edge(x) {
                    let first = x;
                    while x < w && edge(x) {
                        x += 1;
                    }
                    edges.push((index(at), index(first), index(x)));
                } else {
                    x += 1;
                }
            }
        }
    }
    starts.iter().any(|&(low, a0, a1)| {
        ends.iter().any(|&(high, b0, b1)| {
            0 < high - low && high - low < width && a1.min(b1) - a0.max(b0) >= width
        })
    })
}

/// What an opening by a square `2 * k + 1` squares across keeps of `mask`:
/// its least along x, then along y, then its greatest along x, then along
/// y, a zero standing beyond the edge, as the decks' reading keeps a
/// cluster's cores (array_rule's `decks`).
pub fn opened(mask: &Grid<u8>, k: usize) -> Grid<u8> {
    let size = 2 * k + 1;
    let kept = minimum_filter1d(mask, size, 0);
    let kept = minimum_filter1d(&kept, size, 1);
    let kept = maximum_filter1d(&kept, size, 0);
    maximum_filter1d(&kept, size, 1)
}

/// Whether any of `squares` of `grid` isn't 0, as NumPy's `any` of a
/// slice.
pub fn any_of(grid: &Grid<u8>, squares: &(Range<usize>, Range<usize>)) -> bool {
    squares
        .0
        .clone()
        .any(|x| squares.1.clone().any(|y| grid.get(x, y) != 0))
}

/// An index as a signed number, as the narrow parts' test subtracts
/// indices; a grid's index holds in 63 bits.
fn index(i: usize) -> i64 {
    i64::try_from(i).expect("an index of 63 bits")
}

#[cfg(test)]
#[path = "raster_tests.rs"]
mod tests;
