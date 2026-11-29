// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where one net's merged metal on a layer meets itself corner to corner
//! nearer than a width inside it or a space outside it: connectivity.py's
//! `cornered`, which `finish` calls through `_core`, and the lowering's
//! proofs and the fill exclusion call here (proposals/done/lowering_in_rust.md,
//! "Helpers outside the package"). It finds what the PDKs' decks find with a
//! width check and a space check of a euclidean metric on the merged layer,
//! where the two edges of a pair, projected on each other, overlap by
//! nothing, each meeting by its two nearest points, and gives Python's
//! `sorted(set(...))` of its `Cornered`s, distances and order included. The
//! decks run KLayout, and the crate's tests hold its answers to KLayout's,
//! which cornered_update records in testdata/cornered.txtpb
//! (cornered_answers.py); but it computes the geometry, not KLayout's
//! arithmetic, every decision exact, in integers.
//!
//! The geometry:
//!
//! - The merged metal's boundary is cut into stretches, each as long as it
//!   runs straight along x or y, with the metal on one side of it. Two
//!   stretches pair only where they are parallel with the metal on opposite
//!   sides: perpendicular ones never pair, nor parallel ones with the metal
//!   on one side of both.
//! - A width pair has each stretch on the metal's side of the other, a space
//!   pair each on the outside of the other. Two stretches on one line, which
//!   the metal makes where it touches itself at a point, pair under both,
//!   where they touch, and only there.
//! - A pair meets at a corner where the stretches' projections on each other
//!   overlap by nothing, at a point or not at all; those that overlap face
//!   each other across a strip, which other checks read. Its nearest points
//!   are then an end of each, `gap` apart along them and `offset` across,
//!   and it meets under a distance `d` where gap² + offset² < d², strictly.
//! - Width pairs the stretches of each polygon of the merged metal, in which
//!   rectangles that meet at a corner alone are joined, and only those of
//!   one polygon. Space takes each rectangle with the others whose boxes come
//!   nearer than the space along both axes, merges them, and pairs the
//!   stretches of the merge's boundary on the rectangle's edges with the
//!   rest of it. So the boundary is cut
//!   where it leaves a rectangle: an edge that faces another across a gap
//!   is a corner where a rectangle's edge on it ends against the gap.
//! - Each stretch of a pair has a part near the other, its partial edge: its
//!   points nearer than `d` to the other stretch, from the other's low end
//!   less r to its high end plus r along it, r = √(d² − offset²), the band
//!   across the other and the circles of radius `d` about its ends. An end
//!   of a partial edge is a coordinate, or one plus or minus the root of a
//!   whole number, which is never a half: rounded to the nearest
//!   coordinate, which an integer square root finds exactly, without a tie.
//! - Shielding: a pair is dropped where another stretch of its polygon, or
//!   of its rectangle's merge, crosses the room between its partial edges:
//!   meets both sides that join their ends, low end to low end and high to
//!   high, at two points; or at a point that the two sides share, passing
//!   through it, neither of its ends on either side's line. The sides share
//!   points only where both partial edges are points, as each is where r
//!   rounds to the gap, a side then joining them, and where the partial
//!   edges lie on one line, touching. A stretch across the room that meets
//!   one side only doesn't shield, as a small rectangle diagonally between
//!   two corners, but one that leaves a corner of the room and crosses the
//!   other side does.
//! - Metal that touches itself at a point, two rectangles meeting at a corner
//!   alone, gives two pairs on lines through the point, of distance 0, under
//!   both the width and the space, which nothing shields: one meeting of
//!   each kind.
//! - The distance of a meeting is Python's, `math.sqrt` of the exact square,
//!   correctly rounded (`python_distance`), and the meetings are in Python's
//!   order by it, which ties where the squares don't.
//!
//! The arithmetic is integer throughout: i64 coordinates, i128 differences
//! and products, u128 squares, for a width and a space up to 2^61 nm
//! (`MAX_DISTANCE`), so that the answer is the same wherever the
//! rectangles move. A crossing of a side is a rational point, which the
//! crate compares through products of integers, never computes; the only
//! floats are the distances that it gives, made from their exact squares.
//!
//! Where KLayout's doubles and integers part from the exact geometry, the
//! crate gives the exact answer, and its tests name each recorded case
//! where that differs from KLayout's (cornered_tests.rs, `EXACT`): a pair at
//! the distance itself, which KLayout's doubles find on long edges, where
//! they cancel; a partial edge shorter than KLayout's tolerance, 1e-10 of
//! its edge, which KLayout drops; and a stretch whose two crossings of the
//! sides KLayout rounds to one grid point, and then reads as the one point
//! that the sides share. And KLayout's space check misses the corners of a
//! rectangle whose box grown by the space passes its 32-bit coordinates,
//! which the crate finds (`corners_within_the_space_of_klayout_s_limits`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use geometry::Rect;

/// The rule under which the metal meets itself: its least width, across
/// it, or its least space, outside it. Ordered as Python orders their
/// names, "space" before "width".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Space,
    Width,
}

