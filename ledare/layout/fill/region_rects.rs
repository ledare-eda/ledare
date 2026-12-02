// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metal that a placer draws over a block, as the generator is given it
//! (pruned.rs): exact rectangles, in integers, of a region that depends on
//! what the metal covers alone, not on how it was drawn.
//!
//! A polygon gives the rectangles that it covers within a box
//! (`within_box`): a rectilinear one, slab by slab between its vertices' ys
//! within the box, the runs between its vertical edges by the even-odd rule,
//! as a GDS boundary fills; one with an edge aslant, its own box cut to the
//! box, which covers more than it. A union of rectangles is given as its
//! runs carried up while they stay the same (`union`): at each y, the
//! maximal runs along x that the union covers, each a rectangle from the y
//! where that run, the same ends, begins to the y where it ends or changes;
//! so disjoint wires give a rectangle each, however their ends stagger. A
//! sweep in y keeps the cover of each column in a segment tree and
//! recomputes the runs only about what changes at each y, so its work grows
//! with the rectangles and the runs, not with the rows times the runs. The
//! union's parts are its rectangles joined along their edges (`parts`).

use std::collections::BTreeMap;

use crate::BoxNm;
use crate::mirrored::Rect;

#[cfg(test)]
#[path = "region_rects_tests.rs"]
mod tests;

/// The rectangles of `points`, a polygon's, within the box `box_nm`, none
/// of no area: of a rectilinear polygon, of each slab between two of its
/// vertices' ys within the box, the runs between its vertical edges that
/// cross the slab, paired in their order along x, as the even-odd rule
/// fills it, each cut to the box, exactly; of one with an edge aslant, its
/// own box cut to the box, which covers more than it. The work of a
/// rectilinear polygon grows with its edges times its slabs within the box.
pub(crate) fn within_box(points: &[(i64, i64)], box_nm: BoxNm) -> Vec<Rect> {
    let (bx0, by0, bx1, by1) = box_nm;
    let n = points.len();
    let cut = |r: Rect| Rect {
        x0: r.x0.max(bx0),
        y0: r.y0.max(by0),
        x1: r.x1.min(bx1),
        y1: r.y1.min(by1),
    };
    let rectilinear = n >= 4
        && (0..n).all(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.0 == b.0 || a.1 == b.1
        });
    if !rectilinear {
        let found = cut(Rect::around(points));
        return if found.x0 < found.x1 && found.y0 < found.y1 {
            vec![found]
        } else {
            Vec::new()
        };
    }
    // The vertical edges: their x and the ys that they span.
    let verticals: Vec<(i64, i64, i64)> = (0..n)
        .filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            (a.0 == b.0 && a.1 != b.1).then(|| (a.0, a.1.min(b.1), a.1.max(b.1)))
        })
        .collect();
    let mut ys: Vec<i64> = (points.iter())
        .map(|p| p.1.clamp(by0, by1))
        .chain([by0, by1])
        .collect();
    ys.sort_unstable();
    ys.dedup();
    let mut found = Vec::new();
    for slab in ys.windows(2) {
        let (y0, y1) = (slab[0], slab[1]);
        if y0 < by0 || by1 < y1 || y0 == y1 {
            continue;
        }
        let mut xs: Vec<i64> = (verticals.iter())
            .filter(|&&(_, lo, hi)| lo <= y0 && y1 <= hi)
            .map(|&(x, _, _)| x)
            .collect();
        xs.sort_unstable();
        for pair in xs.chunks_exact(2) {
            let r = cut(Rect {
                x0: pair[0],
                y0,
                x1: pair[1],
                y1,
            });
            if r.x0 < r.x1 {
                found.push(r);
            }
        }
    }
    found
}

/// What covers the columns `[xs[k], xs[k + 1])` of a sweep: of each node
/// of a segment tree over them, how many rectangles cover it whole, and of
/// its subtree whether every column is covered (`full`) and whether none is
/// (`empty`).
struct Columns {
    count: Vec<i64>,
    full: Vec<bool>,
    empty: Vec<bool>,
}

impl Columns {
    fn new(cells: usize) -> Columns {
        let size = 4 * cells.max(1);
        Columns {
            count: vec![0; size],
            full: vec![false; size],
            empty: vec![true; size],
        }
    }

    fn pull(&mut self, node: usize, leaf: bool) {
        let (l, r) = (2 * node, 2 * node + 1);
        if self.count[node] > 0 {
            (self.full[node], self.empty[node]) = (true, false);
        } else if leaf {
            (self.full[node], self.empty[node]) = (false, true);
        } else {
            self.full[node] = self.full[l] && self.full[r];
            self.empty[node] = self.empty[l] && self.empty[r];
        }
    }

