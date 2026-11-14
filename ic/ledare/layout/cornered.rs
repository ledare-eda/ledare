//! Where one net's merged metal on a layer meets itself corner to corner
//! nearer than a width inside it or a space outside it, as KLayout 0.30.12's
//! width and space checks of a flat region find it: connectivity.py's
//! `cornered`, which runs `width_check(width, False, Euclidian)` and
//! `space_check(space, False, Euclidian)` on a `Region` of the rectangles
//! and keeps the edge pairs whose edges, projected on each other, overlap
//! by nothing, each by its two nearest ends. Canonical Rust, which the
//! lowering calls at the port's swap (proposals/lowering_in_rust.md,
//! "Helpers outside the package"); nothing reads it before. It gives
//! Python's `sorted(set(...))` of its `Cornered`s, distances and order
//! included, as the DRC decks, which run KLayout, would flag them, and its
//! tests hold it to KLayout's answers on cases chosen by what they tell
//! apart, which cornered_update records in testdata/cornered.txtpb
//! (cornered_answers.py).
//!
//! What KLayout compares, by its source (src/db/db):
//!
//! - Edges, each with the metal on its right (dbPolygon.h). Of two edges,
//!   only an antiparallel pair is checked: `ignore_angle` defaults to 90
//!   (gsiDeclDbRegion.cc's `width2` and `space2`), and
//!   `EdgeRelationFilter::check` (dbEdgePairRelations.cc) drops a pair
//!   whose directions' scalar product isn't negative. So perpendicular
//!   edges, whose product is 0, never pair, nor parallel ones that run the
//!   same way. A width pair has each edge on the metal's side of the
//!   other, a space pair each on the outside (`euclidian_near_part_of_edge`,
//!   on the edges turned to the width's orientation). Two edges on one
//!   line pair under both where they touch, and only there, as the default
//!   `zero_distance_mode`, `IncludeZeroDistanceWhenTouching`, counts them
//!   (`include_zero_flag`). Only the pairs whose boxes come nearer than the
//!   distance along both axes are checked (dbBoxScanner.h).
//! - The distance and the partial edges (`whole_edges` false) are KLayout's
//!   doubles: `euclidian_near_part_of_edge` finds the stretch of each edge
//!   within the circles of the distance about the other's ends and the
//!   band between, keeps it if it is longer than `db::epsilon` along the
//!   edge, and rounds its ends half away from zero. In exact arithmetic a
//!   pair meets where gap² + offset² < distance²; KLayout's doubles cancel
//!   on long edges and can find a stretch at the distance itself, rounded
//!   to a point (`near_part`), as the decks would.
//! - Width merges the region with the default `min_coherence` false, so
//!   that rectangles that meet at a corner alone are one polygon, and
//!   pairs the edges of each polygon alone (dbAsIfFlatRegion.cc's
//!   `run_single_polygon_check`). Space takes each rectangle as inserted,
//!   with the others whose boxes come nearer than the space along both
//!   axes (`bs_boxes_overlap`), merges them, and pairs the merged boundary's
//!   stretches on that rectangle's edges with the rest that reach its box
//!   grown by the space (`run_check`, and dbRegionLocalOperations.cc's
//!   `compute_results`). So the boundary is cut where it leaves a
//!   rectangle: an edge that faces another across a gap is a corner pair
//!   where a rectangle's edge on it ends against the gap.
//! - Shielding, on by default (`shielded` true): a pair is dropped where
//!   another edge of the same polygon, or of the same rectangle's merge,
//!   crosses both sides that join its partial edges' ends
//!   (dbRegionCheckUtils.cc's `shields`, on the pair as dbEdgePair.h's
//!   `normalize` turns it). An edge across the room between them that
//!   crosses one side only doesn't shield, as a small rectangle diagonally
//!   between two corners. Where both crossings round to one point
//!   (dbEdge.h's `Edge::intersect_point`, whose `div_exact`, dbEdge.cc,
//!   rounds a half down, and whose `contains` reads a distance in doubles),
//!   the edge shields only if its first end is off the side that starts at
//!   the pair's first partial edge and its second off the other side;
//!   which partial edge is first is the order in which the box scanner
//!   hands the pair to the check (`scan_ranks`).
//! - Metal that touches itself at a point, two rectangles meeting at a
//!   corner alone, gives two pairs on lines through the point, of distance
//!   0, under both the width and the space, which nothing shields: one
//!   meeting of each kind.
//! - The distance of a meeting is Python's, `math.sqrt` of the exact
//!   square, correctly rounded (`python_distance`), and the meetings are in
//!   Python's order by it, which ties where the squares don't.
//!
//! KLayout's doubles are copied operation by operation in its order, each
//! made from an integer difference, which on KLayout's 32-bit coordinates
//! is exactly the double that KLayout makes: bit for bit, as both builds of
//! KLayout do plain IEEE double operations. The pip wheel that Python calls
//! (lib_db, GCC 14.2.1) and the DRC decks' `strmrun`, which Bazel builds
//! with the pinned Clang and no `-march` (tools/klayout), are built for the
//! x86-64 baseline, and neither holds an FMA or AVX instruction, so that no
//! multiply and add is contracted; nor does Rust contract one. The rest is
//! integer: i64 coordinates, i128 differences and products, u128 squares,
//! for a width and a space up to 2^61 nm (`MAX_DISTANCE`), and the
//! answer is the same wherever the rectangles move. KLayout's merges, its
//! edge booleans' doubles and its other integers are exact on axis-aligned
//! rectangles of its 32-bit coordinates.
//!
//! What isn't exact: past the box scanner's 100 edges, two edges whose
//! boxes start at one x reach the check in an order that its sort leaves
//! open, which only two vertical edges that touch at a point do, and
//! nothing shields them.

use std::collections::BTreeSet;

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
/// and the two nearest points, ordered, one point twice where the metal
/// touches itself at a corner. Ordered as Python orders its tuple, by kind,
/// distance, first point and second, the float distance among them, which
/// ties where the squares don't, and then by the square. Equal where every
/// field is, the distance by its bits, as the order compares it, so that
/// equal values order equal; the crate computes the distance from the
/// square, so that its values are equal as Python's are.
#[derive(Clone, Copy, Debug)]
pub struct Cornered {
    pub kind: Kind,
    pub squared: u128,
    pub distance: f64,
    pub first: (i64, i64),
    pub second: (i64, i64),
}

