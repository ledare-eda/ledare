//! Geometry's algorithms over many rectangles: `encloses`, `union_area`,
//! `covered`, `regions`, `Region` and `joined` of geometry.py, which calls
//! them through ledare.layout._core (proposals/done/rows_in_rust.md,
//! step 6), and `within`, which `Region` reads. The rectangle stays Python's
//! value: `Rect` here holds its four ints, and of its methods only those
//! that the algorithms, the spacing, the devices' drawing (the crate
//! `devices`), the tap distance (the crate `taps`) and the routing
//! lowering's port (`facing_gap`, connectivity.py's, and `reach`,
//! abutment.py's: proposals/done/lowering_in_rust.md) read, each a copy of
//! Python's `Rect`'s or of its arithmetic, which
//! core_extension.rs's `mirrored!` lists and mirrored_test.py holds to it
//! (decisions/layout_library.md, "A value type's data may be in both
//! languages, ..."). So is a placement's `Transform`, of which the rows'
//! placement reads where a row of cells puts each cell's shapes and pins.
//!
//! The answers are Python's, to the bit: lengths are whole nm, a product or
//! a sum that could pass 64 bits is computed in 128, and where Python
//! compared a float midpoint (`encloses`) this compares the doubled
//! integers, which give the same answer for every edge within 2^52 nm of
//! the origin (`between`).

use std::fmt;

/// An axis-aligned rectangle, in nm: x0 < x1 and y0 < y1, as Python's
/// `Rect` checks when made (`Rect::checked`). Ordered as Python orders its
/// dataclass, by x0, y0, x1, then y1.
///
/// Mirrored: `ledare.layout.geometry.Rect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// A rectangle that Python's `Rect` refuses as empty, which its error
/// names in its words (`Display`).
///
/// Mirrored: `ledare.layout.geometry.Rect.__post_init__`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty(pub Rect);

impl fmt::Display for Empty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty rectangle {}", self.0)
    }
}

impl std::error::Error for Empty {}

/// Two rectangles that face each other along x or along y across a gap
/// (`Rect::facing_gap`): how far apart, the strip between their facing
/// edges within their common extent across them, and that extent.
///
/// Mirrored: `ledare.layout.connectivity.Facing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facing {
    pub gap: i64,
    pub strip: Rect,
    pub across: i64,
}

/// A side of a rectangle, or of a cell (cell.py's `Edge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A cell's placement in another, as cell.proto's `Placement` holds it and
/// a GDS reference transforms its cell: mirrored about the x axis where
/// `mirror`, then turned counterclockwise by `rotation` degrees, 0, 90, 180
/// or 270, then moved by (x, y).
///
/// Mirrored: `ledare.layout.geometry.Transform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transform {
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
}

impl Transform {
    /// `rect` where the transform puts it, the box of its two corners'
    /// images: Python's `Transform.rect`. It panics where a coordinate
    /// passes 64 bits, where Python's int goes on, each corner turned in
    /// 128 so that only the answer's coordinates do; and on a rotation of
    /// none of the four, which Python's `Transform` refuses when made.
    pub fn rect(&self, rect: &Rect) -> Rect {
        let point = |x: i64, y: i64| -> (i64, i64) {
            let (x, y) = (i128::from(x), i128::from(y));
            let y = if self.mirror { -y } else { y };
            let (x, y) = match self.rotation {
                0 => (x, y),
                90 => (-y, x),
                180 => (-x, -y),
                270 => (y, -x),
                other => panic!("a rotation of 0, 90, 180 or 270 degrees, not {other}"),
            };
            let moved = |at: i128, by: i64| in_64_bits(i64::try_from(at + i128::from(by)).ok());
            (moved(x, self.x), moved(y, self.y))
        };
        let (ax, ay) = point(rect.x0, rect.y0);
        let (bx, by) = point(rect.x1, rect.y1);
        Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    }

    /// The transform moved by (dx, dy), its mirror and its turn kept, as
    /// `Instance.move` moves an instance's; it panics past 64 bits.
    pub fn moved(&self, dx: i64, dy: i64) -> Transform {
        Transform {
            x: in_64_bits(self.x.checked_add(dx)),
            y: in_64_bits(self.y.checked_add(dy)),
            ..*self
        }
    }
}

