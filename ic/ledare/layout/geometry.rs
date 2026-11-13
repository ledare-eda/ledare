//! Geometry's algorithms over many rectangles: `encloses`, `union_area`,
//! `covered`, `within`, `regions`, `Region` and `joined` of geometry.py,
//! which calls them through ic.ledare.layout._core
//! (proposals/rows_in_rust.md, step 6). The rectangle stays Python's
//! value: `Rect` here holds its four ints, and of its methods only the
//! arithmetic of one rectangle or two that the algorithms and the spacing
//! read.
//!
//! The answers are Python's, to the bit: lengths are whole nm, a product or
//! a sum that could pass 64 bits is computed in 128, and where Python
//! compared a float midpoint (`encloses`) this compares the doubled
//! integers, which give the same answer for every edge within 2^52 nm of
//! the origin (`between`).

/// An axis-aligned rectangle, in nm: x0 < x1 and y0 < y1, as Python's
/// `Rect` checks when made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl Rect {
    pub fn new(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// Whether the rectangles share area.
    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x0 < other.x1 && other.x0 < self.x1 && self.y0 < other.y1 && other.y0 < self.y1
    }

    /// Whether the rectangles share area or a stretch of edge, which joins
    /// shapes on one layer. Corners alone don't.
    pub fn touches(&self, other: &Rect) -> bool {
        let x = i128::from(self.x1.min(other.x1)) - i128::from(self.x0.max(other.x0));
        let y = i128::from(self.y1.min(other.y1)) - i128::from(self.y0.max(other.y0));
        x >= 0 && y >= 0 && (x > 0 || y > 0)
    }

    pub fn contains(&self, other: &Rect) -> bool {
        self.x0 <= other.x0 && self.y0 <= other.y0 && other.x1 <= self.x1 && other.y1 <= self.y1
    }

    /// The bounding rectangle of both.
    pub fn union(&self, other: &Rect) -> Rect {
        Rect::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }

    /// The square of the Euclidean distance between the rectangles, 0 if
    /// they touch or overlap: exact, but where it passes 2^128, which no
    /// square of a length of 64 bits reaches, and it is held there.
    pub fn squared_distance(&self, other: &Rect) -> u128 {
        let gap = |low: i64, high: i64, other_low: i64, other_high: i64| -> u128 {
            let below = i128::from(other_low) - i128::from(high);
            let above = i128::from(low) - i128::from(other_high);
            below.max(above).max(0).unsigned_abs()
        };
        let dx = gap(self.x0, self.x1, other.x0, other.x1);
        let dy = gap(self.y0, self.y1, other.y0, other.y1);
        (dx * dx).saturating_add(dy * dy)
    }
}

/// How a rectangle lies against a region, the union of some rectangles:
/// wholly in it, wholly out of it, or across its edge (`Within` of
/// geometry.py).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    In,
    Out,
    Across,
}

/// The x and y edges of `rects`, sorted, without repeats, with a margin of
/// 1 nm beyond each end; None for no rectangles. The margins are 128 bits,
/// as an edge at either end of 64 bits has one beyond it.
fn grid(rects: &[Rect]) -> Option<(Vec<i128>, Vec<i128>)> {
    let edges = |of: fn(&Rect) -> [i64; 2]| -> Option<Vec<i128>> {
        let mut found: Vec<i64> = rects.iter().flat_map(of).collect();
        found.sort_unstable();
        found.dedup();
        let (first, last) = (*found.first()?, *found.last()?);
        let mut edges = Vec::with_capacity(found.len() + 2);
        edges.push(i128::from(first) - 1);
        edges.extend(found.into_iter().map(i128::from));
        edges.push(i128::from(last) + 1);
        Some(edges)
    };
    Some((edges(|r| [r.x0, r.x1])?, edges(|r| [r.y0, r.y1])?))
}

/// Whether the doubled midpoint `twice` of two edges lies strictly between
/// `low` and `high`: Python's `low < (a + b) / 2 < high`, which compares
/// the int with the float's midpoint, compared exactly here. The two agree
/// wherever the float holds the midpoint exactly: wherever the edges' sum,
/// an int that Python adds exactly, is within 2^53, which a float holds,
/// and so its half, as for every pair of edges within 2^52 nm of the
/// origin.
fn between(low: i64, twice: i128, high: i64) -> bool {
    2 * i128::from(low) < twice && twice < 2 * i128::from(high)
}