/// Where one net's merged metal meets itself corner to corner under a rule
/// (connectivity.py's `Cornered`): the rule's kind, the square of the
/// distance, exact, the distance as Python computes it (`python_distance`),
/// and the two nearest points, the lesser first, one point twice where the
/// metal touches itself at a corner. Ordered as Python orders its tuple,
/// by kind, distance, in IEEE 754's total order (`ordering`), first point
/// and second, and then by the square, which
/// tells apart two squares whose float distances are equal. Equal where
/// the order says so, the distance by its bits, so that a set keeps each
/// value once; the crate computes the distance from the square, as Python
/// does, so that equal squares give equal distances.
///
/// Mirrored: `ledare.layout.connectivity.Cornered`.
#[derive(Clone, Copy, Debug)]
pub struct Cornered {
    pub kind: Kind,
    pub squared: u128,
    pub distance: f64,
    pub first: (i64, i64),
    pub second: (i64, i64),
}

impl Ord for Cornered {
    fn cmp(&self, other: &Cornered) -> Ordering {
        ordering(self).cmp(&ordering(other))
    }
}

impl PartialOrd for Cornered {
    fn partial_cmp(&self, other: &Cornered) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Cornered {
    fn eq(&self, other: &Cornered) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Cornered {}

/// What `m` orders by: Python's tuple, and then the square, the distance in
/// IEEE 754's total order (`Total`). The distances that `cornered` makes are
/// roots, never negative nor NaN, which that orders as Python's < does; a
/// caller may build any other, which it orders too.
fn ordering(m: &Cornered) -> (Kind, Total, (i64, i64), (i64, i64), u128) {
    (m.kind, Total(m.distance), m.first, m.second, m.squared)
}

/// A float in IEEE 754's total order, as `f64::total_cmp` gives it: -0.0
/// before +0.0, the NaNs at the two ends by their signs, and two floats
/// equal where their bits are.
#[derive(Clone, Copy, Debug)]
struct Total(f64);

impl Ord for Total {
    fn cmp(&self, other: &Total) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl PartialOrd for Total {
    fn partial_cmp(&self, other: &Total) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Total {
    fn eq(&self, other: &Total) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Total {}

/// The meeting of `kind` between two points, given in either order: the
/// lesser first, and the square of their distance from their differences
/// along each axis.
fn meeting_at(kind: Kind, points: ((i64, i64), (i64, i64))) -> Cornered {
    let mut ends = [points.0, points.1];
    ends.sort_unstable();
    let [first, second] = ends;
    let squared = [first.0.abs_diff(second.0), first.1.abs_diff(second.1)]
        .into_iter()
        .map(|d| u128::from(d) * u128::from(d))
        .sum();
    Cornered {
        kind,
        squared,
        distance: python_distance(squared),
        first,
        second,
    }
}

/// The distance whose square is `squared`, as connectivity.py computes it:
/// `math.sqrt` of the int, which Python first rounds to the nearest float,
/// ties to even, as Rust's cast does, and then roots, correctly rounded,
/// as IEEE 754 requires of every platform's square root, WebAssembly's
/// too. Not libm's `pow (x, 0.5)`, which needn't round correctly, and
/// whose root of 3541 glibc's gives a bit high.
pub fn python_distance(squared: u128) -> f64 {
    (squared as f64).sqrt()
}

/// The largest width or space that `cornered` takes: then a pair's partial
/// edges and the sides that join them stand within twice the distance along
/// them and the distance across, so that every product that compares a
/// point with a side holds in 128 bits.
pub const MAX_DISTANCE: i64 = 1 << 61;

/// Where the merged metal of `rects`, one net's on a layer, meets itself
/// corner to corner nearer than `width` inside it or `space` outside it
/// (the crate's doc), each meeting once, in Python's order. A width or a
/// space of 0 finds none. Panics on a width or a space below 0, which the
/// decks' checks refuse, or past `MAX_DISTANCE`. An empty rectangle, which
/// Python's `Rect` refuses, covers nothing.
pub fn cornered(rects: &[Rect], width: i64, space: i64) -> Vec<Cornered> {
    let taken = 0..=MAX_DISTANCE;
    assert!(
        taken.contains(&width) && taken.contains(&space),
        "a width {width} or a space {space} below 0 or past 2^61"
    );
    let rects: Vec<Rect> = rects
        .iter()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .copied()
        .collect();
    let mut found = BTreeSet::new();
    if width > 0 {
        for polygon in polygons(&rects).0 {
            // A rectangle alone has no corner pair: each of its edges faces
            // the opposite one along its whole length.
            if polygon.len() > 1 {
                let members: Vec<Rect> = polygon.iter().map(|&k| rects[k]).collect();
                let edges = Edges::new(boundary(&members));
                edges.meetings(Kind::Width, width, |i, j| i < j, &mut found);
            }
        }
    }
    if space > 0 {
        let boxes = Index::new(rects.iter().map(Bounds::of_rect).collect());
        for k in 0..rects.len() {
            spaces_of(&rects, &boxes, k, space, &mut found);
        }
    }
    found.into_iter().collect()
}

/// The space meetings of the `k`th of `rects` under `space`: of its merge
/// with the others whose boxes come nearer than the space along both axes,
/// the boundary's stretches on its edges, its own, each paired with the
/// rest, all of them shields.
fn spaces_of(rects: &[Rect], boxes: &Index, k: usize, space: i64, found: &mut BTreeSet<Cornered>) {
    let rect = &rects[k];
    // Nearer than the space: within the space less a nm, as coordinates
    // are whole.
    let near = Bounds::of_rect(rect).grown(i128::from(space) - 1);
    let mut merged = vec![*rect];
    boxes.each_meeting(&near, |j| {
        if j != k {
            merged.push(rects[j]);
        }
        false
    });
    // A rectangle alone faces nothing of its own outside it.
    if merged.len() == 1 {
        return;
    }
    // Each stretch, and whether it is on the rectangle's edges.
    let (mut stretches, mut owned) = (Vec::new(), Vec::new());
    for stretch in boundary(&merged) {
        let (on, beyond) = stretch.cut_by(rect);
        for (part, own) in on
            .into_iter()
            .map(|s| (s, true))
            .chain(beyond.into_iter().map(|s| (s, false)))
        {
            stretches.push(part);
            owned.push(own);
        }
    }
    Edges::new(stretches).meetings(Kind::Space, space, |i, j| owned[i] && !owned[j], found);
}

/// A closed stretch of a line, from `low` to `high`, wide enough for a
/// query grown past 64 bits.
#[derive(Clone, Copy, Debug)]
struct Span {
    low: i128,
    high: i128,
}

impl Span {
    fn new(a: impl Into<i128>, b: impl Into<i128>) -> Span {
        let (a, b) = (a.into(), b.into());
        Span {
            low: a.min(b),
            high: a.max(b),
        }
    }

    /// Whether the two share a point: neither ends before the other starts.
    fn meets(&self, other: &Span) -> bool {
        !(self.high < other.low || other.high < self.low)
    }

    /// The least span that holds both.
    fn with(&self, other: &Span) -> Span {
        Span::new(self.low.min(other.low), self.high.max(other.high))
    }

    /// It, `by` further out at each end.
    fn widened(&self, by: i128) -> Span {
        Span::new(self.low - by, self.high + by)
    }
}

/// A closed box, of a rectangle, a stretch or a query: its span along x and
/// its span along y.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    x: Span,
    y: Span,
}

impl Bounds {
    fn of_rect(r: &Rect) -> Bounds {
        Bounds {
            x: Span::new(r.x0, r.x1),
            y: Span::new(r.y0, r.y1),
        }
    }

    /// It, `by` further out on every side.
    fn grown(&self, by: i128) -> Bounds {
        Bounds {
            x: self.x.widened(by),
            y: self.y.widened(by),
        }
    }

    /// Whether the boxes share a point, which they do where their spans
    /// along each axis do.
    fn meets(&self, other: &Bounds) -> bool {
        self.x.meets(&other.x) && self.y.meets(&other.y)
    }

    /// The least box that holds both.
    fn hull(&self, other: &Bounds) -> Bounds {
        Bounds {
            x: self.x.with(&other.x),
            y: self.y.with(&other.y),
        }
    }

    /// Its middle along x or y, doubled, so whole.
    fn middle(&self, along_x: bool) -> i128 {
        let span = if along_x { self.x } else { self.y };
        span.low + span.high
    }
}

/// Boxes, indexed to find those that meet a box: a tree of halves, each
/// node holding the least box around its items', split at the median of
/// their middles along the axis on which those spread wider, down to a few
/// items a leaf.
struct Index {
    boxes: Vec<Bounds>,
    /// The items, each node's a run of them.
    items: Vec<usize>,
    nodes: Vec<Node>,
}

struct Node {
    hull: Bounds,
    from: usize,
    to: usize,
    halves: Option<(usize, usize)>,
}

/// The most items of a leaf.
const LEAF: usize = 8;

impl Index {
    fn new(boxes: Vec<Bounds>) -> Index {
        let mut index = Index {
            items: (0..boxes.len()).collect(),
            boxes,
            nodes: Vec::new(),
        };
        if !index.boxes.is_empty() {
            index.split(0, index.items.len());
        }
        index
    }

    /// The node of the items from `from` to `to`, and its halves', by
    /// index.
    fn split(&mut self, from: usize, to: usize) -> usize {
        let boxes = &self.boxes;
        let run = &mut self.items[from..to];
        let hull = run
            .iter()
            .map(|&k| boxes[k])
            .reduce(|a, b| a.hull(&b))
            .expect("a node of items");
        let node = self.nodes.len();
        self.nodes.push(Node {
            hull,
            from,
            to,
            halves: None,
        });
        if run.len() > LEAF {
            let spread = |along_x: bool| {
                let middles = run.iter().map(|&k| boxes[k].middle(along_x));
                middles.clone().max().unwrap_or(0) - middles.min().unwrap_or(0)
            };
            let along_x = spread(true) >= spread(false);
            let half = run.len() / 2;
            run.select_nth_unstable_by_key(half, |&k| boxes[k].middle(along_x));
            let low = self.split(from, from + half);
            let high = self.split(from + half, to);
            self.nodes[node].halves = Some((low, high));
        }
        node
    }

    /// Calls `each` with every item whose box meets `query`, until it
    /// returns true; whether one did.
    fn each_meeting(&self, query: &Bounds, mut each: impl FnMut(usize) -> bool) -> bool {
        let mut pending: Vec<usize> = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![0]
        };
        while let Some(n) = pending.pop() {
            let node = &self.nodes[n];
            if !node.hull.meets(query) {
                continue;
            }
            match node.halves {
                Some((low, high)) => pending.extend([low, high]),
                None => {
                    for &k in &self.items[node.from..node.to] {
                        if self.boxes[k].meets(query) && each(k) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// `rects`' indices grouped into the polygons of their merge, rectangles
/// that meet, at a corner too, joined, and the nodes of its tree that it
/// visited. A sweep along x over a tree of halves of the units of y: each
/// y of a rectangle's side a unit, and each stretch between two of them
/// another, so that two closed spans meet where they share a unit. Each
/// rectangle that the sweep is within stands at the nodes that its span
/// covers whole, and as it starts is joined to each one that it meets:
/// those at the nodes on its way down, which cover part of its span, and
/// those below the nodes where it stands, within it. The rectangles at one
/// node meet, so that one of them stands for all; and a node says where all
/// the rectangles at it and below lie in one polygon, until one comes below
/// it that doesn't, so that a start visits only the nodes below it that have
/// changed. At a line, starts come before ends, so that rectangles that meet
/// on it join.
fn polygons(rects: &[Rect]) -> (Vec<Vec<usize>>, usize) {
    let mut sets = Sets::new(rects.len());
    // The units of y: the i-th of the sides' ys, from the least, unit 2 i,
    // and the stretch above it, to the next, unit 2 i + 1.
    let unit: BTreeMap<i64, usize> = rects
        .iter()
        .flat_map(|r| [r.y0, r.y1])
        .collect::<BTreeSet<i64>>()
        .into_iter()
        .enumerate()
        .map(|(i, y)| (y, 2 * i))
        .collect();
    if unit.is_empty() {
        return (sets.groups(), 0);
    }
    let mut tree = Stabs::new(2 * unit.len() - 1);
    // The units of a rectangle's span, from its bottom's to its top's,
    // half-open.
    let span = |k: usize| (unit[&rects[k].y0], unit[&rects[k].y1] + 1);
    for line in lines_of(rects).into_values() {
        for &k in &line.starting {
            tree.join(1, (0, tree.units), span(k), k, &mut sets);
            tree.enter(1, (0, tree.units), span(k), k, &mut sets);
        }
        for &k in &line.ending {
            tree.leave(1, (0, tree.units), span(k));
        }
    }
    (sets.groups(), tree.visits)
}

/// The rectangles that start on a line of x, and those that end on it, by
/// index: a sweep takes those that start before those that end, so that
/// rectangles that meet on the line join.
#[derive(Default)]
struct Line {
    starting: Vec<usize>,
    ending: Vec<usize>,
}

/// Each line of x where some of `rects` start or end, from the least.
fn lines_of(rects: &[Rect]) -> BTreeMap<i64, Line> {
    let mut lines: BTreeMap<i64, Line> = BTreeMap::new();
    for (k, r) in rects.iter().enumerate() {
        lines.entry(r.x0).or_default().starting.push(k);
        lines.entry(r.x1).or_default().ending.push(k);
    }
    lines
}

/// The rectangles that `polygons`' sweep is within, over a tree of halves
/// of the units of y, the root node 1 and node n's halves 2n and 2n + 1: at
/// each node, how many stand there (`here`) and one of them (`one`), how
/// many stand there or below (`within`), and a rectangle in whose polygon
/// all of those lie, where that is known (`alike`).
struct Stabs {
    units: usize,
    here: Vec<u32>,
    one: Vec<usize>,
    within: Vec<u32>,
    alike: Vec<Option<usize>>,
    visits: usize,
}

impl Stabs {
    fn new(units: usize) -> Stabs {
        let nodes = 4 * units;
        Stabs {
            units,
            here: vec![0; nodes],
            one: vec![0; nodes],
            within: vec![0; nodes],
            alike: vec![None; nodes],
            visits: 0,
        }
    }

    /// Joins `k`, whose units are `span`, to each rectangle that it meets
    /// at or below `node`, which covers the units `at`.
    fn join(
        &mut self,
        node: usize,
        at: (usize, usize),
        span: (usize, usize),
        k: usize,
        sets: &mut Sets,
    ) {
        if span.1 <= at.0 || at.1 <= span.0 || self.within[node] == 0 {
            return;
        }
        self.visits += 1;
        if span.0 <= at.0 && at.1 <= span.1 {
            self.gather(node, at, k, sets);
            return;
        }
        if self.here[node] > 0 {
            sets.join(k, self.one[node]);
        }
        let middle = at.0 + (at.1 - at.0) / 2;
        self.join(2 * node, (at.0, middle), span, k, sets);
        self.join(2 * node + 1, (middle, at.1), span, k, sets);
    }

    /// Joins `k` to every rectangle at or below `node`, which `k`'s span
    /// covers whole, and says that all of them lie in its polygon. A node
    /// where one stands says its polygon (`enter`), and goes on saying it
    /// while one does, as every rectangle that comes through the node meets
    /// it: so where none says, none stands at the node, only below it.
    fn gather(&mut self, node: usize, at: (usize, usize), k: usize, sets: &mut Sets) {
        if self.within[node] == 0 {
            return;
        }
        self.visits += 1;
        if let Some(alike) = self.alike[node] {
            sets.join(k, alike);
            return;
        }
        if at.1 - at.0 > 1 {
            let middle = at.0 + (at.1 - at.0) / 2;
            self.gather(2 * node, (at.0, middle), k, sets);
            self.gather(2 * node + 1, (middle, at.1), k, sets);
        }
        self.alike[node] = Some(k);
    }

    /// Stands `k`, joined to all that it meets, at the nodes that its
    /// `span` covers whole: all there and below now lie in its polygon. A
    /// node above them that held only another polygon's no longer does.
    fn enter(
        &mut self,
        node: usize,
        at: (usize, usize),
        span: (usize, usize),
        k: usize,
        sets: &mut Sets,
    ) {
        if span.1 <= at.0 || at.1 <= span.0 {
            return;
        }
        self.visits += 1;
        self.within[node] += 1;
        if span.0 <= at.0 && at.1 <= span.1 {
            if self.here[node] == 0 {
                self.one[node] = k;
            }
            self.here[node] += 1;
            self.alike[node] = Some(k);
            return;
        }
        if let Some(alike) = self.alike[node]
            && sets.name(alike) != sets.name(k)
        {
            self.alike[node] = None;
        }
        let middle = at.0 + (at.1 - at.0) / 2;
        self.enter(2 * node, (at.0, middle), span, k, sets);
        self.enter(2 * node + 1, (middle, at.1), span, k, sets);
    }

    /// Takes away a rectangle whose units are `span`, which stood at the
    /// nodes that it covers whole. What a node says of the polygon of those
    /// below it holds of fewer.
    fn leave(&mut self, node: usize, at: (usize, usize), span: (usize, usize)) {
        if span.1 <= at.0 || at.1 <= span.0 {
            return;
        }
        self.visits += 1;
        self.within[node] -= 1;
        if span.0 <= at.0 && at.1 <= span.1 {
            self.here[node] -= 1;
            return;
        }
        let middle = at.0 + (at.1 - at.0) / 2;
        self.leave(2 * node, (at.0, middle), span);
        self.leave(2 * node + 1, (middle, at.1), span);
    }
}

/// A union-find of `n` items by index: each item's parent, a root its own,
/// and each root's count, the smaller set hung under the larger.
struct Sets {
    parent: Vec<usize>,
    count: Vec<usize>,
}

impl Sets {
    fn new(n: usize) -> Sets {
        Sets {
            parent: (0..n).collect(),
            count: vec![1; n],
        }
    }

    /// The root of `k`'s set, found up its parents, each item on the way
    /// then hung from the root directly.
    fn name(&mut self, k: usize) -> usize {
        let mut root = k;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut at = k;
        while at != root {
            let up = self.parent[at];
            self.parent[at] = root;
            at = up;
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.name(a), self.name(b));
        if a != b {
            let (big, small) = if self.count[a] < self.count[b] {
                (b, a)
            } else {
                (a, b)
            };
            self.parent[small] = big;
            self.count[big] += self.count[small];
        }
    }

    /// Each set's items, ascending, the sets by their least item.
    fn groups(&mut self) -> Vec<Vec<usize>> {
        let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for k in 0..self.parent.len() {
            let root = self.name(k);
            by_root.entry(root).or_default().push(k);
        }
        let mut groups: Vec<Vec<usize>> = by_root.into_values().collect();
        groups.sort_unstable_by_key(|g| g[0]);
        groups
    }
}

/// A stretch of a boundary along x (`along_x`) or along y: on the line
/// `line` across it, from `low` to `high` along it, low below high, with
/// the metal on the side `metal` of it, 1 toward greater coordinates across
/// it or -1 toward lesser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    along_x: bool,
    line: i64,
    low: i64,
    high: i64,
    metal: i8,
}

impl Stretch {
    /// Its point at `along` on its line, as (x, y).
    fn point(&self, along: i64) -> (i64, i64) {
        if self.along_x {
            (along, self.line)
        } else {
            (self.line, along)
        }
    }

    fn bounds(&self) -> Bounds {
        let (along, across) = (
            Span::new(self.low, self.high),
            Span::new(self.line, self.line),
        );
        if self.along_x {
            Bounds {
                x: along,
                y: across,
            }
        } else {
            Bounds {
                x: across,
                y: along,
            }
        }
    }

    /// Itself from `low` to `high` along it.
    fn between(&self, low: i64, high: i64) -> Stretch {
        Stretch { low, high, ..*self }
    }

    /// Its part on `rect`'s edges, of a positive length, if any, and the rest
    /// of it. A stretch of the merge's boundary that runs on the line of an
    /// edge of the rectangle, within the edge, has the metal on the
    /// rectangle's side, as the rectangle is metal: it is that edge's.
    fn cut_by(&self, rect: &Rect) -> (Option<Stretch>, Vec<Stretch>) {
        let (lines, span) = if self.along_x {
            ([rect.y0, rect.y1], (rect.x0, rect.x1))
        } else {
            ([rect.x0, rect.x1], (rect.y0, rect.y1))
        };
        let shared = (self.low.max(span.0), self.high.min(span.1));
        let own = (lines.contains(&self.line) && shared.0 < shared.1).then_some(shared);
        let rest = runs(&[&[(self.low, self.high)], own.as_slice()], |d| {
            d[0] > 0 && d[1] == 0
        });
        (
            own.map(|(low, high)| self.between(low, high)),
            rest.into_iter()
                .map(|(low, high)| self.between(low, high))
                .collect(),
        )
    }
}

/// The boundary of the union of `rects`, each stretch as long as it runs:
/// those along y, on lines of x, by a sweep along x (`sweep`); and those
/// along x, the same sweep's of the rectangles turned about the diagonal, x
/// for y, which turns them back.
fn boundary(rects: &[Rect]) -> Vec<Stretch> {
    let mut found = sweep(rects);
    let turned: Vec<Rect> = rects
        .iter()
        .map(|r| Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        })
        .collect();
    found.extend(
        sweep(&turned)
            .into_iter()
            .map(|s| Stretch { along_x: true, ..s }),
    );
    found
}

/// The stretches along y of the union of `rects`, on the lines of x where
/// a rectangle starts or ends. On such a line, the metal lies after it
/// where those that start there cover and those that end don't, and before
/// it the other way about, both where no rectangle that runs on across the
/// line covers: what that leaves bare of the line within the starting and
/// ending spans, the cover once those that end have left and before those
/// that start have come.
fn sweep(rects: &[Rect]) -> Vec<Stretch> {
    let mut found = Vec::new();
    let mut cover = Cover::new(rects.iter().flat_map(|r| [r.y0, r.y1]).collect());
    for (line, those) in lines_of(rects) {
        let spans = |ks: &[usize]| -> Vec<(i64, i64)> {
            ks.iter().map(|&k| (rects[k].y0, rects[k].y1)).collect()
        };
        let (starting, ending) = (spans(&those.starting), spans(&those.ending));
        for &(low, high) in &ending {
            cover.add(low, high, -1);
        }
        let across = match (starting.as_slice(), ending.as_slice()) {
            ([span], []) | ([], [span]) => cover.bare(&[*span]),
            _ => cover.bare(&runs(&[&starting, &ending], |d| d[0] + d[1] > 0)),
        };
        for &(low, high) in &starting {
            cover.add(low, high, 1);
        }
        for (metal, of, not) in [(1, 0, 1), (-1, 1, 0)] {
            let sides = if starting.is_empty() != ending.is_empty() {
                // Only rectangles that start, or only ones that end: the
                // metal is on their side wherever the line is bare across,
                // which lies within their spans, and nowhere on the other.
                if [&starting, &ending][of].is_empty() {
                    Vec::new()
                } else {
                    runs(&[&across], |d| d[0] > 0)
                }
            } else {
                runs(&[&starting, &ending, &across], |d| {
                    d[of] > 0 && d[not] == 0 && d[2] > 0
                })
            };
            found.extend(sides.into_iter().map(|(low, high)| Stretch {
                along_x: false,
                line,
                low,
                high,
                metal,
            }));
        }
    }
    found
}

/// The runs where `keeps` holds of how many intervals of each of `lists`
/// cover a stretch of a line, each of a positive length and as long as it
/// runs, from low to high: a sweep over the intervals' ends, which at each
/// coordinate counts every interval that starts there and every one that
/// ends before it asks, so that intervals of a list that touch run on as
/// one. An interval of no length counts nowhere.
fn runs(lists: &[&[(i64, i64)]], keeps: impl Fn(&[i32]) -> bool) -> Vec<(i64, i64)> {
    let mut ends: Vec<(i64, usize, i32)> =
        Vec::with_capacity(2 * lists.iter().map(|l| l.len()).sum::<usize>());
    for (k, list) in lists.iter().enumerate() {
        for &(low, high) in list.iter().filter(|(low, high)| low < high) {
            ends.extend([(low, k, 1), (high, k, -1)]);
        }
    }
    ends.sort_unstable();
    // At most three lists, as the crate asks.
    let mut depths = [0; 3];
    let depths = &mut depths[..lists.len()];
    let mut found = Vec::new();
    let mut from = None;
    for at in ends.chunk_by(|a, b| a.0 == b.0) {
        for &(_, k, by) in at {
            depths[k] += by;
        }
        match (from, keeps(depths)) {
            (None, true) => from = Some(at[0].0),
            (Some(start), false) => {
                found.push((start, at[0].0));
                from = None;
            }
            _ => {}
        }
    }
    found
}

/// How many rectangles cover each piece between consecutive cuts along a
/// line, in a tree of halves of the pieces: each node counts the
/// rectangles that cover all its pieces and not all its parent's, and
/// knows whether, by those counts at and below it, none covers any of its
/// pieces, and whether one is uncovered. The uncovered pieces of a range
/// are found through the nodes that hold some, and the rest skipped.
struct Cover {
    cuts: Vec<i64>,
    count: Vec<u32>,
    all_bare: Vec<bool>,
    some_bare: Vec<bool>,
}

impl Cover {
    fn new(mut cuts: Vec<i64>) -> Cover {
        cuts.sort_unstable();
        cuts.dedup();
        let nodes = 4 * cuts.len();
        Cover {
            cuts,
            count: vec![0; nodes],
            all_bare: vec![true; nodes],
            some_bare: vec![true; nodes],
        }
    }

    /// The pieces, by index.
    fn pieces(&self) -> usize {
        self.cuts.len() - 1
    }

    fn piece(&self, cut: i64) -> usize {
        self.cuts
            .binary_search(&cut)
            .expect("a cut of the rectangles")
    }

    /// Covers the pieces from `low` to `high`, both cuts, once more, by 1,
    /// or once less, by -1.
    fn add(&mut self, low: i64, high: i64, by: i32) {
        let (from, to) = (self.piece(low), self.piece(high));
        self.add_below(1, 0, self.pieces(), from, to, by);
    }

    fn add_below(
        &mut self,
        node: usize,
        start: usize,
        end: usize,
        from: usize,
        to: usize,
        by: i32,
    ) {
        if to <= start || end <= from {
            return;
        }
        if from <= start && end <= to {
            self.count[node] = self.count[node]
                .checked_add_signed(by)
                .expect("a rectangle removed once added");
        } else {
            let middle = start + (end - start) / 2;
            self.add_below(2 * node, start, middle, from, to, by);
            self.add_below(2 * node + 1, middle, end, from, to, by);
        }
        let leaf = end - start == 1;
        let covered = self.count[node] > 0;
        self.all_bare[node] =
            !covered && (leaf || self.all_bare[2 * node] && self.all_bare[2 * node + 1]);
        self.some_bare[node] =
            !covered && (leaf || self.some_bare[2 * node] || self.some_bare[2 * node + 1]);
    }

    /// The runs that nothing covers of `ranges`, disjoint closed intervals
    /// whose ends are cuts, from low to high, a run of pieces in a node of
    /// the tree each: `runs` joins those that touch.
    fn bare(&self, ranges: &[(i64, i64)]) -> Vec<(i64, i64)> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for &(low, high) in ranges {
            let (from, to) = (self.piece(low), self.piece(high));
            self.bare_below(1, 0, self.pieces(), from, to, &mut runs);
        }
        runs.into_iter()
            .map(|(from, to)| (self.cuts[from], self.cuts[to]))
            .collect()
    }

    fn bare_below(
        &self,
        node: usize,
        start: usize,
        end: usize,
        from: usize,
        to: usize,
        runs: &mut Vec<(usize, usize)>,
    ) {
        if to <= start || end <= from || !self.some_bare[node] {
            return;
        }
        if from <= start && end <= to && self.all_bare[node] {
            runs.push((start, end));
            return;
        }
        let middle = start + (end - start) / 2;
        self.bare_below(2 * node, start, middle, from, to, runs);
        self.bare_below(2 * node + 1, middle, end, from, to, runs);
    }
}

/// The stretches of a polygon, or of a rectangle's merge, indexed by their
/// boxes.
struct Edges {
    stretches: Vec<Stretch>,
    index: Index,
}

impl Edges {
    fn new(stretches: Vec<Stretch>) -> Edges {
        let index = Index::new(stretches.iter().map(Stretch::bounds).collect());
        Edges { stretches, index }
    }

    /// Into `found`, the meetings of each pair of the stretches that
    /// `pairs` admits, by their indices, under `kind`'s rule and the
    /// distance `d`, that no other stretch shields.
    fn meetings(
        &self,
        kind: Kind,
        d: i64,
        pairs: impl Fn(usize, usize) -> bool,
        found: &mut BTreeSet<Cornered>,
    ) {
        for (i, e) in self.stretches.iter().enumerate() {
            // A partner comes nearer than d along both axes, so within d
            // less a nm.
            let near = e.bounds().grown(i128::from(d) - 1);
            self.index.each_meeting(&near, |j| {
                if pairs(i, j)
                    && let Some(pair) = Pair::of(kind, e, &self.stretches[j], d)
                    && !self.shielded(&pair, i, j)
                {
                    found.insert(meeting_at(kind, pair.near));
                }
                false
            });
        }
    }

    /// Whether a stretch other than the pair's own, the `i`th and the
    /// `j`th, shields it.
    fn shielded(&self, pair: &Pair, i: usize, j: usize) -> bool {
        let room = pair.room();
        self.index.each_meeting(&room, |k| {
            k != i && k != j && pair.shielded_by(&self.stretches[k])
        })
    }
}

/// A point in a pair's frame: `u` along its stretches, `v` across them, the
/// coordinate of their lines.
type Framed = (i128, i128);

/// A side that joins an end of a pair's partial edge on one line to an end
/// of the other's, from the first to the second, in the pair's frame.
#[derive(Clone, Copy, Debug)]
struct Side {
    from: Framed,
    to: Framed,
}

/// Two stretches that meet at a corner under a rule: the nearest ends of
/// each, and the sides that join their
/// partial edges' ends, low to low and high to high, in the pair's frame,
/// and whether those share points (`shared`). They share none where the
/// room between the partial edges is a trapezoid; all, where both partial
/// edges are points, which one side then joins, as each is where r rounds
/// to the gap, and then the other is too; and the point where the two
/// touch, where they lie on one line. Sides that share points lie on one
/// line.
struct Pair {
    along_x: bool,
    near: ((i64, i64), (i64, i64)),
    sides: [Side; 2],
    shared: bool,
}

/// The nearest whole number to √`n`. √n passes s + 1/2, s = ⌊√n⌋, where n
/// passes (s + 1/2)² = s² + s + 1/4, that is, as n is whole, s² + s: never
/// a tie.
fn rounded_root(n: u128) -> u128 {
    let s = n.isqrt();
    if n - s * s > s { s + 1 } else { s }
}

impl Pair {
    /// Where `e` and `g` meet at a corner under `kind`'s rule nearer than
    /// `d`: along one axis; their projections on each other overlapping by
    /// nothing, `gap` apart along them, and `offset` across, gap² + offset²
    /// under d²; and on the rule's sides, the metal on opposite sides of the
    /// two, each on the metal's side of the other for a width and outside
    /// it for a space, or on one line, under both, where they touch. With
    /// their partial edges, each the stretch's part from the other's low end
    /// less r to its high end plus r, r = √(d² − offset²), rounded.
    fn of(kind: Kind, e: &Stretch, g: &Stretch, d: i64) -> Option<Pair> {
        if e.along_x != g.along_x {
            return None;
        }
        let d = i128::from(d);
        let gap =
            (i128::from(g.low) - i128::from(e.high)).max(i128::from(e.low) - i128::from(g.high));
        let offset = i128::from(g.line) - i128::from(e.line);
        if gap < 0 || gap >= d || offset.abs() >= d {
            return None;
        }
        // Each under 2^61, their squares' sum under 2^123.
        let (gap, across, d) = (gap.unsigned_abs(), offset.unsigned_abs(), d.unsigned_abs());
        let squared = gap * gap + across * across;
        if squared >= d * d {
            return None;
        }
        // Which side of e's line g's is on, toward e's metal 1, away -1.
        let side = offset.signum() * i128::from(e.metal);
        let ruled = match (side, kind) {
            (1, Kind::Width) | (-1, Kind::Space) => true,
            (0, _) => gap == 0,
            _ => false,
        };
        if e.metal == g.metal || !ruled {
            return None;
        }
        let r = rounded_root(d * d - across * across) as i128;
        let part = |s: &Stretch, of: &Stretch| -> (i128, i128) {
            (
                i128::from(s.low).max(i128::from(of.low) - r),
                i128::from(s.high).min(i128::from(of.high) + r),
            )
        };
        let (ep, gp) = (part(e, g), part(g, e));
        let (ev, gv) = (i128::from(e.line), i128::from(g.line));
        let sides = [
            Side {
                from: (ep.0, ev),
                to: (gp.0, gv),
            },
            Side {
                from: (ep.1, ev),
                to: (gp.1, gv),
            },
        ];
        // Their nearest ends: e's high and g's low where g lies beyond e
        // along them, else e's low and g's high.
        let (en, gn) = if g.low >= e.high {
            (e.high, g.low)
        } else {
            (e.low, g.high)
        };
        Some(Pair {
            along_x: e.along_x,
            near: (e.point(en), g.point(gn)),
            sides,
            shared: across == 0 || ep.0 == ep.1,
        })
    }

    /// The box that holds both sides, in x and y: where a shield stands.
    fn room(&self) -> Bounds {
        let [a, b] = self.sides;
        let span = |f: fn(&Framed) -> i128| {
            Span::new(f(&a.from), f(&a.to)).with(&Span::new(f(&b.from), f(&b.to)))
        };
        let (along, across) = (span(|p| p.0), span(|p| p.1));
        if self.along_x {
            Bounds {
                x: along,
                y: across,
            }
        } else {
            Bounds {
                x: across,
                y: along,
            }
        }
    }

    /// Whether `q` crosses the room between the pair's partial edges: meets
    /// both sides at two points, or at a point that they share, passing
    /// through it, neither of its ends on either side's line. No stretch
    /// runs along a side: a side runs along an axis only where the partial
    /// edges lie on one line, and the others' stretches there meet theirs
    /// at a point at most. So `q` meets a side at one point or none; where
    /// the sides share none, at two points if it meets both, and where they
    /// share points, at one, which they share, on the one line of both.
    fn shielded_by(&self, q: &Stretch) -> bool {
        let q = Crossing::framed(q, self.along_x);
        let [low, high] = self.sides;
        if !q.meets(&low) || !q.meets(&high) {
            return false;
        }
        !self.shared || !q.ends().iter().any(|&p| low.lines(p))
    }
}

impl Side {
    /// Whether `p` is on its line, by the cross product of its run and p's
    /// from its start: each product of a run within 2^62 and a difference
    /// within 2^64, under 2^127.
    fn lines(&self, p: Framed) -> bool {
        let (du, dv) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        du * (p.1 - self.from.1) == dv * (p.0 - self.from.0)
    }
}

/// A stretch in a pair's frame: parallel to the pair's stretches, on the
/// line `v` from `u` `low` to `high`, or across them, on the line `u` from
/// `v` `low` to `high`.
struct Crossing {
    parallel: bool,
    line: i128,
    low: i128,
    high: i128,
}

impl Crossing {
    fn framed(q: &Stretch, along_x: bool) -> Crossing {
        Crossing {
            parallel: q.along_x == along_x,
            line: q.line.into(),
            low: q.low.into(),
            high: q.high.into(),
        }
    }

    /// Its point at `along`, in the frame.
    fn at(&self, along: i128) -> Framed {
        if self.parallel {
            (along, self.line)
        } else {
            (self.line, along)
        }
    }

    fn ends(&self) -> [Framed; 2] {
        [self.at(self.low), self.at(self.high)]
    }

    /// Whether it meets `side`, exactly. In its own coordinates, `a` along
    /// it and `c` across, the side runs from `from` to `to`; where it
    /// crosses the line c = `self.line`, its point along is a fraction,
    /// which products of whole numbers compare with the stretch's ends: a
    /// run of the side, within 2^62, by a difference of 64-bit coordinates,
    /// under 2^126.
    fn meets(&self, side: &Side) -> bool {
        let swap = |(u, v): Framed| if self.parallel { (u, v) } else { (v, u) };
        let ((a0, c0), (a1, c1)) = (swap(side.from), swap(side.to));
        if c0 == c1 {
            // The side runs along the stretch, on its line or not.
            return c0 == self.line && self.low <= a0.max(a1) && a0.min(a1) <= self.high;
        }
        if self.line < c0.min(c1) || c0.max(c1) < self.line {
            return false;
        }
        // The crossing at a0 + t (a1 − a0) / w along, w > 0.
        let (mut t, mut w) = (self.line - c0, c1 - c0);
        if w < 0 {
            (t, w) = (-t, -w);
        }
        let run = t * (a1 - a0);
        (self.low - a0) * w <= run && run <= (self.high - a0) * w
    }
}

#[cfg(test)]
#[path = "cornered_tests.rs"]
mod tests;
