//! Rectilinear regions on whole units, as the diffusions' figures read
//! gdstk's booleans of the flat layout's polygons (extraction.py's
//! `_diffusions`), which on these shapes, every one rectilinear on whole
//! nm, are exact (proposals/layout_in_rust.md, step 11c-2).
//!
//! A region is horizontal slabs, each a span in y and its x-intervals,
//! disjoint and apart, sorted (`Region`): a union, an intersection and a
//! difference are the intervals' slab by slab. gdstk's polygons of a
//! boolean are the region's connected pieces (`Region::components`), as
//! Clipper's tree gives them: slabs joined where their intervals share an
//! edge of some length, as one polygon's area is joined, not where they
//! meet at a corner alone. A piece with a hole is one polygon to gdstk too,
//! its hole linked into its outline by a cut of no width; but a later
//! boolean of that polygon may split its pieces along the cut, which the
//! slabs don't, so the diffusions refuse a transistor whose figures would
//! read such a boolean (`Component::has_hole`).

use std::collections::BTreeSet;

/// A rectangle, x0, y0, x1, y1, its edges included.
pub type Box4 = (i64, i64, i64, i64);

/// A slab of a region: its span in y and its x-intervals.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slab {
    y0: i64,
    y1: i64,
    xs: Vec<(i64, i64)>,
}

/// A region of the plane: slabs of x-intervals, each slab's span apart from
/// the others', in y's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Region {
    slabs: Vec<Slab>,
}

/// Why a polygon isn't read as a region: an edge along neither axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRectilinear(pub Vec<(i64, i64)>);

/// `intervals` merged where they overlap or touch, in x's order, none
/// empty.
fn merged(mut intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    intervals.retain(|(a, b)| a < b);
    intervals.sort_unstable();
    let mut found: Vec<(i64, i64)> = Vec::with_capacity(intervals.len());
    for (a, b) in intervals {
        match found.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => found.push((a, b)),
        }
    }
    found
}

/// The x-intervals of `a` and `b`, each merged, combined: each part of the
/// line that `keep` keeps of whether `a` and whether `b` holds it.
fn combined(a: &[(i64, i64)], b: &[(i64, i64)], keep: fn(bool, bool) -> bool) -> Vec<(i64, i64)> {
    let mut edges: Vec<i64> = a.iter().chain(b).flat_map(|&(x0, x1)| [x0, x1]).collect();
    edges.sort_unstable();
    edges.dedup();
    let holds = |intervals: &[(i64, i64)], x: i64| {
        let k = intervals.partition_point(|&(_, x1)| x1 <= x);
        intervals.get(k).is_some_and(|&(x0, _)| x0 <= x)
    };
    let mut found = Vec::new();
    for pair in edges.windows(2) {
        if keep(holds(a, pair[0]), holds(b, pair[0])) {
            found.push((pair[0], pair[1]));
        }
    }
    merged(found)
}

