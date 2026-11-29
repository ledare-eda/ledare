// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The union of rectangles as polygons, one for each region that they
//! cover, as a GDS writes them: the region's outline, its holes joined to it
//! by slits, which gdstk's boolean made for gds.py before this crate
//! (decisions/layout_library.md, "A union of rectangles is written as a
//! polygon of each region, ...").
//!
//! The form is canonical, so that the same region gives the same polygon,
//! whatever the rectangles that cover it and their order:
//! - a region is the set of points that some rectangle of area covers, its
//!   interior's closure; two rectangles that meet only at a corner are two
//!   regions, which touch there;
//! - its polygon runs counterclockwise around it, the region on its left,
//!   from its lowest vertex, the leftmost of those, through each corner
//!   once, so that no two of its edges in a row are on one line;
//! - a hole in it runs clockwise, from its leftmost vertex, the lowest of
//!   those, joined to what is left of it by a slit to the left, along the
//!   hole's leftmost vertex's line, to the nearest edge that the slit meets,
//!   there and back, its holes taken from the left; a hole that touches the
//!   outline, or a hole joined before it, at its leftmost vertex is joined
//!   there, without a slit;
//! - the regions in the order of their polygons' first points, by y, then
//!   x.
//!
//! A polygon may be cut into pieces of at most so many vertices
//! ([`fractured`]), as a GDS of the classic format holds a boundary of 200
//! points at most, its first repeated: at the vertical line through the
//! middle of its vertices' distinct x's, the n/2-th of n counted from 0,
//! rounded down, or where they are two, the horizontal line through the
//! middle of its y's; each side the union of its rectangles cut there, in
//! the form above, and each piece of more cut again so; the pieces among
//! the other polygons, all in the order of their first points.
//!
//! Each step is linear in what it reads, but for a logarithm: the edges are
//! found by a sweep over the rectangles in x, and another in y, each over a
//! tree of the other axis's intervals, which names the parts of a range that
//! no rectangle covers, so that a rectangle's edge costs its own pieces of
//! the outline. Joining a hole reads the outline that it joins.

use std::collections::HashMap;

/// A point, its x and y in nm.
pub type Point = (i64, i64);

/// A rectangle, its x0, y0, x1 and y1 in nm; its corners in either order.
pub type Rect = [i64; 4];

/// The polygons of the regions that `rects` cover, each open (its first
/// point not repeated at its end), in the form above. A rectangle of no
/// area covers nothing.
#[must_use]
pub fn union(rects: &[Rect]) -> Vec<Vec<Point>> {
    let rects = normalized(rects);
    if rects.is_empty() {
        return Vec::new();
    }
    let mut edges = sides(&rects, false);
    edges.extend(sides(&rects, true));
    let rings = rings(edges);
    let (outers, holes): (Vec<Vec<Point>>, Vec<Vec<Point>>) =
        rings.into_iter().partition(|ring| twice_area(ring) > 0);
    let mut inside: Vec<Vec<Vec<Point>>> = vec![Vec::new(); outers.len()];
    for hole in holes {
        let k = around(&outers, &hole);
        inside[k].push(hole);
    }
    let mut polygons: Vec<Vec<Point>> = outers
        .into_iter()
        .zip(inside)
        .map(|(outer, holes)| from_lowest(joined(outer, holes)))
        .collect();
    polygons.sort_unstable_by_key(|polygon| (polygon[0].1, polygon[0].0));
    polygons
}