/// Whether the union of `ring` encloses `inner`: no path from beyond them
/// all reaches it without crossing them, a gap as narrow as a corner's
/// point being a path (the cells beside one another, corners too, joined).
/// Each cell's midpoint is compared doubled, as an int (`between`), where
/// Python compared it as a float: the same answer for every edge within
/// 2^52 nm of the origin, beyond which the float rounded and this is exact.
pub fn encloses(ring: &[Rect], inner: &Rect) -> bool {
    if ring.is_empty() {
        return false;
    }
    let mut every = ring.to_vec();
    every.push(*inner);
    let (xs, ys) = grid(&every).expect("a ring has rectangles");
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    // Each cell's doubled midpoint, by which it lies inside a rectangle or
    // not.
    let mid = |edges: &[i128], i: usize| edges[i] + edges[i + 1];
    let filled = |i: usize, j: usize| {
        let (cx, cy) = (mid(&xs, i), mid(&ys, j));
        ring.iter()
            .any(|r| between(r.x0, cx, r.x1) && between(r.y0, cy, r.y1))
    };
    let mut seen = vec![false; nx * ny];
    seen[0] = true;
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    while let Some((i, j)) = stack.pop() {
        for k in i.saturating_sub(1)..=(i + 1).min(nx - 1) {
            for m in j.saturating_sub(1)..=(j + 1).min(ny - 1) {
                if !seen[k * ny + m] && !filled(k, m) {
                    seen[k * ny + m] = true;
                    stack.push((k, m));
                }
            }
        }
    }
    for i in 0..nx {
        for j in 0..ny {
            let (cx, cy) = (mid(&xs, i), mid(&ys, j));
            if between(inner.x0, cx, inner.x1)
                && between(inner.y0, cy, inner.y1)
                && seen[i * ny + j]
            {
                return false;
            }
        }
    }
    true
}

/// The area that `rects` cover together, each point once, in nm²; None
/// where it passes 128 bits.
pub fn union_area(rects: &[Rect]) -> Option<i128> {
    let mut xs: Vec<i64> = rects.iter().flat_map(|r| [r.x0, r.x1]).collect();
    xs.sort_unstable();
    xs.dedup();
    let mut area: i128 = 0;
    let mut spans: Vec<(i64, i64)> = Vec::new();
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        spans.clear();
        spans.extend(
            rects
                .iter()
                .filter(|r| r.x0 <= x0 && r.x1 >= x1)
                .map(|r| (r.y0, r.y1)),
        );
        spans.sort_unstable();
        let mut covered: i128 = 0;
        let mut top: Option<i64> = None;
        for &(y0, y1) in &spans {
            match top {
                Some(t) if y0 < t => {
                    if y1 > t {
                        covered = covered.checked_add(i128::from(y1) - i128::from(t))?;
                        top = Some(y1);
                    }
                }
                _ => {
                    covered = covered.checked_add(i128::from(y1) - i128::from(y0))?;
                    top = Some(y1);
                }
            }
        }
        let width = i128::from(x1) - i128::from(x0);
        area = area.checked_add(covered.checked_mul(width)?)?;
    }
    Some(area)
}

/// Whether the union of `actual` covers `rect` exactly, however its
/// conductors are fractured or coalesced. `actual` is read in its order,
/// and no further than to where it covers `rect`, so that an error in
/// reading one, `E`, is met where Python's loop would meet it.
pub fn covered<E>(
    rect: &Rect,
    actual: impl IntoIterator<Item = Result<Rect, E>>,
) -> Result<bool, E> {
    let mut missing = vec![*rect];
    let mut remains = Vec::new();
    for shape in actual {
        let shape = shape?;
        remains.clear();
        for r in &missing {
            if !r.overlaps(&shape) {
                remains.push(*r);
                continue;
            }
            let (x0, x1) = (r.x0.max(shape.x0), r.x1.min(shape.x1));
            let (y0, y1) = (r.y0.max(shape.y0), r.y1.min(shape.y1));
            if r.x0 < x0 {
                remains.push(Rect::new(r.x0, r.y0, x0, r.y1));
            }
            if x1 < r.x1 {
                remains.push(Rect::new(x1, r.y0, r.x1, r.y1));
            }
            if r.y0 < y0 {
                remains.push(Rect::new(x0, r.y0, x1, y0));
            }
            if y1 < r.y1 {
                remains.push(Rect::new(x0, y1, x1, r.y1));
            }
        }
        std::mem::swap(&mut missing, &mut remains);
        if missing.is_empty() {
            return Ok(true);
        }
    }
    Ok(missing.is_empty())
}

