// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metal that a placer draws over a block, as the generator is given it
//! (pruned.rs): exact rectangles, in integers, of a region that depends on
//! what the metal covers alone, not on how it was drawn.
//!
//! Each polygon gives its vertical edges within a box (`Shapes::add`): a
//! rectilinear one, each edge cut to the box's ys, one left of the box moved
//! to its left side, one right of it left out, as they wind the box's
//! columns; one with an edge aslant, the two sides of its own box cut to the
//! box, which covers more than it. Each polygon is turned anticlockwise
//! first, so that its edges wind its inside positively whichever way it was
//! drawn. The union of all the edges' polygons covers, at each point, what
//! they wind there other than zero, the nonzero rule (`Shapes::union`). It
//! is given as its runs carried up while they stay the same: at each y, the
//! maximal runs along x that it covers, each a rectangle from the y where
//! that run, the same ends, begins to the y where it ends or changes.
//!
//! A polygon winds nothing outside the stretch of x between its first edge
//! and its last, so the polygons fall into clusters whose stretches meet or
//! overlap, apart from each other by columns that nothing covers, and each
//! cluster is swept alone, its runs those of the whole union there. One
//! sweep in y does a cluster, its edges ordered by where they begin and by
//! where they end: a segment tree over its edges' columns keeps each
//! column's winding, as additions to a range with the least and the most
//! winding of each node, and at each y the runs are recomputed only about
//! the columns whose winding changes there and the runs that touch them,
//! the old and the new runs of each such stretch matched in one pass along
//! x. So the work is of the order of the edges and the runs met, each times
//! the log of a cluster's edges: nothing is made of a polygon but its
//! edges, and disjoint wires give a rectangle each, however their ends
//! stagger.
//!
//! The union's parts are its rectangles joined along their edges (`parts`).

use std::collections::BTreeMap;

use crate::BoxNm;
use crate::mirrored::Rect;

#[cfg(test)]
#[path = "region_rects_tests.rs"]
mod tests;

/// A vertical edge of a polygon turned anticlockwise, within a box: its x,
/// the ys from and to which it runs, and whether it runs up, as a polygon's
/// right side does, or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) x: i64,
    pub(crate) y0: i64,
    pub(crate) y1: i64,
    pub(crate) up: bool,
}

impl Edge {
    /// What the edge adds to the winding of each column right of it: one
    /// less where it runs up, one more where it runs down.
    fn winds(self) -> i32 {
        if self.up { -1 } else { 1 }
    }
}

/// Twice the area of `points`, a polygon's, positive where it turns
/// anticlockwise.
fn twice_area(points: &[(i64, i64)]) -> i128 {
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum()
}

/// The vertical edges of `rect`, turning anticlockwise, into `found`.
fn rect_edges(rect: Rect, found: &mut Vec<Edge>) {
    if rect.x0 < rect.x1 && rect.y0 < rect.y1 {
        found.push(Edge {
            x: rect.x0,
            y0: rect.y0,
            y1: rect.y1,
            up: false,
        });
        found.push(Edge {
            x: rect.x1,
            y0: rect.y0,
            y1: rect.y1,
            up: true,
        });
    }
}

/// Polygons as the sweep reads them (the module's documentation): their
/// vertical edges, and of each polygon the stretch of x in which it may wind
/// something and where its edges start among them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shapes {
    edges: Vec<Edge>,
    polygons: Vec<(i64, i64, usize)>,
}

impl Shapes {
    /// How many edges the shapes hold, which the benchmark reports.
    #[cfg(test)]
    pub(crate) fn edges(&self) -> usize {
        self.edges.len()
    }