/// `rects` with their corners in order, those of no area left out.
fn normalized(rects: &[Rect]) -> Vec<Rect> {
    rects
        .iter()
        .map(|&[x0, y0, x1, y1]| [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
        .filter(|&[x0, y0, x1, y1]| x0 < x1 && y0 < y1)
        .collect()
}

/// The polygons of the regions that `rects` cover, as [`union`] gives
/// them, but that each of more than `most` vertices is cut into pieces of
/// at most `most`, as the crate's documentation says; `most` 0 for none
/// cut, and less than 4 as 4, as a rectangle has 4.
#[must_use]
pub fn fractured(rects: &[Rect], most: usize) -> Vec<Vec<Point>> {
    let most = if most == 0 { 0 } else { most.max(4) };
    let mut found = Vec::new();
    // The sets of rectangles still to unite, each a side of a cut: a list,
    // not a call for each, whose depth no input sets.
    let mut sets = vec![normalized(rects)];
    while let Some(rects) = sets.pop() {
        cut(&rects, most, &mut found, &mut sets);
    }
    found.sort_unstable_by_key(|polygon| (polygon[0].1, polygon[0].0));
    found
}

/// Adds to `found` the polygons of the union of `rects` of at most `most`
/// vertices, and to `sets` the two sides of a cut of each of more.
fn cut(rects: &[Rect], most: usize, found: &mut Vec<Vec<Point>>, sets: &mut Vec<Vec<Rect>>) {
    for polygon in union(rects) {
        if most == 0 || polygon.len() <= most {
            found.push(polygon);
            continue;
        }
        // The rectangles of this polygon's region: those whose lower left
        // corner's cell, half a nm in, it winds around.
        let (low, high) = (
            polygon
                .iter()
                .copied()
                .min()
                .expect("a polygon has a vertex"),
            polygon
                .iter()
                .copied()
                .max()
                .expect("a polygon has a vertex"),
        );
        let members: Vec<Rect> = rects
            .iter()
            .copied()
            .filter(|r| {
                low.0 <= r[0]
                    && r[2] <= high.0
                    && encloses(
                        &polygon,
                        (2 * i128::from(r[0]) + 1, 2 * i128::from(r[1]) + 1),
                    )
            })
            .collect();
        let mut xs: Vec<i64> = polygon.iter().map(|p| p.0).collect();
        xs.sort_unstable();
        xs.dedup();
        let mut ys: Vec<i64> = polygon.iter().map(|p| p.1).collect();
        ys.sort_unstable();
        ys.dedup();
        // At least three of one axis, as a polygon of more than 4 vertices
        // has: a line strictly inside it.
        let (sides, at) = if xs.len() >= 3 {
            (0, xs[xs.len() / 2])
        } else {
            (1, ys[ys.len() / 2])
        };
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for r in members {
            if r[sides] < at {
                let mut part = r;
                part[sides + 2] = part[sides + 2].min(at);
                before.push(part);
            }
            if r[sides + 2] > at {
                let mut part = r;
                part[sides] = part[sides].max(at);
                after.push(part);
            }
        }
        sets.push(before);
        sets.push(after);
    }
}

/// A directed edge of the outline, the region on its left.
type Edge = (Point, Point);

/// The edges of the regions' outline across one axis: with `transposed`,
/// the horizontal ones, found by a sweep in y; without, the vertical ones,
/// by a sweep in x. Each is as long as it can be: the outline's part on
/// one line, in one direction, between two corners.
fn sides(rects: &[Rect], transposed: bool) -> Vec<Edge> {
    // Each rectangle as its span along the sweep, then across it.
    let spans: Vec<[i64; 4]> = rects
        .iter()
        .map(|&[x0, y0, x1, y1]| {
            if transposed {
                [y0, y1, x0, x1]
            } else {
                [x0, x1, y0, y1]
            }
        })
        .collect();
    let mut across: Vec<i64> = spans.iter().flat_map(|s| [s[2], s[3]]).collect();
    across.sort_unstable();
    across.dedup();
    let index = |value: i64| {
        across
            .binary_search(&value)
            .expect("an edge of a rectangle")
    };
    // The rectangles that start and that end at each place along the
    // sweep, each as its range of the tree's intervals.
    let mut events: Vec<Event> = Vec::with_capacity(2 * spans.len());
    for s in &spans {
        let (low, high) = (index(s[2]), index(s[3]));
        events.push((s[0], true, low, high));
        events.push((s[1], false, low, high));
    }
    events.sort_unstable();
    let mut tree = Cover::new(across.len() - 1);
    let mut edges = Vec::new();
    let mut at = 0;
    while at < events.len() {
        let place = events[at].0;
        let mut end = at;
        while end < events.len() && events[end].0 == place {
            end += 1;
        }
        let here = &events[at..end];
        // Where a rectangle starts and none covered the place before it:
        // the outline's side that has the region after it. Then where one
        // ends and none covers the place after it: the side that has the
        // region before it.
        let (starting, ending) = pieces_at(&mut tree, here);
        for (pieces, after) in [(starting, true), (ending, false)] {
            for (low, high) in merged(pieces) {
                let (low, high) = (across[low], across[high]);
                // The region on the left: in x, after a left side, the
                // side runs down, and before a right side, up; in y, after
                // a bottom side, right, and before a top side, left.
                let (from, to) = if after == transposed {
                    (low, high)
                } else {
                    (high, low)
                };
                edges.push(if transposed {
                    ((from, place), (to, place))
                } else {
                    ((place, from), (place, to))
                });
            }
        }
        at = end;
    }
    edges
}

/// A rectangle's start, or its end, at a place of a sweep: the place, whether
/// it starts, and its range of the tree's intervals.
type Event = (i64, bool, usize, usize);

/// A piece of the tree's intervals: its first, and its last but one.
type Piece = (usize, usize);

/// The outline's pieces at one place of a sweep, `here` its rectangles'
/// starts and ends there, each with its range of the tree's intervals:
/// where a rectangle starts and none covered the place before it, and where
/// one ends and none covers the place after it, each piece once. Each start
/// is asked of the tree and covered in turn, so that a later start's pieces
/// leave out an earlier's; the ends are uncovered all, then each is asked
/// and covered in turn, and uncovered again at the end, so that the pieces
/// of two ends that overlap are found once: as many pieces as the outline
/// has there, whatever the rectangles' overlaps, and no more.
fn pieces_at(tree: &mut Cover, here: &[Event]) -> (Vec<Piece>, Vec<Piece>) {
    let mut starting = Vec::new();
    for &(_, starts, low, high) in here {
        if starts {
            tree.uncovered(low, high, &mut starting);
            tree.add(low, high, 1);
        }
    }
    for &(_, starts, low, high) in here {
        if !starts {
            tree.add(low, high, -1);
        }
    }
    let mut ending = Vec::new();
    for &(_, starts, low, high) in here {
        if !starts {
            tree.uncovered(low, high, &mut ending);
            tree.add(low, high, 1);
        }
    }
    for &(_, starts, low, high) in here {
        if !starts {
            tree.add(low, high, -1);
        }
    }
    (starting, ending)
}

/// Pieces of the tree's intervals, each its first and its last but one,
/// sorted and joined where they meet or overlap.
fn merged(mut pieces: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    pieces.sort_unstable();
    let mut found: Vec<(usize, usize)> = Vec::with_capacity(pieces.len());
    for (low, high) in pieces {
        match found.last_mut() {
            Some(last) if low <= last.1 => last.1 = last.1.max(high),
            _ => found.push((low, high)),
        }
    }
    found
}

/// How many rectangles cover each of `n` intervals, as a segment tree: a
/// node's count of the rectangles that cover all of its intervals and none
/// of its parent's, and whether every interval below it, or any, is
/// covered.
/// Balanced, so that its calls nest as deep as the logarithm of `n`, 64 at
/// most, whatever the rectangles.
struct Cover {
    count: Vec<i32>,
    all: Vec<bool>,
    any: Vec<bool>,
    n: usize,
}

impl Cover {
    fn new(n: usize) -> Cover {
        let size = 4 * n.max(1);
        Cover {
            count: vec![0; size],
            all: vec![false; size],
            any: vec![false; size],
            n,
        }
    }

    /// Covers intervals `low..high` once more, or once less.
    fn add(&mut self, low: usize, high: usize, delta: i32) {
        self.update(1, 0, self.n, low, high, delta);
    }

    fn update(
        &mut self,
        node: usize,
        first: usize,
        last: usize,
        low: usize,
        high: usize,
        delta: i32,
    ) {
        if high <= first || last <= low {
            return;
        }
        if low <= first && last <= high {
            self.count[node] += delta;
        } else {
            let middle = first.midpoint(last);
            self.update(2 * node, first, middle, low, high, delta);
            self.update(2 * node + 1, middle, last, low, high, delta);
        }
        let leaf = last - first == 1;
        let covered = self.count[node] > 0;
        self.all[node] = covered || (!leaf && self.all[2 * node] && self.all[2 * node + 1]);
        self.any[node] = covered || (!leaf && (self.any[2 * node] || self.any[2 * node + 1]));
    }

    /// Adds to `found` the pieces of intervals `low..high` that nothing
    /// covers.
    fn uncovered(&self, low: usize, high: usize, found: &mut Vec<(usize, usize)>) {
        self.open(1, 0, self.n, low, high, found);
    }

    fn open(
        &self,
        node: usize,
        first: usize,
        last: usize,
        low: usize,
        high: usize,
        found: &mut Vec<(usize, usize)>,
    ) {
        if high <= first || last <= low || self.all[node] {
            return;
        }
        if !self.any[node] {
            found.push((first.max(low), last.min(high)));
            return;
        }
        let middle = first.midpoint(last);
        self.open(2 * node, first, middle, low, high, found);
        self.open(2 * node + 1, middle, last, low, high, found);
    }
}

/// A direction along an axis, as a quarter turn from +x: 0 right, 1 up, 2
/// left, 3 down.
fn quarter(from: Point, to: Point) -> u8 {
    match (to.0.cmp(&from.0), to.1.cmp(&from.1)) {
        (std::cmp::Ordering::Greater, _) => 0,
        (_, std::cmp::Ordering::Greater) => 1,
        (std::cmp::Ordering::Less, _) => 2,
        _ => 3,
    }
}

/// The outline's edges linked into rings, each from its first edge's start,
/// in the order of the edges sorted. Where two regions, or a region and a
/// hole, touch at a corner, two edges leave it: a ring takes the one that
/// turns left, so that each ring bounds one region or one hole and passes
/// no corner twice.
fn rings(mut edges: Vec<Edge>) -> Vec<Vec<Point>> {
    edges.sort_unstable();
    let mut leaving: HashMap<Point, Vec<usize>> = HashMap::with_capacity(edges.len());
    for (k, edge) in edges.iter().enumerate() {
        leaving.entry(edge.0).or_default().push(k);
    }
    let mut used = vec![false; edges.len()];
    let mut rings = Vec::new();
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        let mut ring = Vec::new();
        let mut edge = first;
        loop {
            used[edge] = true;
            ring.push(edges[edge].0);
            let (from, to) = edges[edge];
            let coming = quarter(from, to);
            // The edge that turns left the most: left, then straight on,
            // then right; never back, which no outline does.
            let next = leaving[&to]
                .iter()
                .copied()
                .max_by_key(|&k| (quarter(edges[k].0, edges[k].1) + 4 - coming + 2) % 4)
                .expect("an outline's edge leaves each corner");
            if next == first || used[next] {
                break;
            }
            edge = next;
        }
        rings.push(ring);
    }
    rings
}

/// Twice the signed area of a ring: positive counterclockwise.
fn twice_area(ring: &[Point]) -> i128 {
    let n = ring.len();
    (0..n)
        .map(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum()
}

/// A ring's leftmost vertex, the lowest of those: its place in the ring.
fn leftmost(ring: &[Point]) -> usize {
    (0..ring.len())
        .min_by_key(|&k| ring[k])
        .expect("a ring has a vertex")
}

/// Which of `outers` holds `hole`: the least of those around a point just
/// inside the hole, up and right of its leftmost vertex, as the hole lies
/// there.
fn around(outers: &[Vec<Point>], hole: &[Point]) -> usize {
    let corner = hole[leftmost(hole)];
    // Twice the coordinates, so that the point is half a nm in, between
    // any two vertices' lines.
    let point = (2 * i128::from(corner.0) + 1, 2 * i128::from(corner.1) + 1);
    (0..outers.len())
        .filter(|&k| encloses(&outers[k], point))
        .min_by_key(|&k| twice_area(&outers[k]))
        .expect("a hole is in a region")
}

/// Whether `ring` winds around `point`, given at twice the coordinates, on
/// no vertex's line: the vertical edges to its right, up less down.
fn encloses(ring: &[Point], point: (i128, i128)) -> bool {
    let n = ring.len();
    let mut winding = 0;
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        if a.0 != b.0 || 2 * i128::from(a.0) < point.0 {
            continue;
        }
        let (low, high) = (2 * i128::from(a.1.min(b.1)), 2 * i128::from(a.1.max(b.1)));
        if low < point.1 && point.1 < high {
            winding += if b.1 > a.1 { 1 } else { -1 };
        }
    }
    winding != 0
}

/// `outer` with each of `holes` joined to it, from the left.
fn joined(mut outer: Vec<Point>, mut holes: Vec<Vec<Point>>) -> Vec<Point> {
    for hole in &mut holes {
        let start = leftmost(hole);
        hole.rotate_left(start);
    }
    holes.sort_unstable_by_key(|hole| hole[0]);
    for hole in holes {
        let v = hole[0];
        let around_hole = hole[1..].iter().copied().chain([v]);
        // A hole that touches the outline at its leftmost vertex passes
        // through it there: the outline turns into the hole at that
        // corner, around it, and on.
        if let Some(k) = outer.iter().position(|&p| p == v) {
            outer.splice(k + 1..k + 1, around_hole);
            continue;
        }
        match slit(&outer, v) {
            // Across an edge, at a point between its ends, from which the
            // slit runs to the hole and back.
            Foot::Edge(k, at) => {
                let back = [v].into_iter().chain(around_hole).chain([at]);
                outer.splice(k + 1..k + 1, [at].into_iter().chain(back));
            }
            // At a corner, which the outline leaves again after the hole.
            Foot::Corner(k) => {
                let corner = outer[k];
                let back = [v].into_iter().chain(around_hole).chain([corner]);
                outer.splice(k + 1..k + 1, back);
            }
        }
    }
    outer
}

/// Where a slit meets the outline: across edge `k`, at a point between
/// its ends; or at corner `k`.
enum Foot {
    Edge(usize, Point),
    Corner(usize),
}

/// Where a slit to the left from `v` meets `outline` first: across the
/// nearest vertical edge left of `v` whose span holds `v`'s line, or at its
/// corner on that line, the corner's place in the outline whose region
/// holds the direction toward `v`, +x, so that the slit runs inside the
/// region, where an earlier slit's foot passes the corner twice; of edges
/// as near, the first in the outline's order that has such a place. One
/// scan of the outline gathers the edges and the corners' places at once,
/// and one pass over the edges chooses, so that a hole costs its outline
/// once.
fn slit(outline: &[Point], v: Point) -> Foot {
    let n = outline.len();
    let mut edges: Vec<(i64, usize)> = Vec::new();
    // The first place of each corner on `v`'s line, left of it, that holds
    // +x.
    let mut opening: HashMap<Point, usize> = HashMap::new();
    for k in 0..n {
        #[cfg(test)]
        tests::VISITS.with(|visits| visits.set(visits.get() + 1));
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        if a.1 == v.1 && a.0 < v.0 && !opening.contains_key(&a) && opens_right(outline, k) {
            opening.insert(a, k);
        }
        if a.0 == b.0 && a.0 < v.0 && a.1.min(b.1) <= v.1 && v.1 <= a.1.max(b.1) {
            edges.push((a.0, k));
        }
    }
    // The nearest edge, the first of equals in the outline's order, that
    // the slit meets across it or at a corner that holds +x: one pass over
    // the edges gathered.
    let mut best: Option<(i64, usize, Foot)> = None;
    for (x, k) in edges {
        #[cfg(test)]
        tests::VISITS.with(|visits| visits.set(visits.get() + 1));
        if best
            .as_ref()
            .is_some_and(|&(bx, bk, _)| (bx, std::cmp::Reverse(bk)) >= (x, std::cmp::Reverse(k)))
        {
            continue;
        }
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        let foot = if a.1 == v.1 || b.1 == v.1 {
            let corner = if a.1 == v.1 { a } else { b };
            let Some(&place) = opening.get(&corner) else {
                continue;
            };
            Foot::Corner(place)
        } else {
            Foot::Edge(k, (x, v.1))
        };
        best = Some((x, k, foot));
    }
    best.expect("a hole's slit meets its outline").2
}

/// Whether the region, at corner `k` of its outline, has the direction +x
/// inside it.
fn opens_right(outline: &[Point], k: usize) -> bool {
    let n = outline.len();
    let (before, corner, after) = (outline[(k + n - 1) % n], outline[k], outline[(k + 1) % n]);
    let out = quarter(corner, after);
    let back = (quarter(before, corner) + 2) % 4;
    // The region lies between the edge out and the edge in turned back,
    // counterclockwise from the edge out.
    let span = (back + 4 - out) % 4;
    let span = if span == 0 { 4 } else { span };
    let right = (4 - out) % 4;
    0 < right && right < span
}

/// `polygon` from its lowest vertex, the leftmost of those.
fn from_lowest(mut polygon: Vec<Point>) -> Vec<Point> {
    let start = (0..polygon.len())
        .min_by_key(|&k| (polygon[k].1, polygon[k].0))
        .expect("a polygon has a vertex");
    polygon.rotate_left(start);
    polygon
}

#[cfg(test)]
#[path = "outlines_tests.rs"]
mod tests;