impl Rect {
    pub fn new(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// The rectangle, or the error that Python's `Rect` raises when made
    /// empty.
    pub fn checked(x0: i64, y0: i64, x1: i64, y1: i64) -> Result<Rect, Empty> {
        let rect = Rect::new(x0, y0, x1, y1);
        if x0 < x1 && y0 < y1 {
            Ok(rect)
        } else {
            Err(Empty(rect))
        }
    }

    /// A rectangle of the given size, centred on (x, y): Python's
    /// `Rect.centered`, the extra nm of an odd size on the high side.
    pub fn centered(x: i64, y: i64, width: i64, height: i64) -> Result<Rect, Empty> {
        let (x0, y0) = (
            in_64_bits(x.checked_sub(width.div_euclid(2))),
            in_64_bits(y.checked_sub(height.div_euclid(2))),
        );
        Rect::checked(
            x0,
            y0,
            in_64_bits(x0.checked_add(width)),
            in_64_bits(y0.checked_add(height)),
        )
    }

    /// The smallest rectangle containing all of `rects`, None for none:
    /// Python's `Rect.bounding`, which raises there.
    pub fn bounding(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
        rects.into_iter().reduce(|a, b| a.union(&b))
    }

    /// The width, which panics past 64 bits (`checked_width`).
    pub fn width(&self) -> i64 {
        in_64_bits(self.checked_width())
    }

    /// The height, which panics past 64 bits (`checked_height`).
    pub fn height(&self) -> i64 {
        in_64_bits(self.checked_height())
    }

    /// The width, None past 64 bits, where Python's int goes on.
    pub fn checked_width(&self) -> Option<i64> {
        self.x1.checked_sub(self.x0)
    }

    /// The height, None past 64 bits, where Python's int goes on.
    pub fn checked_height(&self) -> Option<i64> {
        self.y1.checked_sub(self.y0)
    }

    pub fn area(&self) -> i64 {
        in_64_bits(self.width().checked_mul(self.height()))
    }

    /// The centre's x, rounded down, exactly at either end of 64 bits.
    pub fn cx(&self) -> i64 {
        middle(self.x0, self.x1)
    }

    /// The centre's y, rounded down.
    pub fn cy(&self) -> i64 {
        middle(self.y0, self.y1)
    }

    pub fn moved(&self, dx: i64, dy: i64) -> Rect {
        Rect::new(
            in_64_bits(self.x0.checked_add(dx)),
            in_64_bits(self.y0.checked_add(dy)),
            in_64_bits(self.x1.checked_add(dx)),
            in_64_bits(self.y1.checked_add(dy)),
        )
    }

    /// The rectangle grown by `x` left and right and `y` at the top and
    /// bottom: Python's `grown(x, y)`, an error where it is then empty.
    pub fn grown(&self, x: i64, y: i64) -> Result<Rect, Empty> {
        Rect::checked(
            in_64_bits(self.x0.checked_sub(x)),
            in_64_bits(self.y0.checked_sub(y)),
            in_64_bits(self.x1.checked_add(x)),
            in_64_bits(self.y1.checked_add(y)),
        )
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
    /// they touch or overlap, exact; None where it passes 2^128, as no
    /// square of a length of 64 bits does, where Python's int goes on.
    pub fn squared_distance(&self, other: &Rect) -> Option<u128> {
        let gap = |low: i64, high: i64, other_low: i64, other_high: i64| -> u128 {
            let below = i128::from(other_low) - i128::from(high);
            let above = i128::from(low) - i128::from(other_high);
            below.max(above).max(0).unsigned_abs()
        };
        let dx = gap(self.x0, self.x1, other.x0, other.x1);
        let dy = gap(self.y0, self.y1, other.y0, other.y1);
        (dx * dx).checked_add(dy * dy)
    }

    /// The Euclidean distance between the rectangles, 0 if they touch or
    /// overlap: Python's `distance`, `math.sqrt` of `squared_distance`,
    /// whose int rounds to the nearest float, ties to even, and whose root
    /// rounds correctly; None where the square passes 2^128
    /// (`squared_distance`).
    pub fn distance(&self, other: &Rect) -> Option<f64> {
        self.squared_distance(other)
            .map(|square| (square as f64).sqrt())
    }

    /// Whether the rectangles meet: share area, a stretch of edge or a
    /// corner, edges included, as `overlaps` excludes them and `touches`
    /// excludes a corner.
    pub fn meets(&self, other: &Rect) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    /// The edges as floats, (x0, y0, x1, y1), as Python's `float()` and
    /// NumPy's arrays make them: each int rounded to the nearest float,
    /// ties to even.
    pub fn floats(&self) -> [f64; 4] {
        [
            self.x0 as f64,
            self.y0 as f64,
            self.x1 as f64,
            self.y1 as f64,
        ]
    }

    /// The middle, (x, y), as Python divides `x0 + x1` by 2: the ints' sum,
    /// exact, rounded to the nearest float, ties to even, then halved,
    /// which rounds as Python's correctly rounded quotient does.
    pub fn middle(&self) -> (f64, f64) {
        let half = |a: i64, b: i64| (i128::from(a) + i128::from(b)) as f64 / 2.0;
        (half(self.x0, self.x1), half(self.y0, self.y1))
    }

    /// The length of the diagonal, as Python's `math.sqrt(width * width +
    /// height * height)`: the ints' sum exact, rounded to the nearest
    /// float, ties to even, and its root correctly rounded. Panics where
    /// the width or the height passes 64 bits (`width`).
    pub fn diagonal(&self) -> f64 {
        let (w, h) = (
            u128::from(self.width().unsigned_abs()),
            u128::from(self.height().unsigned_abs()),
        );
        // Each length is at most 2^63, its square 2^126: their sum fits.
        ((w * w + h * h) as f64).sqrt()
    }

    /// Whether `other`'s middle lies in this rectangle, edges included:
    /// `x0 <= (other.x0 + other.x1) / 2 <= x1`, and so in y, compared
    /// exactly, by the doubled ints, where Python compared the float
    /// middle with the ints, which is the same wherever the float holds the
    /// middle, as for every edge within 2^52 nm of the origin (`between`).
    pub fn holds_middle(&self, other: &Rect) -> bool {
        let twice = |v: i64| 2 * i128::from(v);
        let (x, y) = (
            i128::from(other.x0) + i128::from(other.x1),
            i128::from(other.y0) + i128::from(other.y1),
        );
        twice(self.x0) <= x && x <= twice(self.x1) && twice(self.y0) <= y && y <= twice(self.y1)
    }

    /// How far apart this rectangle and `other` face each other along x or
    /// along y, under `space`, the strip between their facing edges within
    /// their common extent across them, and that extent; None where they
    /// don't so face: connectivity.py's `facing_gap`, along x first. The
    /// extent panics past 64 bits, where Python's int goes on; the gap,
    /// under `space`, never does.
    pub fn facing_gap(&self, other: &Rect, space: i64) -> Option<Facing> {
        let (a, b) = (self, other);
        let across_y = (a.y0.max(b.y0), a.y1.min(b.y1));
        let across_x = (a.x0.max(b.x0), a.x1.min(b.x1));
        if across_y.1 > across_y.0 {
            let (left, right) = if a.x0 <= b.x0 { (a, b) } else { (b, a) };
            let gap = i128::from(right.x0) - i128::from(left.x1);
            if 0 < gap && gap < i128::from(space) {
                return Some(Facing {
                    gap: gap as i64,
                    strip: Rect::new(left.x1, across_y.0, right.x0, across_y.1),
                    across: in_64_bits(across_y.1.checked_sub(across_y.0)),
                });
            }
        }
        if across_x.1 > across_x.0 {
            let (low, high) = if a.y0 <= b.y0 { (a, b) } else { (b, a) };
            let gap = i128::from(high.y0) - i128::from(low.y1);
            if 0 < gap && gap < i128::from(space) {
                return Some(Facing {
                    gap: gap as i64,
                    strip: Rect::new(across_x.0, low.y1, across_x.1, high.y0),
                    across: in_64_bits(across_x.1.checked_sub(across_x.0)),
                });
            }
        }
        None
    }

    /// How far the rectangle reaches toward `side`: its y1 for the top, its
    /// x0 for the left, and so on: abutment.py's `reach`.
    pub fn reach(&self, side: Side) -> i64 {
        match side {
            Side::Top => self.y1,
            Side::Bottom => self.y0,
            Side::Left => self.x0,
            Side::Right => self.x1,
        }
    }
}

/// A length that Python's int holds past 64 bits, where the Rust's has
/// none: a panic, which PyO3 raises in Python, whatever the calling crate's
/// overflow checks: these small methods are compiled into the crate that
/// calls them, with its flags, so that one built without them would wrap.
fn in_64_bits(length: Option<i64>) -> i64 {
    length.expect("a length past 64 bits")
}

/// `(a + b) // 2`, as Python's ints compute it.
fn middle(a: i64, b: i64) -> i64 {
    let sum = i128::from(a) + i128::from(b);
    // Within i64's range, as the mean of two i64s is.
    sum.div_euclid(2) as i64
}

/// A rectangle as Python's `str` of a `Rect` writes it, in um: each nm
/// divided by 1000 as Python divides ints, correctly rounded at any
/// length (`python_format::true_divide`), in the format "g".
impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let um = |nm: i64| python_format::format_g(python_format::true_divide(nm, 1000));
        write!(
            f,
            "({}, {})-({}, {}) um",
            um(self.x0),
            um(self.y0),
            um(self.x1),
            um(self.y1)
        )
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