impl Region {
    /// The union of `rects`, each a rectangle, none of them empty.
    #[must_use]
    pub fn of_rects(rects: &[Box4]) -> Region {
        let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.1, r.3]).collect();
        ys.sort_unstable();
        ys.dedup();
        // The rectangles by where they start, each slab's those that span it.
        let mut starting: Vec<&Box4> = rects.iter().filter(|r| r.0 < r.2 && r.1 < r.3).collect();
        starting.sort_unstable_by_key(|r| r.1);
        let mut next = 0;
        let mut active: Vec<&Box4> = Vec::new();
        let mut slabs = Vec::new();
        for pair in ys.windows(2) {
            let (y0, y1) = (pair[0], pair[1]);
            while next < starting.len() && starting[next].1 <= y0 {
                active.push(starting[next]);
                next += 1;
            }
            active.retain(|r| r.3 > y0);
            let xs = merged(active.iter().map(|r| (r.0, r.2)).collect());
            if !xs.is_empty() {
                slabs.push(Slab { y0, y1, xs });
            }
        }
        Region { slabs }
    }

    /// The union of `polygons`, each rectilinear, its vertices but a last
    /// that repeats its first, each filled as gdstk fills one, by its
    /// winding, nonzero.
    ///
    /// # Errors
    ///
    /// A polygon with an edge along neither axis.
    pub fn of_polygons(polygons: &[Vec<(i64, i64)>]) -> Result<Region, NotRectilinear> {
        let mut rects = Vec::new();
        for polygon in polygons {
            rects.extend(rectangles(polygon)?);
        }
        Ok(Region::of_rects(&rects))
    }

    /// The region's rectangles: each slab's intervals.
    pub fn rects(&self) -> impl Iterator<Item = Box4> + '_ {
        (self.slabs.iter()).flat_map(|s| s.xs.iter().map(move |&(x0, x1)| (x0, s.y0, x1, s.y1)))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slabs.is_empty()
    }

    /// `self` and `other` combined slab by slab, each point kept where
    /// `keep` keeps of whether each holds it.
    fn combine(&self, other: &Region, keep: fn(bool, bool) -> bool) -> Region {
        let ys: BTreeSet<i64> = (self.slabs.iter().chain(&other.slabs))
            .flat_map(|s| [s.y0, s.y1])
            .collect();
        let ys: Vec<i64> = ys.into_iter().collect();
        let at = |region: &Region, y: i64| -> Vec<(i64, i64)> {
            let k = region.slabs.partition_point(|s| s.y1 <= y);
            match region.slabs.get(k) {
                Some(s) if s.y0 <= y => s.xs.clone(),
                _ => Vec::new(),
            }
        };
        let mut slabs = Vec::new();
        for pair in ys.windows(2) {
            let xs = combined(&at(self, pair[0]), &at(other, pair[0]), keep);
            if !xs.is_empty() {
                slabs.push(Slab {
                    y0: pair[0],
                    y1: pair[1],
                    xs,
                });
            }
        }
        Region { slabs }
    }

    #[must_use]
    pub fn union(&self, other: &Region) -> Region {
        self.combine(other, |a, b| a || b)
    }

    #[must_use]
    pub fn intersection(&self, other: &Region) -> Region {
        self.combine(other, |a, b| a && b)
    }

    #[must_use]
    pub fn difference(&self, other: &Region) -> Region {
        self.combine(other, |a, b| a && !b)
    }

    /// The region's rectangles that meet `rect`, each clipped to it, of
    /// some area; found by the slabs' order and each slab's intervals'.
    #[must_use]
    pub fn clipped(&self, rect: Box4) -> Vec<Box4> {
        let (x0, y0, x1, y1) = rect;
        let mut found = Vec::new();
        let first = self.slabs.partition_point(|s| s.y1 <= y0);
        for slab in &self.slabs[first..] {
            if slab.y0 >= y1 {
                break;
            }
            let start = slab.xs.partition_point(|&(_, b)| b <= x0);
            for &(a, b) in &slab.xs[start..] {
                if a >= x1 {
                    break;
                }
                let piece = (a.max(x0), slab.y0.max(y0), b.min(x1), slab.y1.min(y1));
                if piece.0 < piece.2 && piece.1 < piece.3 {
                    found.push(piece);
                }
            }
        }
        found
    }

    /// The region's connected pieces, gdstk's polygons of it: slabs whose
    /// intervals share an edge of some length joined, in the order of
    /// their lowest, then leftmost, rectangles.
    #[must_use]
    pub fn components(&self) -> Vec<Component> {
        // Each rectangle's index, slab by slab.
        let mut starts = Vec::with_capacity(self.slabs.len() + 1);
        let mut count = 0;
        for slab in &self.slabs {
            starts.push(count);
            count += slab.xs.len();
        }
        let mut parent: Vec<usize> = (0..count).collect();
        fn root(parent: &mut [usize], mut k: usize) -> usize {
            while parent[k] != k {
                parent[k] = parent[parent[k]];
                k = parent[k];
            }
            k
        }
        for (s, pair) in self.slabs.windows(2).enumerate() {
            let (low, high) = (&pair[0], &pair[1]);
            if low.y1 != high.y0 {
                continue;
            }
            let (mut i, mut j) = (0, 0);
            while i < low.xs.len() && j < high.xs.len() {
                let (a, b) = (low.xs[i], high.xs[j]);
                if a.0.max(b.0) < a.1.min(b.1) {
                    let (p, q) = (
                        root(&mut parent, starts[s] + i),
                        root(&mut parent, starts[s + 1] + j),
                    );
                    parent[p.max(q)] = p.min(q);
                }
                if a.1 <= b.1 {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        let mut found: Vec<Component> = Vec::new();
        let mut index: Vec<Option<usize>> = vec![None; count];
        let mut k = 0;
        for slab in &self.slabs {
            for &(x0, x1) in &slab.xs {
                let r = root(&mut parent, k);
                let at = *index[r].get_or_insert_with(|| {
                    found.push(Component { rects: Vec::new() });
                    found.len() - 1
                });
                found[at].rects.push((x0, slab.y0, x1, slab.y1));
                k += 1;
            }
        }
        found
    }
}

/// A connected piece of a region, gdstk's polygon: its rectangles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub rects: Vec<Box4>,
}

impl Component {
    /// Its bounding box, as `_box` rounds gdstk's.
    #[must_use]
    pub fn bounding_box(&self) -> Box4 {
        (self.rects.iter()).fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, r| {
            (b.0.min(r.0), b.1.min(r.1), b.2.max(r.2), b.3.max(r.3))
        })
    }

    /// Its area.
    #[must_use]
    pub fn area(&self) -> i128 {
        (self.rects.iter())
            .map(|r| i128::from(r.2 - r.0) * i128::from(r.3 - r.1))
            .sum()
    }

    /// Whether it holds the point `(x, y)`, its edges included.
    #[must_use]
    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        (self.rects.iter())
            .any(|r| r.0 as f64 <= x && x <= r.2 as f64 && r.1 as f64 <= y && y <= r.3 as f64)
    }

    /// Whether it has a hole: area within its bounding box that it doesn't
    /// hold, apart from the area around it, where areas that meet at a
    /// corner alone are apart. gdstk links a polygon's holes into its
    /// outline by cuts of no width, whose places Clipper's joins choose, so
    /// that a later boolean of it may give its pieces split along them
    /// (decisions/verification.md, "The diffusions' figures read ..."). A
    /// hole that meets the area around at a corner alone is counted one, as
    /// Clipper may give it as one.
    #[must_use]
    pub fn has_hole(&self) -> bool {
        let (x0, y0, x1, y1) = self.bounding_box();
        let around = Region::of_rects(&[(x0 - 1, y0 - 1, x1 + 1, y1 + 1)])
            .difference(&Region::of_rects(&self.rects));
        around.components().len() > 1
    }

    /// Whether it and `rect` overlap by some area (`_meets`).
    #[must_use]
    pub fn meets(&self, rect: Box4) -> bool {
        (self.rects.iter())
            .any(|r| r.0.max(rect.0) < r.2.min(rect.2) && r.1.max(rect.1) < r.3.min(rect.3))
    }
}