    /// The vertical edges of `points`, a polygon's, as they wind the columns
    /// of the box `box_nm`: of a rectilinear polygon, turned anticlockwise,
    /// each edge cut to the box's ys, one left of the box at the box's left
    /// side, one at or right of its right side left out; of one with an edge
    /// aslant, those of its own box cut to the box.
    pub(crate) fn add(&mut self, points: &[(i64, i64)], box_nm: BoxNm) {
        let (bx0, by0, bx1, by1) = box_nm;
        let n = points.len();
        let rectilinear = n >= 4
            && (0..n).all(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a.0 == b.0 || a.1 == b.1
            });
        let around = Rect::around(points);
        if !rectilinear {
            self.add_rect(Rect {
                x0: around.x0.max(bx0),
                y0: around.y0.max(by0),
                x1: around.x1.min(bx1),
                y1: around.y1.min(by1),
            });
            return;
        }
        let start = self.edges.len();
        let reversed = twice_area(points) < 0;
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            if a.0 != b.0 || a.1 == b.1 || a.0 >= bx1 {
                continue;
            }
            let (y0, y1) = (a.1.min(b.1).max(by0), a.1.max(b.1).min(by1));
            if y0 < y1 {
                self.edges.push(Edge {
                    x: a.0.max(bx0),
                    y0,
                    y1,
                    up: (b.1 > a.1) != reversed,
                });
            }
        }
        if let Some(x0) = self.edges[start..].iter().map(|e| e.x).min() {
            self.polygons.push((x0, around.x1.min(bx1), start));
        }
    }

    /// The vertical edges of `rect`, turning anticlockwise.
    fn add_rect(&mut self, rect: Rect) {
        if rect.x0 < rect.x1 && rect.y0 < rect.y1 {
            self.polygons.push((rect.x0, rect.x1, self.edges.len()));
            rect_edges(rect, &mut self.edges);
        }
    }

    /// What the shapes wind other than zero, as its runs carried up while
    /// they stay the same (the module's documentation), sorted by their
    /// bottoms and then their lefts: a decomposition that depends on what is
    /// covered alone.
    pub(crate) fn union(&self) -> Vec<Rect> {
        let mut order: Vec<usize> = (0..self.polygons.len()).collect();
        order.sort_unstable_by_key(|&k| self.polygons[k].0);
        let edges_of = |k: usize| {
            let end = self.polygons.get(k + 1).map_or(self.edges.len(), |p| p.2);
            &self.edges[self.polygons[k].2..end]
        };
        let mut found = Vec::new();
        let mut cluster: Vec<Edge> = Vec::new();
        let mut at = 0;
        while at < order.len() {
            let (x0, mut x1, _) = self.polygons[order[at]];
            cluster.clear();
            while at < order.len() && self.polygons[order[at]].0 <= x1 {
                x1 = x1.max(self.polygons[order[at]].1);
                cluster.extend_from_slice(edges_of(order[at]));
                at += 1;
            }
            sweep(&mut cluster, (x0, x1), &mut found);
        }
        found.sort_unstable_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
        found
    }
}

/// The winding of each column of a sweep, `[xs[k], xs[k + 1])`, in a
/// segment tree: of each node, what is added to its whole range, and the
/// least and the most winding under it, its own addition among them but not
/// its ancestors'.
struct Winding {
    add: Vec<i32>,
    least: Vec<i32>,
    most: Vec<i32>,
}

impl Winding {
    fn new(cells: usize) -> Winding {
        let size = 2 * cells.next_power_of_two().max(1);
        Winding {
            add: vec![0; size],
            least: vec![0; size],
            most: vec![0; size],
        }
    }

    /// `delta` added to the winding of columns `[from, to)`.
    fn add(
        &mut self,
        node: usize,
        (lo, hi): (usize, usize),
        (from, to): (usize, usize),
        delta: i32,
    ) {
        if to <= lo || hi <= from {
            return;
        }
        if from <= lo && hi <= to {
            self.add[node] += delta;
            self.least[node] += delta;
            self.most[node] += delta;
            return;
        }
        let mid = (lo + hi) / 2;
        let (l, r) = (2 * node, 2 * node + 1);
        self.add(l, (lo, mid), (from, to), delta);
        self.add(r, (mid, hi), (from, to), delta);
        self.least[node] = self.add[node] + self.least[l].min(self.least[r]);
        self.most[node] = self.add[node] + self.most[l].max(self.most[r]);
    }