impl Cornered {
    /// Every field, the distance by its bits, which `total_cmp` orders.
    fn key(&self) -> (Kind, u128, u64, (i64, i64), (i64, i64)) {
        (
            self.kind,
            self.squared,
            self.distance.to_bits(),
            self.first,
            self.second,
        )
    }
}

impl PartialEq for Cornered {
    fn eq(&self, other: &Cornered) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Cornered {}

impl std::hash::Hash for Cornered {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl Ord for Cornered {
    fn cmp(&self, other: &Cornered) -> std::cmp::Ordering {
        // A distance is never negative nor NaN: total_cmp is Python's <, and
        // Equal where the bits are, as `eq` has it.
        self.kind
            .cmp(&other.kind)
            .then(self.distance.total_cmp(&other.distance))
            .then(self.first.cmp(&other.first))
            .then(self.second.cmp(&other.second))
            .then(self.squared.cmp(&other.squared))
    }
}

impl PartialOrd for Cornered {
    fn partial_cmp(&self, other: &Cornered) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The distance whose square is `squared` as connectivity.py computes it,
/// `math.sqrt` of the exact square: the int rounded to the nearest float,
/// ties to even, as Rust's cast rounds it, and its square root, correctly
/// rounded, as IEEE 754 requires of every platform, WebAssembly's too.
/// Not libm's `pow (x, 0.5)`, which needn't round correctly: glibc's
/// differs from the root in the last bit for some squares, 3541 among them.
pub fn python_distance(squared: u128) -> f64 {
    (squared as f64).sqrt()
}

/// The largest width or space that `cornered` takes: the sides that join
/// a pair's partial edges, which shielding crosses, then span less than
/// 2^63 along each axis.
pub const MAX_DISTANCE: i64 = 1 << 61;

/// Where the merged metal of `rects`, one net's on a layer, meets itself
/// corner to corner nearer than `width` inside it or `space` outside it,
/// as KLayout's width and space checks find it (the crate's doc), each
/// once, ordered. A width or a space of 0 finds none. Panics on a width or
/// a space below 0, which KLayout refuses, or past `MAX_DISTANCE`.
pub fn cornered(rects: &[Rect], width: i64, space: i64) -> Vec<Cornered> {
    let within = 0..=MAX_DISTANCE;
    assert!(
        within.contains(&width) && within.contains(&space),
        "a width {width} or a space {space} below 0 or past 2^61"
    );
    // Python's rectangles are never empty; one that is covers nothing.
    let rects: Vec<Rect> = rects
        .iter()
        .copied()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .collect();
    let mut found = BTreeSet::new();
    if width > 0 {
        widths(&rects, width, &mut found);
    }
    if space > 0 {
        spaces(&rects, space, &mut found);
    }
    found.into_iter().collect()
}

type Point = (i64, i64);

/// A segment from `p1` to `p2`: an edge of the metal's boundary, with the
/// metal on its right, a part of one, or a side that joins two parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    p1: Point,
    p2: Point,
}

impl Edge {
    fn new(p1: Point, p2: Point) -> Edge {
        Edge { p1, p2 }
    }

    fn horizontal(&self) -> bool {
        self.p1.1 == self.p2.1
    }

    /// The coordinate across an axis-aligned edge: y of a horizontal one,
    /// x of a vertical one.
    fn across(&self) -> i64 {
        if self.horizontal() {
            self.p1.1
        } else {
            self.p1.0
        }
    }

    /// The coordinates along an axis-aligned edge, from its first point and
    /// its second.
    fn along(&self) -> (i64, i64) {
        if self.horizontal() {
            (self.p1.0, self.p2.0)
        } else {
            (self.p1.1, self.p2.1)
        }
    }

    /// Its span along, low and high.
    fn span(&self) -> (i64, i64) {
        let (a, b) = self.along();
        (a.min(b), a.max(b))
    }

    /// Whether it runs toward higher coordinates.
    fn rising(&self) -> bool {
        let (a, b) = self.along();
        b > a
    }

    /// The side across it that the metal is on, -1 or 1: on the right of
    /// its direction.
    fn inside(&self) -> i128 {
        match (self.horizontal(), self.rising()) {
            (true, true) | (false, false) => -1,
            (true, false) | (false, true) => 1,
        }
    }

    /// The point of its line at `along`.
    fn at(&self, along: i64) -> Point {
        if self.horizontal() {
            (along, self.p1.1)
        } else {
            (self.p1.0, along)
        }
    }

    /// Its stretch from `low` to `high` along it, in its direction.
    fn part(&self, low: i64, high: i64) -> Edge {
        let (a, b) = (self.at(low), self.at(high));
        if self.rising() {
            Edge::new(a, b)
        } else {
            Edge::new(b, a)
        }
    }

    fn bounds(&self) -> Bounds {
        Bounds {
            x0: self.p1.0.min(self.p2.0),
            y0: self.p1.1.min(self.p2.1),
            x1: self.p1.0.max(self.p2.0),
            y1: self.p1.1.max(self.p2.1),
        }
    }
}

/// A closed box, which may be a point or a segment: an edge's.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl Bounds {
    /// Whether the boxes share a point, edges included (`Box::touches`).
    fn touches(&self, other: &Bounds) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    fn contains(&self, p: Point) -> bool {
        self.x0 <= p.0 && p.0 <= self.x1 && self.y0 <= p.1 && p.1 <= self.y1
    }