/// `covered` of rectangles that need no reading, as `within`'s.
fn covers(rect: &Rect, actual: &[Rect]) -> bool {
    let read = actual
        .iter()
        .map(|r| Ok::<Rect, std::convert::Infallible>(*r));
    let Ok(found) = covered(rect, read);
    found
}

/// How `rect` lies against the union of `region`: wholly in it, wholly out
/// of it, or across its edge. A side on the region's edge isn't across it.
pub fn within(rect: &Rect, region: &[Rect]) -> Within {
    let near: Vec<Rect> = region
        .iter()
        .filter(|r| r.overlaps(rect))
        .copied()
        .collect();
    if near.is_empty() {
        Within::Out
    } else if covers(rect, &near) {
        Within::In
    } else {
        Within::Across
    }
}

/// `rects`' indices grouped by touch, transitively, as shapes of one layer
/// join (`Rect::touches`): each group in the order of its indices, the
/// groups in the order of their first.
pub fn regions(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // Each rectangle against those after it from the left, as far as their
    // left edges reach its right one: those that may touch it. The groups
    // that follow are those of every pair, whatever the order of joining.
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| rects[i].x0);
    for (k, &i) in order.iter().enumerate() {
        let a = &rects[i];
        for &j in &order[k + 1..] {
            if rects[j].x0 > a.x1 {
                break;
            }
            if a.touches(&rects[j]) {
                let (root, other) = (find(&mut parent, i), find(&mut parent, j));
                parent[root] = other;
            }
        }
    }
    // Each root's group, in the order of its first index: Python sorted
    // the groups, lists of ascending indices that share none, which
    // orders them by their first.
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

/// The union of some rectangles, a layer's shapes as the n-wells, and the
/// connected parts that they make, those that touch, transitively
/// (`regions`): where a rectangle lies against it, and which part holds it.
pub struct Region {
    rects: Vec<Rect>,
    /// Each rectangle's part, by the index of the part's first rectangle.
    first: Vec<usize>,
}

impl Region {
    pub fn new(rects: Vec<Rect>) -> Region {
        let mut first = vec![0; rects.len()];
        for group in regions(&rects) {
            for &i in &group {
                first[i] = group[0];
            }
        }
        Region { rects, first }
    }

    /// How `rect` lies against the union (`within`) and, where it lies in
    /// it, the connected part that holds it, by the index of that part's
    /// first rectangle; None where it doesn't.
    pub fn lying(&self, rect: &Rect) -> (Within, Option<usize>) {
        let found = within(rect, &self.rects);
        if found != Within::In {
            return (found, None);
        }
        let first = self
            .rects
            .iter()
            .position(|r| r.overlaps(rect))
            .expect("a rectangle in the region overlaps one of its own");
        (found, Some(self.first[first]))
    }
}

/// Whether `a` and `b` are parts of one conductor of `actual`: they touch,
/// or `actual` fills the gap between their facing sides. `actual` is read
/// as `covered` reads it, and not at all where they touch.
///
/// Only the gap between them is checked, not their bounding rectangle,
/// which would refuse T- and L-shaped unions, such as a wire's end beside a
/// strap while both stand on one continuous rail; a notch that nothing
/// fills still fails.
pub fn joined<E>(
    a: &Rect,
    b: &Rect,
    actual: impl IntoIterator<Item = Result<Rect, E>>,
) -> Result<bool, E> {
    if a.touches(b) {
        return Ok(true);
    }
    let (x0, x1) = (a.x0.max(b.x0), a.x1.min(b.x1));
    let (y0, y1) = (a.y0.max(b.y0), a.y1.min(b.y1));
    if x0 < x1 {
        return covered(&Rect::new(x0, a.y1.min(b.y1), x1, a.y0.max(b.y0)), actual);
    }
    if y0 < y1 {
        return covered(&Rect::new(a.x1.min(b.x1), y0, a.x0.max(b.x0), y1), actual);
    }
    covered(&a.union(b), actual)
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