    /// Into `out`, the runs of columns within `[from, to)` that are wound
    /// other than zero, from the left, each as long as it runs there;
    /// `above` what the node's ancestors add.
    fn runs(
        &self,
        node: usize,
        (lo, hi): (usize, usize),
        (from, to): (usize, usize),
        above: i32,
        out: &mut Vec<(usize, usize)>,
    ) {
        if to <= lo || hi <= from {
            return;
        }
        let (least, most) = (self.least[node] + above, self.most[node] + above);
        if least == 0 && most == 0 {
            return;
        }
        if least > 0 || most < 0 {
            let (a, b) = (lo.max(from), hi.min(to));
            match out.last_mut() {
                Some(run) if run.1 == a => run.1 = b,
                _ => out.push((a, b)),
            }
            return;
        }
        let mid = (lo + hi) / 2;
        let above = above + self.add[node];
        self.runs(2 * node, (lo, mid), (from, to), above, out);
        self.runs(2 * node + 1, (mid, hi), (from, to), above, out);
    }
}

/// The union of `rects` (`Shapes::union`).
pub(crate) fn union(rects: &[Rect]) -> Vec<Rect> {
    let mut shapes = Shapes::default();
    for &rect in rects {
        shapes.add_rect(rect);
    }
    shapes.union()
}

/// Into `found`, what `edges`, a cluster's within the columns from `x0` to
/// `x1`, wind other than zero there, as its runs carried up while they stay
/// the same (the module's documentation); the edges sorted by where they
/// begin.
fn sweep(edges: &mut [Edge], (x0, x1): (i64, i64), found: &mut Vec<Rect>) {
    let mut xs: Vec<i64> = edges.iter().map(|e| e.x).chain([x0, x1]).collect();
    xs.sort_unstable();
    xs.dedup();
    let column = |x: i64| xs.binary_search(&x).expect("an edge's x");
    let (first, last) = (column(x0), column(x1));
    let cells = xs.len() - 1;
    let all = (0, cells.next_power_of_two().max(1));
    edges.sort_unstable_by_key(|e| e.y0);
    let mut ends: Vec<u32> = (0..edges.len() as u32).collect();
    ends.sort_unstable_by_key(|&k| edges[k as usize].y1);
    let mut winding = Winding::new(cells);
    // The runs now open, by their first column: their last and the y where
    // they began.
    let mut open: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    let (mut b, mut e) = (0, 0);
    let mut changes: Vec<(usize, i32)> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut old: Vec<(usize, usize, i64)> = Vec::new();
    let mut new: Vec<(usize, usize)> = Vec::new();
    while b < edges.len() || e < ends.len() {
        let y = match (edges.get(b), ends.get(e)) {
            (Some(p), Some(&q)) => p.y0.min(edges[q as usize].y1),
            (Some(p), None) => p.y0,
            (None, Some(&q)) => edges[q as usize].y1,
            (None, None) => unreachable!("an edge left"),
        };
        // What changes at y: each edge that begins winds the columns right
        // of it, each that ends no longer does.
        changes.clear();
        while e < ends.len() && edges[ends[e] as usize].y1 == y {
            let edge = edges[ends[e] as usize];
            changes.push((column(edge.x), -edge.winds()));
            e += 1;
        }
        while b < edges.len() && edges[b].y0 == y {
            changes.push((column(edges[b].x), edges[b].winds()));
            b += 1;
        }
        changes.sort_unstable();
        // The columns whose winding changes, as stretches.
        spans.clear();
        let mut sum = 0;
        for k in 0..changes.len() {
            sum += changes[k].1;
            let from = changes[k].0;
            let to = changes.get(k + 1).map_or(cells, |next| next.0);
            if sum != 0 && from < to {
                winding.add(1, all, (from, to), sum);
                match spans.last_mut() {
                    Some(span) if span.1 == from => span.1 = to,
                    _ => spans.push((from, to)),
                }
            }
        }
        // Each stretch with the open runs that touch its ends, joined where
        // they then meet: a run inside a stretch is within it, and no two
        // open runs touch, so this is all that can change.
        let mut joined: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
        for &(a, z) in &spans {
            let (a, z) = (a.max(first), z.min(last));
            if a >= z {
                continue;
            }
            let lo = (open.range(..a).next_back())
                .filter(|&(_, &(to, _))| to >= a)
                .map_or(a, |(&k, _)| k);
            let hi = (open.range(..=z).next_back())
                .filter(|&(_, &(to, _))| to > z)
                .map_or(z, |(_, &(to, _))| to);
            match joined.last_mut() {
                Some(span) if lo <= span.1 => span.1 = span.1.max(hi),
                _ => joined.push((lo, hi)),
            }
        }
        for (lo, hi) in joined {
            old.clear();
            old.extend((open.range(lo..hi)).map(|(&k, &(to, since))| (k, to, since)));
            new.clear();
            winding.runs(1, all, (lo, hi), 0, &mut new);
            // The old and the new runs, each from the left: a run of the
            // same ends goes on, another closes, and a new one opens.
            let (mut i, mut j) = (0, 0);
            while i < old.len() || j < new.len() {
                let o = old.get(i).copied();
                let n = new.get(j).copied();
                match (o, n) {
                    (Some((k, to, _)), Some(run)) if (k, to) == run => {
                        i += 1;
                        j += 1;
                    }
                    (Some((k, to, since)), n) if n.is_none_or(|run| k <= run.0) => {
                        open.remove(&k);
                        found.push(Rect {
                            x0: xs[k],
                            y0: since,
                            x1: xs[to],
                            y1: y,
                        });
                        i += 1;
                    }
                    (_, Some((k, to))) => {
                        open.insert(k, (to, y));
                        j += 1;
                    }
                    (_, None) => unreachable!("an old run that the arm above closes"),
                }
            }
        }
    }
}