/// The rectangles of the rectilinear polygon `points`, filled by its
/// winding, nonzero: of each span between its vertices' ys, the x-intervals
/// where its vertical edges' windings sum to other than zero.
///
/// # Errors
///
/// An edge along neither axis.
pub fn rectangles(points: &[(i64, i64)]) -> Result<Vec<Box4>, NotRectilinear> {
    let n = points.len();
    // Each vertical edge: its x, its span in y, and its winding's sign.
    let mut edges: Vec<(i64, i64, i64, i32)> = Vec::new();
    for k in 0..n {
        let (a, b) = (points[k], points[(k + 1) % n]);
        if a.0 == b.0 {
            if a.1 != b.1 {
                let sign = if b.1 > a.1 { 1 } else { -1 };
                edges.push((a.0, a.1.min(b.1), a.1.max(b.1), sign));
            }
        } else if a.1 != b.1 {
            return Err(NotRectilinear(points.to_vec()));
        }
    }
    let mut ys: Vec<i64> = points.iter().map(|p| p.1).collect();
    ys.sort_unstable();
    ys.dedup();
    let mut found = Vec::new();
    for pair in ys.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let mut crossing: Vec<(i64, i32)> = (edges.iter())
            .filter(|e| e.1 <= y0 && e.2 >= y1)
            .map(|e| (e.0, e.3))
            .collect();
        crossing.sort_unstable();
        let mut winding = 0;
        let mut start = 0;
        for (x, sign) in crossing {
            let before = winding;
            winding += sign;
            if before == 0 && winding != 0 {
                start = x;
            } else if before != 0 && winding == 0 && start < x {
                found.push((start, y0, x, y1));
            }
        }
    }
    Ok(found)
}