    fn union(&self, other: &Bounds) -> Bounds {
        Bounds {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// The width check: in each polygon of the merged metal, rectangles that
/// meet, at a corner too, each antiparallel pair of its edges with the
/// metal between them that meets at a corner nearer than `d` and that no
/// other edge of the polygon shields. One rectangle alone meets nothing:
/// its edges face each other across it.
fn widths(rects: &[Rect], d: i64, found: &mut BTreeSet<Cornered>) {
    for group in groups(rects) {
        if group.len() < 2 {
            continue;
        }
        let members: Vec<Rect> = group.iter().map(|&i| rects[i]).collect();
        let lines = Lines::new(boundary(&members));
        let rank = scan_ranks(&lines.edges);
        for (i, e) in lines.edges.iter().enumerate() {
            for j in lines.parallel_near(e, d) {
                if j <= i {
                    continue;
                }
                let (a, b) = if rank[i] < rank[j] { (i, j) } else { (j, i) };
                let (e, g) = (&lines.edges[a], &lines.edges[b]);
                if let Some(meeting) = meet(Kind::Width, e, g, d)
                    && !lines.shields(&meeting, a, b)
                {
                    found.insert(meeting.cornered(Kind::Width));
                }
            }
        }
    }
}

/// The most edges that KLayout's box scanner pairs in the order given
/// (dbBoxScanner.h's `m_scanner_thr`); past it, it sweeps.
const SCANNER_THRESHOLD: usize = 100;

/// Each of a polygon's `edges`' rank in the order in which KLayout's box
/// scanner hands a pair of them to the check, the lower first, which
/// decides which partial edge is the pair's first and so which side the
/// shield test reads each end of an edge against (`shields`). Up to
/// `SCANNER_THRESHOLD` edges, the polygon's own order (`polygon_order`);
/// past it, the sweep's, which hands the edge further right first: rank
/// by the left of its box, descending.
fn scan_ranks(edges: &[Edge]) -> Vec<i128> {
    if edges.len() <= SCANNER_THRESHOLD {
        let mut rank = vec![0; edges.len()];
        for (k, i) in polygon_order(edges).into_iter().enumerate() {
            // At most SCANNER_THRESHOLD.
            rank[i] = k as i128;
        }
        rank
    } else {
        edges.iter().map(|e| -i128::from(e.bounds().x0)).collect()
    }
}

/// A polygon's `edges`, its boundary's stretches, in the order of
/// KLayout's polygon edge iterator (dbPolygon.h): the hull's from its
/// least point, by y and then x, clockwise, then each hole's from its
/// least point, counterclockwise, the holes ordered by their points'
/// count and then their points (`sort_holes`). A contour that meets
/// itself or another at a corner turns left there, as the merge with
/// `min_coherence` false joins them (dbPolygonGenerators.cc).
fn polygon_order(edges: &[Edge]) -> Vec<usize> {
    let key = |p: Point| (p.1, p.0);
    let mut leaving: Vec<(Point, usize)> =
        edges.iter().enumerate().map(|(i, e)| (e.p1, i)).collect();
    leaving.sort_unstable_by_key(|&(p, i)| (key(p), i));
    // Each edge's successor: the edge that leaves its end, the left turn
    // of two.
    let next: Vec<usize> = edges
        .iter()
        .map(|e| {
            let from = leaving.partition_point(|&(p, _)| key(p) < key(e.p2));
            let to = leaving.partition_point(|&(p, _)| key(p) <= key(e.p2));
            // The sign of e's direction crossed with o's, of axis-aligned
            // edges, by the signs of their runs.
            let run = |a: i64, b: i64| i32::from(b > a) - i32::from(b < a);
            let turn = |k: usize| {
                let o = &edges[k];
                let (ax, ay) = (run(o.p1.0, o.p2.0), run(o.p1.1, o.p2.1));
                let (bx, by) = (run(e.p1.0, e.p2.0), run(e.p1.1, e.p2.1));
                bx * ay - by * ax
            };
            leaving[from..to]
                .iter()
                .map(|&(_, k)| k)
                .max_by_key(|&k| turn(k))
                .expect("a closed boundary")
        })
        .collect();
    let mut seen = vec![false; edges.len()];
    let mut contours: Vec<Vec<usize>> = Vec::new();
    for start in 0..edges.len() {
        if seen[start] {
            continue;
        }
        let mut contour = Vec::new();
        let mut k = start;
        while !seen[k] {
            seen[k] = true;
            contour.push(k);
            k = next[k];
        }
        // From its least point.
        let least = (0..contour.len())
            .min_by_key(|&m| key(edges[contour[m]].p1))
            .expect("a contour of edges");
        contour.rotate_left(least);
        contours.push(contour);
    }
    let points = |c: &Vec<usize>| c.iter().map(|&k| key(edges[k].p1)).collect::<Vec<_>>();
    // The hull holds the least point of all; the holes follow, sorted.
    contours.sort_by_key(|c| key(edges[c[0]].p1));
    let hull = contours.remove(0);
    contours.sort_by_cached_key(|c| (c.len(), points(c)));
    hull.into_iter()
        .chain(contours.into_iter().flatten())
        .collect()
}

/// The space check: for each rectangle, its merge with those whose boxes
/// come nearer than `d` along both axes, and each antiparallel pair of a
/// stretch of the merge's boundary on the rectangle's edges with another
/// stretch, the outside between them, that meets at a corner nearer than
/// `d` and that no other stretch shields. Two stretches on the
/// rectangle's edges never pair: its inside is between them.
fn spaces(rects: &[Rect], d: i64, found: &mut BTreeSet<Cornered>) {
    for (i, near) in neighbours(rects, i128::from(d)).iter().enumerate() {
        if near.is_empty() {
            continue;
        }
        let s = &rects[i];
        let local: Vec<Rect> = std::iter::once(*s)
            .chain(near.iter().map(|&j| rects[j]))
            .collect();
        let grown = Bounds {
            x0: s.x0.saturating_sub(d),
            y0: s.y0.saturating_sub(d),
            x1: s.x1.saturating_add(d),
            y1: s.y1.saturating_add(d),
        };
        // The stretches on the rectangle's edges first, which the grown box
        // holds, then the rest that reach it.
        let (own, other) = split(&boundary(&local), s);
        let count = own.len();
        let edges: Vec<Edge> = own
            .into_iter()
            .chain(other.into_iter().filter(|e| e.bounds().touches(&grown)))
            .collect();
        let lines = Lines::new(edges);
        for i in 0..count {
            let e = &lines.edges[i];
            for j in lines.parallel_near(e, d) {
                if j < count {
                    continue;
                }
                let g = &lines.edges[j];
                if let Some(meeting) = meet(Kind::Space, e, g, d)
                    && !lines.shields(&meeting, i, j)
                {
                    found.insert(meeting.cornered(Kind::Space));
                }
            }
        }
    }
}

/// Each of `rects`' others whose boxes come nearer than `reach` along both
/// axes, as KLayout's box scanner pairs them (dbBoxScanner.h's
/// `bs_boxes_overlap`), by index, ascending. A sweep along x that drops the rectangles that it
/// has left `reach` behind, and finds the rest near in y among those of
/// one height class at a time, each class's heights within a factor of 2,
/// so that a query reads few that are far.
fn neighbours(rects: &[Rect], reach: i128) -> Vec<Vec<usize>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); rects.len()];
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| rects[i].x0);
    // The rectangles still in reach, by their height class and bottom, and
    // by their right edges, to drop.
    let class = |r: &Rect| 128 - (i128::from(r.y1) - i128::from(r.y0)).leading_zeros();
    let mut active: Vec<BTreeSet<(i64, usize)>> = vec![BTreeSet::new(); 130];
    let mut ends: BinaryHeap<Reverse<(i64, usize)>> = BinaryHeap::new();
    let clamp = |v: i128| v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    for &i in &order {
        let r = &rects[i];
        while let Some(&Reverse((x1, j))) = ends.peek() {
            if i128::from(x1) + reach > i128::from(r.x0) {
                break;
            }
            ends.pop();
            let o = &rects[j];
            active[class(o) as usize].remove(&(o.y0, j));
        }
        for (c, set) in active.iter().enumerate() {
            if set.is_empty() {
                continue;
            }
            // A height under 2^c: a bottom within reach of r's below that.
            let low = clamp(i128::from(r.y0) - reach - (1i128 << c) + 1);
            let high = clamp(i128::from(r.y1) + reach - 1);
            if low > high {
                continue;
            }
            for &(_, j) in set.range((low, 0)..=(high, usize::MAX)) {
                let o = &rects[j];
                if i128::from(o.y1) + reach > i128::from(r.y0)
                    && i128::from(r.y1) + reach > i128::from(o.y0)
                {
                    near[i].push(j);
                    near[j].push(i);
                }
            }
        }
        active[class(r) as usize].insert((r.y0, i));
        ends.push(Reverse((r.x1, i)));
    }
    for list in &mut near {
        list.sort_unstable();
    }
    near
}