/// The parts of `rects`, a union as `Shapes::union` gives it: its
/// rectangles joined where one's top meets another's bottom along a stretch
/// of some length, as rectangles of a union touch along an edge, not at a
/// corner alone; each part its rectangles in their order, the parts in the
/// order of their first rectangles.
pub(crate) fn parts(rects: &[Rect]) -> Vec<Vec<Rect>> {
    let mut group: Vec<usize> = (0..rects.len()).collect();
    fn find(group: &mut [usize], k: usize) -> usize {
        let mut k = k;
        while group[k] != k {
            group[k] = group[group[k]];
            k = group[k];
        }
        k
    }
    // Of each y, the rectangles that end there and those that begin there,
    // each by its left.
    let mut at: BTreeMap<i64, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (k, r) in rects.iter().enumerate() {
        at.entry(r.y1).or_default().0.push(k);
        at.entry(r.y0).or_default().1.push(k);
    }
    for (below, above) in at.values_mut() {
        below.sort_unstable_by_key(|&k| rects[k].x0);
        above.sort_unstable_by_key(|&k| rects[k].x0);
        let (mut i, mut j) = (0, 0);
        while i < below.len() && j < above.len() {
            let (p, q) = (rects[below[i]], rects[above[j]]);
            if p.x0 < q.x1 && q.x0 < p.x1 {
                let (gi, gj) = (find(&mut group, below[i]), find(&mut group, above[j]));
                if gi != gj {
                    group[gi.max(gj)] = gi.min(gj);
                }
            }
            if p.x1 < q.x1 {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    let mut found: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
    for (k, r) in rects.iter().enumerate() {
        let root = find(&mut group, k);
        found.entry(root).or_default().push(*r);
    }
    found.into_values().collect()
}