    /// Columns `[from, to)` covered by `delta` more rectangles.
    fn add(
        &mut self,
        node: usize,
        (lo, hi): (usize, usize),
        (from, to): (usize, usize),
        delta: i64,
    ) {
        if to <= lo || hi <= from {
            return;
        }
        if from <= lo && hi <= to {
            self.count[node] += delta;
        } else {
            let mid = (lo + hi) / 2;
            self.add(2 * node, (lo, mid), (from, to), delta);
            self.add(2 * node + 1, (mid, hi), (from, to), delta);
        }
        self.pull(node, hi - lo == 1);
    }

    /// The runs of covered columns within `[from, to)`, from the left, each
    /// as long as it runs there.
    fn runs(
        &self,
        node: usize,
        (lo, hi): (usize, usize),
        (from, to): (usize, usize),
        out: &mut Vec<(usize, usize)>,
    ) {
        if to <= lo || hi <= from || self.empty[node] {
            return;
        }
        if self.full[node] {
            let (a, b) = (lo.max(from), hi.min(to));
            match out.last_mut() {
                Some(run) if run.1 == a => run.1 = b,
                _ => out.push((a, b)),
            }
            return;
        }
        let mid = (lo + hi) / 2;
        self.runs(2 * node, (lo, mid), (from, to), out);
        self.runs(2 * node + 1, (mid, hi), (from, to), out);
    }
}

/// The union of `rects` as its runs carried up while they stay the same
/// (the module's documentation), sorted by their bottoms and then their
/// lefts: a decomposition that depends on what the union covers alone.
pub(crate) fn union(rects: &[Rect]) -> Vec<Rect> {
    let rects: Vec<&Rect> = (rects.iter())
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .collect();
    let mut xs: Vec<i64> = rects.iter().flat_map(|r| [r.x0, r.x1]).collect();
    xs.sort_unstable();
    xs.dedup();
    let column = |x: i64| xs.binary_search(&x).expect("a rectangle's x");
    let cells = xs.len().saturating_sub(1);
    let all = (0, cells);
    // Each rectangle at its bottom and its top, by y.
    let mut events: Vec<(i64, (usize, usize), i64)> = (rects.iter())
        .flat_map(|r| {
            let span = (column(r.x0), column(r.x1));
            [(r.y0, span, 1), (r.y1, span, -1)]
        })
        .collect();
    events.sort_unstable();
    let mut columns = Columns::new(cells);
    // The runs now open, by their first column: their last and the y where
    // they began.
    let mut open: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    let mut found: Vec<Rect> = Vec::new();
    let mut next = 0;
    while next < events.len() {
        let y = events[next].0;
        let mut spans: Vec<(usize, usize)> = Vec::new();
        while next < events.len() && events[next].0 == y {
            let (_, span, delta) = events[next];
            columns.add(1, all, span, delta);
            spans.push(span);
            next += 1;
        }
        // What may change: the spans changed here, each with the open runs
        // that touch it, joined where they touch, until no more join.
        loop {
            spans.sort_unstable();
            let mut joined: Vec<(usize, usize)> = Vec::new();
            for (a, b) in spans.drain(..) {
                let (mut lo, mut hi) = (a, b);
                let before = open.range(..a).next_back().map(|(&k, &(to, _))| (k, to));
                for (k, to) in before
                    .into_iter()
                    .chain(open.range(a..=b).map(|(&k, &(to, _))| (k, to)))
                {
                    if to >= a {
                        (lo, hi) = (lo.min(k), hi.max(to));
                    }
                }
                match joined.last_mut() {
                    Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
                    _ => joined.push((lo, hi)),
                }
            }
            let stable = joined.windows(2).all(|w| w[0].1 < w[1].0)
                && joined.iter().all(|&(a, b)| {
                    let before = open.range(..a).next_back();
                    before.is_none_or(|(_, &(to, _))| to < a)
                        && open.range(a..=b).all(|(_, &(to, _))| to <= b)
                        && open.range(b..).next().is_none_or(|(&k, _)| k > b)
                });
            spans = joined;
            if stable {
                break;
            }
        }
        for &(a, b) in &spans {
            let old: Vec<(usize, usize, i64)> = (open.range(a..b))
                .map(|(&k, &(to, from_y))| (k, to, from_y))
                .collect();
            let mut new: Vec<(usize, usize)> = Vec::new();
            columns.runs(1, all, (a, b), &mut new);
            for &(k, to, from_y) in &old {
                if !new.contains(&(k, to)) {
                    open.remove(&k);
                    found.push(Rect {
                        x0: xs[k],
                        y0: from_y,
                        x1: xs[to],
                        y1: y,
                    });
                }
            }
            for (k, to) in new {
                open.entry(k).or_insert((to, y));
            }
        }
    }
    found.sort_unstable_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    found
}

/// The parts of `rects`, a union as `union` gives it: its rectangles joined
/// where one's top meets another's bottom along a stretch of some length,
/// as rectangles of a union touch along an edge, not at a corner alone;
/// each part its rectangles in their order, the parts in the order of
/// their first rectangles.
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