/// `rects`' indices grouped by meeting, a corner too, transitively: the
/// polygons of the merged metal, as KLayout merges it with `min_coherence`
/// false, which joins rectangles that meet at a corner alone. A sweep
/// along x that keeps what the rectangles that it crosses cover of y as
/// disjoint closed stretches, each with a rectangle of its group: one that
/// starts joins the groups of the stretches that it meets and merges them
/// with its own, one that ends cuts its stretch where nothing else covers
/// it, so that no pair of rectangles is visited.
fn groups(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // Starts before ends at one x, so that rectangles that meet there join.
    let mut events: Vec<(i64, bool, usize)> = rects
        .iter()
        .enumerate()
        .flat_map(|(i, r)| [(r.x0, false, i), (r.x1, true, i)])
        .collect();
    events.sort_unstable();
    let mut coverage = Coverage::new(rects.iter().flat_map(|r| [r.y0, r.y1]).collect());
    // Each stretch by its low end: its high end and a rectangle of its group.
    let mut stretches: std::collections::BTreeMap<i64, (i64, usize)> = Default::default();
    for (_, ends, i) in events {
        let (y0, y1) = (rects[i].y0, rects[i].y1);
        if ends {
            coverage.add(y0, y1, -1);
            for (low, high) in coverage.uncovered(&[(y0, y1)]) {
                let (&start, &(end, label)) = stretches
                    .range(..=low)
                    .next_back()
                    .expect("a stretch that covered it");
                stretches.remove(&start);
                if start < low {
                    stretches.insert(start, (low, label));
                }
                if high < end {
                    stretches.insert(high, (end, label));
                }
            }
        } else {
            let (mut low, mut high) = (y0, y1);
            let met: Vec<(i64, i64, usize)> = stretches
                .range(..=y1)
                .rev()
                .take_while(|&(_, &(end, _))| end >= y0)
                .map(|(&start, &(end, label))| (start, end, label))
                .collect();
            for (start, end, label) in met {
                stretches.remove(&start);
                (low, high) = (low.min(start), high.max(end));
                let (root, other) = (find(&mut parent, i), find(&mut parent, label));
                parent[root] = other;
            }
            stretches.insert(low, (high, i));
            coverage.add(y0, y1, 1);
        }
    }
    let mut group_of = vec![usize::MAX; rects.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..rects.len() {
        let root = find(&mut parent, i);
        if group_of[root] == usize::MAX {
            group_of[root] = groups.len();
            groups.push(Vec::new());
        }
        groups[group_of[root]].push(i);
    }
    groups
}

/// The boundary of the union of `rects`: its stretches, each as long as
/// it runs straight, with the metal on its right, vertical ones first,
/// each line's from low to high.
fn boundary(rects: &[Rect]) -> Vec<Edge> {
    let mut edges = Vec::new();
    for (x, low, high, after) in sides(rects, |r| (r.x0, r.x1, r.y0, r.y1)) {
        // Metal to the right runs up, to the left down.
        edges.push(if after {
            Edge::new((x, low), (x, high))
        } else {
            Edge::new((x, high), (x, low))
        });
    }
    for (y, low, high, after) in sides(rects, |r| (r.y0, r.y1, r.x0, r.x1)) {
        // Metal above runs left, below right.
        edges.push(if after {
            Edge::new((high, y), (low, y))
        } else {
            Edge::new((low, y), (high, y))
        });
    }
    edges
}

/// Where the union of `rects` starts or stops along one axis, by a sweep
/// across it: each line across, the stretch along it, and whether the
/// metal is after the line; `axes` gives a rectangle's start and end
/// across and its low and high along. At each line, the coverage changes
/// only within the rectangles that start or end there, where `Coverage`
/// finds what none covers before and after.
fn sides(
    rects: &[Rect],
    axes: impl Fn(&Rect) -> (i64, i64, i64, i64),
) -> Vec<(i64, i64, i64, bool)> {
    let spans: Vec<(i64, i64, i64, i64)> = rects.iter().map(axes).collect();
    let mut coverage = Coverage::new(spans.iter().flat_map(|s| [s.2, s.3]).collect());
    let mut starts: Vec<usize> = (0..spans.len()).collect();
    starts.sort_by_key(|&i| spans[i].0);
    let mut ends: Vec<usize> = (0..spans.len()).collect();
    ends.sort_by_key(|&i| spans[i].1);
    let mut lines: Vec<i64> = spans.iter().flat_map(|s| [s.0, s.1]).collect();
    lines.sort_unstable();
    lines.dedup();
    let mut found = Vec::new();
    let (mut started, mut ended) = (0, 0);
    for &line in &lines {
        let first = (started, ended);
        while started < starts.len() && spans[starts[started]].0 == line {
            started += 1;
        }
        while ended < ends.len() && spans[ends[ended]].1 == line {
            ended += 1;
        }
        let (starting, ending) = (&starts[first.0..started], &ends[first.1..ended]);
        let changed = union(
            starting
                .iter()
                .chain(ending)
                .map(|&i| (spans[i].2, spans[i].3)),
        );
        let before = coverage.uncovered(&changed);
        for &i in ending {
            coverage.add(spans[i].2, spans[i].3, -1);
        }
        for &i in starting {
            coverage.add(spans[i].2, spans[i].3, 1);
        }
        let after = coverage.uncovered(&changed);
        for (low, high) in minus(&before, &after) {
            found.push((line, low, high, true));
        }
        for (low, high) in minus(&after, &before) {
            found.push((line, low, high, false));
        }
    }
    found
}

/// How many rectangles cover each stretch between consecutive cuts along
/// a line: a segment tree of counts with the least and the most of each
/// node's stretches, which adds over a range and finds the stretches of a
/// range that none covers, visiting only the nodes that both cover and
/// don't.
struct Coverage {
    cuts: Vec<i64>,
    least: Vec<i64>,
    most: Vec<i64>,
    pending: Vec<i64>,
}

impl Coverage {
    fn new(mut cuts: Vec<i64>) -> Coverage {
        cuts.sort_unstable();
        cuts.dedup();
        let nodes = 4 * cuts.len().max(1);
        Coverage {
            cuts,
            least: vec![0; nodes],
            most: vec![0; nodes],
            pending: vec![0; nodes],
        }
    }

    /// The stretch from `low` to `high`, as a range of the cuts' stretches.
    fn range(&self, low: i64, high: i64) -> (usize, usize) {
        (
            self.cuts.partition_point(|&c| c < low),
            self.cuts.partition_point(|&c| c < high),
        )
    }

    fn add(&mut self, low: i64, high: i64, by: i64) {
        let (from, to) = self.range(low, high);
        let stretches = self.cuts.len() - 1;
        self.add_node(1, 0, stretches, from, to, by);
    }

    fn add_node(&mut self, node: usize, nl: usize, nr: usize, from: usize, to: usize, by: i64) {
        if to <= nl || nr <= from {
            return;
        }
        if from <= nl && nr <= to {
            self.least[node] += by;
            self.most[node] += by;
            self.pending[node] += by;
            return;
        }
        self.push(node);
        let mid = (nl + nr) / 2;
        self.add_node(2 * node, nl, mid, from, to, by);
        self.add_node(2 * node + 1, mid, nr, from, to, by);
        self.least[node] = self.least[2 * node].min(self.least[2 * node + 1]);
        self.most[node] = self.most[2 * node].max(self.most[2 * node + 1]);
    }

    fn push(&mut self, node: usize) {
        let by = std::mem::take(&mut self.pending[node]);
        for child in [2 * node, 2 * node + 1] {
            self.least[child] += by;
            self.most[child] += by;
            self.pending[child] += by;
        }
    }

    /// What none covers of `ranges`, a union (`union`), each stretch as
    /// long as it runs.
    fn uncovered(&mut self, ranges: &[(i64, i64)]) -> Vec<(i64, i64)> {
        let mut found: Vec<(usize, usize)> = Vec::new();
        let stretches = self.cuts.len() - 1;
        for &(low, high) in ranges {
            let (from, to) = self.range(low, high);
            self.uncovered_node(1, 0, stretches, from, to, &mut found);
        }
        found
            .into_iter()
            .map(|(a, b)| (self.cuts[a], self.cuts[b]))
            .collect()
    }

    fn uncovered_node(
        &mut self,
        node: usize,
        nl: usize,
        nr: usize,
        from: usize,
        to: usize,
        found: &mut Vec<(usize, usize)>,
    ) {
        if to <= nl || nr <= from || self.least[node] > 0 {
            return;
        }
        if from <= nl && nr <= to && self.most[node] == 0 {
            match found.last_mut() {
                Some(last) if last.1 == nl => last.1 = nr,
                _ => found.push((nl, nr)),
            }
            return;
        }
        self.push(node);
        let mid = (nl + nr) / 2;
        self.uncovered_node(2 * node, nl, mid, from, to, found);
        self.uncovered_node(2 * node + 1, mid, nr, from, to, found);
    }
}

/// The union of closed intervals, each as long as it runs, from low to
/// high.
fn union(intervals: impl Iterator<Item = (i64, i64)>) -> Vec<(i64, i64)> {
    let mut sorted: Vec<(i64, i64)> = intervals.collect();
    sorted.sort_unstable();
    let mut joined: Vec<(i64, i64)> = Vec::new();
    for (low, high) in sorted {
        match joined.last_mut() {
            Some(last) if low <= last.1 => last.1 = last.1.max(high),
            _ => joined.push((low, high)),
        }
    }
    joined
}

/// What of `a` `b` doesn't cover, each of a positive length; both unions
/// (`union`).
fn minus(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut left = Vec::new();
    let mut k = 0;
    for &(low, high) in a {
        let mut from = low;
        while k < b.len() && b[k].1 <= from {
            k += 1;
        }
        let mut m = k;
        while m < b.len() && b[m].0 < high {
            if b[m].0 > from {
                left.push((from, b[m].0));
            }
            from = from.max(b[m].1);
            m += 1;
        }
        if from < high {
            left.push((from, high));
        }
    }
    left
}

/// The stretches of `boundary` on `s`'s edges, and the rest, each as long
/// as it runs: KLayout's AND and NOT of the merged boundary with the
/// rectangle's edges (dbEdgeBoolean.h's `EdgeBooleanCluster`).
fn split(boundary: &[Edge], s: &Rect) -> (Vec<Edge>, Vec<Edge>) {
    let (mut own, mut other) = (Vec::new(), Vec::new());
    for e in boundary {
        let (across, (low, high)) = (e.across(), e.span());
        let (on, from, to) = if e.horizontal() {
            (across == s.y0 || across == s.y1, s.x0, s.x1)
        } else {
            (across == s.x0 || across == s.x1, s.y0, s.y1)
        };
        let (a, b) = (low.max(from), high.min(to));
        if !on || a >= b {
            other.push(*e);
            continue;
        }
        own.push(e.part(a, b));
        if low < a {
            other.push(e.part(low, a));
        }
        if b < high {
            other.push(e.part(b, high));
        }
    }
    (own, other)
}

/// A pair of edges that meets at a corner: the partial edges, first and
/// second in KLayout's order, and the two nearest points.
struct Meeting {
    first: Edge,
    second: Edge,
    near: (Point, Point),
    squared: u128,
}

impl Meeting {
    fn cornered(&self, kind: Kind) -> Cornered {
        let (a, b) = self.near;
        Cornered {
            kind,
            squared: self.squared,
            distance: python_distance(self.squared),
            first: a.min(b),
            second: a.max(b),
        }
    }
}

/// Where KLayout's check (`EdgeRelationFilter::check`, dbEdgePairRelations.cc)
/// pairs `a` and `b`, as the box scanner hands them over, under `kind`'s rule
/// and `d`, and connectivity.py keeps the pair, its partial edges' projections
/// on each other meeting at a point or not at all: antiparallel, each on the
/// metal's side of the other for a width or on the outside for a space, or on
/// one line touching (the integer tests); then each cut to its stretch near
/// the other (`near_part`), on the edges turned to the width's orientation
/// and back; and the nearest ends as connectivity.py finds them.
fn meet(kind: Kind, a: &Edge, b: &Edge, d: i64) -> Option<Meeting> {
    if a.horizontal() != b.horizontal() || a.rising() == b.rising() {
        return None;
    }
    let offset = (i128::from(b.across()) - i128::from(a.across())) * a.inside();
    let sided = match kind {
        Kind::Width => offset > 0,
        Kind::Space => offset < 0,
    };
    if !(sided || offset == 0 && a.bounds().touches(&b.bounds())) {
        return None;
    }
    let turned = |e: &Edge| match kind {
        Kind::Width => *e,
        Kind::Space => Edge::new(e.p2, e.p1),
    };
    let (an, bn) = (turned(a), turned(b));
    let second = turned(&near_part(&an, &bn, d)?);
    let first = turned(&near_part(&bn, &an, d)?);
    if projected(&first, &second) > 0 {
        return None;
    }
    // connectivity.py's nearest of the four pairs of ends, the first of
    // the nearest.
    let squared = |(p, q): (Point, Point)| {
        let dx = (i128::from(p.0) - i128::from(q.0)).unsigned_abs();
        let dy = (i128::from(p.1) - i128::from(q.1)).unsigned_abs();
        dx * dx + dy * dy
    };
    let ends = [
        (first.p1, second.p1),
        (first.p1, second.p2),
        (first.p2, second.p1),
        (first.p2, second.p2),
    ];
    let near = ends
        .into_iter()
        .reduce(|best, pair| {
            if squared(pair) < squared(best) {
                pair
            } else {
                best
            }
        })
        .expect("four pairs of ends");
    Some(Meeting {
        first,
        second,
        near,
        squared: squared(near),
    })
}

/// How far two parallel axis-aligned edges overlap, projected on each
/// other: connectivity.py's `_projected`, 0 where they don't, meet at a
/// point, or aren't both of one direction, a point being of either.
fn projected(a: &Edge, b: &Edge) -> i128 {
    let (low, high) = if a.p1.1 == a.p2.1 && b.p1.1 == b.p2.1 {
        ((a.p1.0, a.p2.0), (b.p1.0, b.p2.0))
    } else if a.p1.0 == a.p2.0 && b.p1.0 == b.p2.0 {
        ((a.p1.1, a.p2.1), (b.p1.1, b.p2.1))
    } else {
        return 0;
    };
    let top = low.0.max(low.1).min(high.0.max(high.1));
    let bottom = low.0.min(low.1).max(high.0.min(high.1));
    (i128::from(top) - i128::from(bottom)).max(0)
}

/// KLayout's tolerance (dbTypes.h's `db::epsilon`).
const EPSILON: f64 = 1e-10;

/// The stretch of `g` nearer than `d` to `e`, two parallel edges turned to
/// the width's orientation, `g` on `e`'s inside or on its line touching it,
/// as `euclidian_near_part_of_edge` (dbEdgePairRelations.cc) computes it in
/// doubles, operation by operation in its order: the offset against `d`;
/// for each end of `e`, the parameters along `g` of its circle of radius
/// `d`, kept where the discriminant isn't under `-EPSILON`; their hull
/// within `g`, none where it is no longer than `EPSILON`; and its ends,
/// `g.p1 + Vector (g.d () * l)`, rounded half away from zero. Each double is
/// made from an integer difference, which on KLayout's 32-bit coordinates
/// is exactly KLayout's double, and keeps the answer the same wherever the
/// rectangles move.
fn near_part(e: &Edge, g: &Edge, d: i64) -> Option<Edge> {
    let diff = |a: i64, b: i64| i128::from(a) - i128::from(b);
    let (ex, ey) = (diff(e.p2.0, e.p1.0), diff(e.p2.1, e.p1.1));
    let (gx, gy) = (diff(g.p2.0, g.p1.0), diff(g.p2.1, g.p1.1));
    let dd = d as f64;
    // e.distance (g.p1 ()): (e.p2 - e.p1) x (g.p1 - e.p1) over e's length,
    // rounded; one product is 0, the other's offset is under d.
    let cross = ex * diff(g.p1.1, e.p1.1) - ey * diff(g.p1.0, e.p1.0);
    let length = ((ex as f64) * (ex as f64) + (ey as f64) * (ey as f64)).sqrt();
    if rounded(cross as f64 / length).abs() >= dd {
        return None;
    }
    let a = (gx as f64) * (gx as f64) + (gy as f64) * (gy as f64);
    let (mut l1, mut l2) = (f64::MAX, -f64::MAX);
    for o in [e.p1, e.p2] {
        let (px, py) = (diff(g.p1.0, o.0), diff(g.p1.1, o.1));
        // sprod (g.p1 () - o, g.d ()), KLayout's integer, which past its
        // 32 bits can pass 128 and is then made of doubles.
        let dot = px
            .checked_mul(gx)
            .zip(py.checked_mul(gy))
            .and_then(|(x, y)| x.checked_add(y))
            .map_or_else(
                || px as f64 * gx as f64 + py as f64 * gy as f64,
                |v| v as f64,
            );
        let b = dot / a;
        // g.p1 ().sq_double_distance (o): o - g.p1, squared.
        let (qx, qy) = (-px as f64, -py as f64);
        let c = (qx * qx + qy * qy - dd * dd) / a;
        let s = b * b - c;
        if s >= -EPSILON {
            // std::min and std::max, as written, which a NaN leaves alone.
            let (low, high) = (-b - s.sqrt(), -b + s.sqrt());
            if low < l1 {
                l1 = low;
            }
            if l2 < high {
                l2 = high;
            }
        }
    }
    // std::max (0.0, l1) and std::min (1.0, l2), as written.
    let l1 = if 0.0 < l1 { l1 } else { 0.0 };
    let l2 = if l2 < 1.0 { l2 } else { 1.0 };
    if l1 > l2 - EPSILON {
        return None;
    }
    // Each end on g, rounded as `db::Vector` rounds; kept on g, where
    // KLayout's is on its 32-bit coordinates.
    let at = |l: f64| {
        let along = |run: i128| (rounded(run as f64 * l) as i128).clamp(run.min(0), run.max(0));
        (moved(g.p1.0, along(gx)), moved(g.p1.1, along(gy)))
    };
    Some(Edge::new(at(l1), at(l2)))
}

/// `v` rounded as `coord_traits::rounded` rounds a double to a coordinate:
/// a half away from zero, by adding or subtracting a half and truncating,
/// both in doubles.
fn rounded(v: f64) -> f64 {
    if v > 0.0 {
        (v + 0.5).trunc()
    } else {
        (v - 0.5).trunc()
    }
}

/// The edges of a polygon, or of one rectangle's merge, indexed by the
/// line that each runs along: the edges of a line, stretches of one
/// boundary, don't overlap, so that by their low ends they are also by
/// their high ends, and those that reach a stretch of the line are
/// consecutive.
struct Lines {
    edges: Vec<Edge>,
    /// The horizontal edges and the vertical ones, each as (across, low,
    /// high, index), by line and then along it.
    rows: [Vec<(i64, i64, i64, usize)>; 2],
}

impl Lines {
    fn new(edges: Vec<Edge>) -> Lines {
        let mut rows: [Vec<(i64, i64, i64, usize)>; 2] = [Vec::new(), Vec::new()];
        for (i, e) in edges.iter().enumerate() {
            let (low, high) = e.span();
            rows[usize::from(!e.horizontal())].push((e.across(), low, high, i));
        }
        for row in &mut rows {
            row.sort_unstable();
        }
        Lines { edges, rows }
    }

    /// The edges of `horizontal`'s direction on a line from `across.0` to
    /// `across.1` that reach from `along.0` to `along.1`, all inclusive.
    fn within(&self, horizontal: bool, across: (i128, i128), along: (i128, i128)) -> Vec<usize> {
        let row = &self.rows[usize::from(!horizontal)];
        let mut found = Vec::new();
        let mut at = row.partition_point(|&(c, ..)| i128::from(c) < across.0);
        while at < row.len() && i128::from(row[at].0) <= across.1 {
            let line = row[at].0;
            let end = at + row[at..].partition_point(|&(c, ..)| c == line);
            let edges = &row[at..end];
            let from = edges.partition_point(|&(_, _, high, _)| i128::from(high) < along.0);
            let to = edges.partition_point(|&(_, low, _, _)| i128::from(low) <= along.1);
            found.extend(edges[from..to.max(from)].iter().map(|&(.., i)| i));
            at = end;
        }
        found
    }

    /// The edges parallel to `e` less than `d` across it and less than `d`
    /// along it: those that the box scanner hands over with it.
    fn parallel_near(&self, e: &Edge, d: i64) -> Vec<usize> {
        let (across, d) = (i128::from(e.across()), i128::from(d));
        let (low, high) = e.span();
        self.within(
            e.horizontal(),
            (across - d + 1, across + d - 1),
            (i128::from(low) - d + 1, i128::from(high) + d - 1),
        )
    }

    /// The edges whose boxes touch `b`, by index.
    fn touching(&self, b: &Bounds) -> impl Iterator<Item = usize> {
        let span = |a: i64, b: i64| (i128::from(a), i128::from(b));
        let mut near = self.within(true, span(b.y0, b.y1), span(b.x0, b.x1));
        near.extend(self.within(false, span(b.x0, b.x1), span(b.y0, b.y1)));
        near.into_iter()
    }

    /// Whether an edge other than the `i`th and the `j`th, the meeting's,
    /// shields it: crosses both sides that join its partial edges.
    fn shields(&self, meeting: &Meeting, i: usize, j: usize) -> bool {
        let (first, second) = normalized(meeting.first, meeting.second);
        let sides = (
            Edge::new(first.p1, second.p2),
            Edge::new(second.p1, first.p2),
        );
        let reach = sides.0.bounds().union(&sides.1.bounds());
        self.touching(&reach)
            .filter(|&k| k != i && k != j)
            .any(|k| shields(sides, &self.edges[k]))
    }
}

/// The pair `first` and `second`, two parallel axis-aligned stretches, or
/// points, oriented as `EdgePair::normalize` orients it (dbEdgePair.h):
/// the first's points swapped where that untwists the quadrangle that
/// they make, then both swapped where it turns the wrong way.
fn normalized(mut first: Edge, mut second: Edge) -> (Edge, Edge) {
    // a1 = (f.p2 - s.p2) x (f.p1 - s.p1) and a2 = (f.p1 - s.p2) x (f.p2 -
    // s.p1), which for two stretches of parallel lines are their distance
    // apart times the difference and the sum of their signed lengths.
    let areas = |first: &Edge, second: &Edge| -> (i128, i128) {
        let horizontal = first.horizontal() && second.horizontal();
        let (apart, lf, ls) = if horizontal {
            (
                i128::from(first.p1.1) - i128::from(second.p1.1),
                i128::from(first.p2.0) - i128::from(first.p1.0),
                i128::from(second.p2.0) - i128::from(second.p1.0),
            )
        } else {
            (
                i128::from(second.p1.0) - i128::from(first.p1.0),
                i128::from(first.p2.1) - i128::from(first.p1.1),
                i128::from(second.p2.1) - i128::from(second.p1.1),
            )
        };
        (apart * (lf - ls), -apart * (lf + ls))
    };
    let (mut a1, a2) = areas(&first, &second);
    if a2.abs() > a1.abs() {
        first = Edge::new(first.p2, first.p1);
        a1 = a2;
    }
    if a1 < 0 {
        first = Edge::new(first.p2, first.p1);
        second = Edge::new(second.p2, second.p1);
    } else if a1 == 0 {
        if dot(&first, &second) > 0 {
            first = Edge::new(first.p2, first.p1);
        }
        if side_of(&first, second.p1) > 0 || side_of(&second, first.p1) > 0 {
            first = Edge::new(first.p2, first.p1);
            second = Edge::new(second.p2, second.p1);
        }
    }
    (first, second)
}

/// Whether `q`, an axis-aligned edge, shields the pair whose joining
/// sides are `sides` (dbRegionCheckUtils.cc's `shields`): crosses both,
/// at two points, or at one point that neither of its ends is on.
fn shields(sides: (Edge, Edge), q: &Edge) -> bool {
    match (intersect_point(&sides.0, q), intersect_point(&sides.1, q)) {
        (Some(a), Some(b)) => {
            a != b || (side_of(&sides.0, q.p1) != 0 && side_of(&sides.1, q.p2) != 0)
        }
        _ => false,
    }
}

/// Where `pe` meets `q`, an axis-aligned edge, as `Edge::intersect_point`
/// finds it (dbEdge.h): a crossing rounded by `div_exact`, an end on the
/// other edge, or for two axis-aligned edges the low corner of their
/// boxes' overlap.
fn intersect_point(pe: &Edge, q: &Edge) -> Option<Point> {
    if pe.p1 == pe.p2 {
        return on_axis_aligned(q, pe.p1).then_some(pe.p1);
    }
    let (b, c) = (pe.bounds(), q.bounds());
    if !b.touches(&c) {
        return None;
    }
    if pe.p1.0 == pe.p2.0 || pe.p1.1 == pe.p2.1 {
        return Some((b.x0.max(c.x0), b.y0.max(c.y0)));
    }
    // `crossed_by`: q's ends on either side of pe's line, or one on it.
    let (s1, s2) = (side_of(pe, q.p1), side_of(pe, q.p2));
    if s1 != 0 && s2 != 0 && s1 == s2 {
        return None;
    }
    // pe's ends against q's line: the side and the distance across.
    let (sa, u) = across_axis_aligned(q, pe.p1);
    let (sb, v) = across_axis_aligned(q, pe.p2);
    if sa == 0 || sb == 0 {
        // An end on the other's line.
        return if contains(pe, q.p1) {
            Some(q.p1)
        } else if contains(pe, q.p2) {
            Some(q.p2)
        } else if on_axis_aligned(q, pe.p1) {
            Some(pe.p1)
        } else if on_axis_aligned(q, pe.p2) {
            Some(pe.p2)
        } else {
            None
        };
    }
    if sa == sb {
        return None;
    }
    let dx = i128::from(pe.p2.0) - i128::from(pe.p1.0);
    let dy = i128::from(pe.p2.1) - i128::from(pe.p1.1);
    Some((
        moved(pe.p1.0, div_exact(dx, u, u + v)),
        moved(pe.p1.1, div_exact(dy, u, u + v)),
    ))
}

/// `base` moved by `by`, which keeps it on a segment of 64-bit points.
fn moved(base: i64, by: i128) -> i64 {
    i64::try_from(i128::from(base) + by).expect("a point of the segment, in 64 bits")
}

/// a * b / d rounded to the nearest integer, a half down, as `div_exact`
/// rounds it (dbEdge.cc); b >= 0 and d > 0.
fn div_exact(a: i128, b: i128, d: i128) -> i128 {
    if a < 0 {
        -((-a * b + d / 2) / d)
    } else {
        (a * b + (d - 1) / 2) / d
    }
}

/// Which side of `q`'s line, an axis-aligned edge's, `p` is on, as the
/// sign of q's direction crossed with p - q.p1, and how far across.
fn across_axis_aligned(q: &Edge, p: Point) -> (i32, i128) {
    let (apart, run) = if q.horizontal() {
        (
            i128::from(p.1) - i128::from(q.p1.1),
            i128::from(q.p2.0) - i128::from(q.p1.0),
        )
    } else {
        (
            i128::from(q.p1.0) - i128::from(p.0),
            i128::from(q.p2.1) - i128::from(q.p1.1),
        )
    };
    ((apart.signum() * run.signum()) as i32, apart.abs())
}

/// Whether `p` is on `q`, an axis-aligned edge, its ends included.
fn on_axis_aligned(q: &Edge, p: Point) -> bool {
    q.bounds().contains(p)
}

/// Whether `p` is on `pe`, a segment of any slope, as `Edge::contains`
/// has it: `distance_abs`, |cross| over the length in doubles rounded half
/// up, under 1, and between its ends. A point off the segment's box is at
/// least a unit from it, which no double's rounding brings under a half.
fn contains(pe: &Edge, p: Point) -> bool {
    if pe.p1 == pe.p2 {
        return pe.p1 == p;
    }
    if !pe.bounds().contains(p) {
        return false;
    }
    let dx = i128::from(pe.p2.0) - i128::from(pe.p1.0);
    let dy = i128::from(pe.p2.1) - i128::from(pe.p1.1);
    let (px, py) = (
        i128::from(p.0) - i128::from(pe.p1.0),
        i128::from(p.1) - i128::from(pe.p1.1),
    );
    // Within the box, |cross| <= |dx dy|: under 2^126.
    let cross = dx * py - dy * px;
    let length = ((dx as f64) * (dx as f64) + (dy as f64) * (dy as f64)).sqrt();
    // rounded_distance (v) = unsigned (v + 0.5) for v > 0, 0 for 0.
    let near = (cross as f64).abs() / length + 0.5 < 1.0;
    let (qx, qy) = (
        i128::from(p.0) - i128::from(pe.p2.0),
        i128::from(p.1) - i128::from(pe.p2.1),
    );
    near && px * dx + py * dy >= 0 && qx * -dx + qy * -dy >= 0
}

/// Which side of `pe`'s line `p` is on, 1 left, -1 right, 0 on it
/// (`Edge::side_of`): the sign of (pe.p2 - pe.p1) x (p - pe.p1), by
/// comparing its two products, each under 2^127, as pe spans less than
/// 2^63.
fn side_of(pe: &Edge, p: Point) -> i32 {
    if pe.p1 == pe.p2 {
        return 0;
    }
    let dx = i128::from(pe.p2.0) - i128::from(pe.p1.0);
    let dy = i128::from(pe.p2.1) - i128::from(pe.p1.1);
    let px = i128::from(p.0) - i128::from(pe.p1.0);
    let py = i128::from(p.1) - i128::from(pe.p1.1);
    match (dx * py).cmp(&(dy * px)) {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Less => -1,
    }
}

/// The sign of two segments' directions' scalar product.
fn dot(a: &Edge, b: &Edge) -> i32 {
    let product = (i128::from(a.p2.0) - i128::from(a.p1.0))
        * (i128::from(b.p2.0) - i128::from(b.p1.0))
        + (i128::from(a.p2.1) - i128::from(a.p1.1)) * (i128::from(b.p2.1) - i128::from(b.p1.1));
    product.signum() as i32
}

#[cfg(test)]
#[path = "cornered_tests.rs"]
mod tests;
