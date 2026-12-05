// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Rectangles and transformations in integer nanometers, and geometry's
//! algorithms over many rectangles: `encloses`, `union_area`, `covered`,
//! `regions`, `Region` and `joined` of geometry.py, which calls them
//! through ledare.layout._core (proposals/done/rows_in_rust.md, step 6), and
//! `within`, which `Region` reads.
//!
//! `Rect` and `Transform` are the one implementation of Python's values of
//! those names: `_core`'s `Rect` and `Transform` (core_extension.rs) each
//! hold one and call its methods, and geometry.py gives them under its
//! names (proposals/done/layout_in_rust.md, step 2), so that nothing of theirs
//! is in both languages. Where a method answers what a function of
//! Python's did, the function calls it through `_core` (`facing_gap`,
//! connectivity.py's; `reach` was abutment.py's); the rest of what the
//! spacing, the devices' drawing (the crate `devices`), the tap distance
//! (the crate `taps`) and the routing lowering read is theirs alone.
//!
//! The answers are Python's, to the bit, as long as they hold in 64 bits:
//! lengths are whole nm, a product or a sum that could pass 64 bits is
//! computed in 128, and where Python compared a float midpoint (`encloses`)
//! this compares the doubled integers, which give the same answer for every
//! edge within 2^52 nm of the origin (`between`). An edge past 64 bits,
//! which Python's ints held and no layout reaches, is refused where a
//! rectangle is made; a method whose answer may pass them has a form that
//! holds it exactly (`spans`, `wide_area`, `wide_point`, `facing_strip`)
//! or says None (`checked_moved`, ...), which `_core` gives Python as its
//! exact int or refuses as an OverflowError, and a form for the Rust's
//! callers that panics there (`in_64_bits`).

use std::collections::BTreeMap;
use std::fmt;

/// An axis-aligned rectangle, in nm: x0 < x1 and y0 < y1, as Python's
/// `Rect` checks when made (`Rect::checked`). Ordered as Python orders it,
/// by x0, y0, x1, then y1, as its dataclass was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// A rectangle that Python's `Rect` refuses as empty, which its error
/// names in its words (`Display`).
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transform {
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
}

/// A rotation of none of a transform's four, which Python's `Transform`
/// refuses when made, in its words (`Display`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unturned(pub i64);

impl fmt::Display for Unturned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rotation must be a multiple of 90, not {}", self.0)
    }
}

impl std::error::Error for Unturned {}

impl Transform {
    /// The transform, or the error of a rotation of none of the four.
    pub fn checked(x: i64, y: i64, rotation: i64, mirror: bool) -> Result<Transform, Unturned> {
        match rotation {
            0 | 90 | 180 | 270 => Ok(Transform {
                x,
                y,
                rotation: rotation as i32,
                mirror,
            }),
            other => Err(Unturned(other)),
        }
    }

    /// Where the transform puts the point (x, y), exact, of any point of
    /// 128 bits, as Python's ints did; None where a coordinate passes 128
    /// bits, as no layout's comes near.
    pub fn wide_point(&self, x: i128, y: i128) -> Option<(i128, i128)> {
        let (x, y) = self.checked_linear(x, y)?;
        Some((
            x.checked_add(i128::from(self.x))?,
            y.checked_add(i128::from(self.y))?,
        ))
    }

    /// Where the transform puts the point (x, y), None where a coordinate
    /// passes 64 bits (`wide_point`, which holds any point of 64 bits).
    pub fn checked_point(&self, x: i64, y: i64) -> Option<(i64, i64)> {
        let (x, y) = self.wide_point(i128::from(x), i128::from(y))?;
        Some((i64::try_from(x).ok()?, i64::try_from(y).ok()?))
    }

    /// Where the transform puts the point (x, y); it panics where a
    /// coordinate passes 64 bits (`checked_point`).
    pub fn point(&self, x: i64, y: i64) -> (i64, i64) {
        self.checked_point(x, y).expect(PAST_64_BITS)
    }

    /// The point mirrored and turned, not moved: the transform's linear
    /// part, None where a coordinate's negation passes 128 bits. It panics
    /// on a rotation of none of the four, which `checked` refuses.
    fn checked_linear(&self, x: i128, y: i128) -> Option<(i128, i128)> {
        let y = if self.mirror { y.checked_neg()? } else { y };
        Some(match self.rotation {
            0 => (x, y),
            90 => (y.checked_neg()?, x),
            180 => (x.checked_neg()?, y.checked_neg()?),
            270 => (y, x.checked_neg()?),
            other => panic!("a rotation of 0, 90, 180 or 270 degrees, not {other}"),
        })
    }

    /// Where the transform's linear part, its mirror then its turn, puts
    /// the unit vectors (1, 0) and (0, 1), as `wide_point` turns a point:
    /// what composes transforms exactly in 128 bits; `Unturned` of a
    /// rotation of none of the four, which `checked` refuses.
    pub fn unit_images(&self) -> Result<[(i128, i128); 2], Unturned> {
        if !matches!(self.rotation, 0 | 90 | 180 | 270) {
            return Err(Unturned(i64::from(self.rotation)));
        }
        Ok([self.linear(1, 0), self.linear(0, 1)])
    }

    /// The linear part of a point of 64 bits, or of a unit vector, which
    /// 128 bits always hold (`checked_linear`).
    fn linear(&self, x: i128, y: i128) -> (i128, i128) {
        self.checked_linear(x, y)
            .expect("a point of 64 bits, which 128 hold turned")
    }

    /// `rect` where the transform puts it, the box of its two corners'
    /// images; None where a coordinate passes 64 bits.
    pub fn checked_rect(&self, rect: &Rect) -> Option<Rect> {
        let (ax, ay) = self.checked_point(rect.x0, rect.y0)?;
        let (bx, by) = self.checked_point(rect.x1, rect.y1)?;
        Some(Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)))
    }

    /// `rect` where the transform puts it; it panics where a coordinate
    /// passes 64 bits (`checked_rect`).
    pub fn rect(&self, rect: &Rect) -> Rect {
        self.checked_rect(rect).expect(PAST_64_BITS)
    }

    /// This transform followed by `outer`: the linear parts composed by
    /// their effect on the unit vectors, whose turn of (1, 0) is the
    /// rotation, as the mirror keeps it, and a mirror where they turn the
    /// plane over; this one's offset where `outer` puts it, None where it
    /// passes 64 bits.
    pub fn checked_then(&self, outer: &Transform) -> Option<Transform> {
        let image = |x: i128, y: i128| {
            let (x, y) = self.linear(x, y);
            outer.linear(x, y)
        };
        let (ex, ey) = (image(1, 0), image(0, 1));
        let mirror = ex.0 * ey.1 - ex.1 * ey.0 < 0;
        let rotation = match ex {
            (1, 0) => 0,
            (0, 1) => 90,
            (-1, 0) => 180,
            (0, -1) => 270,
            other => unreachable!("a unit vector turned by quarters, not {other:?}"),
        };
        let (x, y) = outer.checked_point(self.x, self.y)?;
        Some(Transform {
            x,
            y,
            rotation,
            mirror,
        })
    }

    /// This transform followed by `outer`; it panics where its offset
    /// passes 64 bits (`checked_then`).
    pub fn then(&self, outer: &Transform) -> Transform {
        self.checked_then(outer).expect(PAST_64_BITS)
    }

    /// The transform that undoes this one: it takes where this one puts a
    /// point back to the point. Mirroring then turning by r is undone by
    /// turning by -r, then mirroring, which is mirroring, then turning by
    /// r. None where its offset passes 64 bits.
    pub fn checked_inverse(&self) -> Option<Transform> {
        let rotation = if self.mirror {
            self.rotation
        } else {
            (360 - self.rotation) % 360
        };
        let linear = Transform {
            x: 0,
            y: 0,
            rotation,
            mirror: self.mirror,
        };
        let (x, y) = linear.linear(-i128::from(self.x), -i128::from(self.y));
        Some(Transform {
            x: i64::try_from(x).ok()?,
            y: i64::try_from(y).ok()?,
            ..linear
        })
    }

    /// The transform that undoes this one; it panics where its offset
    /// passes 64 bits (`checked_inverse`).
    pub fn inverse(&self) -> Transform {
        self.checked_inverse().expect(PAST_64_BITS)
    }

    /// The transform moved by (dx, dy), its mirror and its turn kept, as
    /// `Instance.move` moves an instance's; None past 64 bits.
    pub fn checked_moved(&self, dx: i64, dy: i64) -> Option<Transform> {
        Some(Transform {
            x: self.x.checked_add(dx)?,
            y: self.y.checked_add(dy)?,
            ..*self
        })
    }

    /// The transform moved by (dx, dy); it panics past 64 bits
    /// (`checked_moved`).
    pub fn moved(&self, dx: i64, dy: i64) -> Transform {
        self.checked_moved(dx, dy).expect(PAST_64_BITS)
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
    /// `Rect.centered`, the extra nm of an odd size on the high side, an
    /// error where it is empty; None where an edge passes 64 bits.
    pub fn checked_centered(
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    ) -> Option<Result<Rect, Empty>> {
        let (x0, y0) = (
            x.checked_sub(width.div_euclid(2))?,
            y.checked_sub(height.div_euclid(2))?,
        );
        Some(Rect::checked(
            x0,
            y0,
            x0.checked_add(width)?,
            y0.checked_add(height)?,
        ))
    }

    /// A rectangle of the given size, centred on (x, y); it panics where an
    /// edge passes 64 bits (`checked_centered`).
    pub fn centered(x: i64, y: i64, width: i64, height: i64) -> Result<Rect, Empty> {
        Rect::checked_centered(x, y, width, height).expect(PAST_64_BITS)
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

    /// The width and the height, exact: each within 128 bits, as Python's
    /// ints held them.
    pub fn spans(&self) -> (i128, i128) {
        (
            i128::from(self.x1) - i128::from(self.x0),
            i128::from(self.y1) - i128::from(self.y0),
        )
    }

    /// The area of a rectangle as made (x0 < x1 and y0 < y1), exact: at
    /// most (2^64 - 1)^2, which 128 bits unsigned hold.
    pub fn wide_area(&self) -> u128 {
        let (width, height) = self.spans();
        width.unsigned_abs() * height.unsigned_abs()
    }

    /// The centre's x, rounded down, exactly at either end of 64 bits.
    pub fn cx(&self) -> i64 {
        middle(self.x0, self.x1)
    }

    /// The centre's y, rounded down.
    pub fn cy(&self) -> i64 {
        middle(self.y0, self.y1)
    }

    /// The rectangle moved by (dx, dy), None where an edge passes 64 bits.
    pub fn checked_moved(&self, dx: i64, dy: i64) -> Option<Rect> {
        Some(Rect::new(
            self.x0.checked_add(dx)?,
            self.y0.checked_add(dy)?,
            self.x1.checked_add(dx)?,
            self.y1.checked_add(dy)?,
        ))
    }

    /// The rectangle moved by (dx, dy); it panics where an edge passes 64
    /// bits (`checked_moved`).
    pub fn moved(&self, dx: i64, dy: i64) -> Rect {
        self.checked_moved(dx, dy).expect(PAST_64_BITS)
    }

    /// The rectangle grown by `x` left and right and `y` at the top and
    /// bottom: Python's `grown(x, y)`, an error where it is then empty;
    /// None where an edge passes 64 bits.
    pub fn checked_grown(&self, x: i64, y: i64) -> Option<Result<Rect, Empty>> {
        Some(Rect::checked(
            self.x0.checked_sub(x)?,
            self.y0.checked_sub(y)?,
            self.x1.checked_add(x)?,
            self.y1.checked_add(y)?,
        ))
    }

    /// The rectangle grown by `x` left and right and `y` at the top and
    /// bottom; it panics where an edge passes 64 bits (`checked_grown`).
    pub fn grown(&self, x: i64, y: i64) -> Result<Rect, Empty> {
        self.checked_grown(x, y).expect(PAST_64_BITS)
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

    /// The gaps between the rectangles along x and along y, 0 where they
    /// meet across it, each within 64 bits unsigned.
    pub fn gaps(&self, other: &Rect) -> (u64, u64) {
        let gap = |low: i64, high: i64, other_low: i64, other_high: i64| -> u64 {
            let below = i128::from(other_low) - i128::from(high);
            let above = i128::from(low) - i128::from(other_high);
            // At most 2^64 - 2, the span of 64 bits less an edge's width.
            below.max(above).max(0) as u64
        };
        (
            gap(self.x0, self.x1, other.x0, other.x1),
            gap(self.y0, self.y1, other.y0, other.y1),
        )
    }

    /// The square of the Euclidean distance between the rectangles, 0 if
    /// they touch or overlap, exact; None where it passes 2^128, as no
    /// square of a length of 64 bits does, where Python's int goes on: the
    /// sum of the squares of `gaps`.
    pub fn squared_distance(&self, other: &Rect) -> Option<u128> {
        let (dx, dy) = self.gaps(other);
        let (dx, dy) = (u128::from(dx), u128::from(dy));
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
    /// their common extent across them, and that extent, exact in 128
    /// bits; None where they don't so face: connectivity.py's
    /// `facing_gap`, along x first. The gap, under `space`, holds in 64.
    pub fn facing_strip(&self, other: &Rect, space: i64) -> Option<(i64, Rect, i128)> {
        let (a, b) = (self, other);
        let across_y = (a.y0.max(b.y0), a.y1.min(b.y1));
        let across_x = (a.x0.max(b.x0), a.x1.min(b.x1));
        let extent = |(low, high): (i64, i64)| i128::from(high) - i128::from(low);
        if across_y.1 > across_y.0 {
            let (left, right) = if a.x0 <= b.x0 { (a, b) } else { (b, a) };
            let gap = i128::from(right.x0) - i128::from(left.x1);
            if 0 < gap && gap < i128::from(space) {
                let strip = Rect::new(left.x1, across_y.0, right.x0, across_y.1);
                return Some((gap as i64, strip, extent(across_y)));
            }
        }
        if across_x.1 > across_x.0 {
            let (low, high) = if a.y0 <= b.y0 { (a, b) } else { (b, a) };
            let gap = i128::from(high.y0) - i128::from(low.y1);
            if 0 < gap && gap < i128::from(space) {
                let strip = Rect::new(across_x.0, low.y1, across_x.1, high.y0);
                return Some((gap as i64, strip, extent(across_x)));
            }
        }
        None
    }

    /// The facing of this rectangle and `other` under `space`
    /// (`facing_strip`), whose extent across panics past 64 bits.
    pub fn facing_gap(&self, other: &Rect, space: i64) -> Option<Facing> {
        let (gap, strip, across) = self.facing_strip(other, space)?;
        Some(Facing {
            gap,
            strip,
            across: in_64_bits(i64::try_from(across).ok()),
        })
    }

    /// How far the rectangle reaches toward `side`: its y1 for the top, its
    /// x0 for the left, and so on, as abutment.py's `reach` was.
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
    length.expect(PAST_64_BITS)
}

/// The words of `in_64_bits`' panic, and of each method's whose checked
/// form gives None past 64 bits.
const PAST_64_BITS: &str = "a length past 64 bits";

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
/// where it passes 128 bits (`union_area_steps`).
pub fn union_area(rects: &[Rect]) -> Option<i128> {
    union_area_steps(rects).0
}

/// `union_area`, and an estimate of its work, which a caller's tests
/// count: the steps of a sweep in x with the covered length in y held in a
/// segment tree of cover counts over the compressed ys, updated bottom up,
/// O(n log n) of n rectangles. A rectangle empty in x or in y covers
/// nothing, as the scan that it replaces found. Of rectangles of which one
/// is inverted in y and not empty in x, the area is the scan's, which added
/// its negative height, in the scan's n² (`scanned_union_area`), its work
/// counted n², saturated (`scan_steps`): no caller in Ledare gives one, as
/// each clips with an overlap or refuses an empty rectangle, but
/// `Rect::new` makes one, and the Python binding reads one of any object's
/// ints. Each stretch in x adds its covered
/// length times its width in turn, every term at least 0, so that the
/// area is None exactly where the scan's was, where it passes 128 bits.
pub fn union_area_steps(rects: &[Rect]) -> (Option<i128>, usize) {
    if rects.iter().any(|r| r.x0 < r.x1 && r.y1 < r.y0) {
        return (scanned_union_area(rects), scan_steps(rects.len()));
    }
    let rects: Vec<&Rect> = rects
        .iter()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .collect();
    let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    ys.sort_unstable();
    ys.dedup();
    let stretches = ys.len().saturating_sub(1);
    let size = stretches.next_power_of_two().max(1);
    let mut full = vec![0_i128; 2 * size];
    for (j, pair) in ys.windows(2).enumerate() {
        full[size + j] = i128::from(pair[1]) - i128::from(pair[0]);
    }
    for node in (1..size).rev() {
        full[node] = full[2 * node] + full[2 * node + 1];
    }
    let (mut counts, mut covered) = (vec![0_i64; 2 * size], vec![0_i128; 2 * size]);
    let pull = |node: usize, counts: &[i64], covered: &mut [i128]| {
        covered[node] = if counts[node] > 0 {
            full[node]
        } else if node >= size {
            0
        } else {
            covered[2 * node] + covered[2 * node + 1]
        };
    };
    let mut events: Vec<(i64, i64, usize, usize)> = Vec::with_capacity(2 * rects.len());
    for r in &rects {
        let (low, high) = (
            ys.partition_point(|y| *y < r.y0),
            ys.partition_point(|y| *y < r.y1),
        );
        events.push((r.x0, 1, low, high));
        events.push((r.x1, -1, low, high));
    }
    events.sort_unstable();
    let mut steps: usize = 0;
    let mut area: Option<i128> = Some(0);
    let mut last: Option<i64> = None;
    for (x, change, low, high) in events {
        if let (Some(from), Some(sum)) = (last, area) {
            let width = i128::from(x) - i128::from(from);
            area = covered[1]
                .checked_mul(width)
                .and_then(|term| sum.checked_add(term));
        }
        last = Some(x);
        // The stretches from `low` to `high`, of their canonical nodes, then
        // each node above the two ends recomputed.
        let (mut a, mut b) = (low + size, high + size);
        let ends = (a, b.saturating_sub(1).max(a));
        while a < b {
            steps += 1;
            if a & 1 == 1 {
                counts[a] += change;
                pull(a, &counts, &mut covered);
                a += 1;
            }
            if b & 1 == 1 {
                b -= 1;
                counts[b] += change;
                pull(b, &counts, &mut covered);
            }
            a >>= 1;
            b >>= 1;
        }
        for end in [ends.0, ends.1] {
            let mut node = end >> 1;
            while node >= 1 {
                steps += 1;
                pull(node, &counts, &mut covered);
                node >>= 1;
            }
        }
        if area.is_none() {
            break;
        }
    }
    (area, steps)
}

/// The work of a scan of `n` rectangles, n², an estimate that saturates
/// where it passes the count's bits, which no area depends on.
fn scan_steps(n: usize) -> usize {
    n.saturating_mul(n)
}

/// `union_area` by a scan of every rectangle for each stretch in x, n² of
/// n rectangles: the measure of rectangles of which one is inverted in y,
/// whose negative height the scan adds as it did, which no caller gives.
fn scanned_union_area(rects: &[Rect]) -> Option<i128> {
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

fn find_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn union_roots(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find_root(parent, a), find_root(parent, b));
    if ra != rb {
        parent[ra] = rb;
    }
}

struct TouchSegTree {
    active: Vec<bool>,
    cover: Vec<Vec<usize>>,
    sub_rep: Vec<Option<usize>>,
    sub_unmerged: Vec<bool>,
}

impl TouchSegTree {
    fn new(n_rects: usize, m: usize) -> Self {
        let cap = m.max(1).saturating_mul(4);
        Self {
            active: vec![false; n_rects],
            cover: vec![Vec::new(); cap],
            sub_rep: vec![None; cap],
            sub_unmerged: vec![false; cap],
        }
    }

    fn top_active(&mut self, u: usize) -> Option<usize> {
        while let Some(&id) = self.cover[u].last() {
            if self.active[id] {
                return Some(id);
            }
            self.cover[u].pop();
        }
        None
    }

    fn pull(&mut self, u: usize, is_leaf: bool) {
        let top = self.top_active(u);
        self.sub_rep[u] = if is_leaf {
            top
        } else {
            top.or(self.sub_rep[u * 2]).or(self.sub_rep[u * 2 + 1])
        };
    }

    fn drain_unmerged(&mut self, u: usize, nl: usize, nr: usize, id: usize, parent: &mut [usize]) {
        let Some(rep) = self.sub_rep[u] else {
            self.sub_unmerged[u] = false;
            return;
        };
        if let Some(top) = self.top_active(u) {
            union_roots(parent, id, top);
        }
        union_roots(parent, id, rep);
        if !self.sub_unmerged[u] {
            return;
        }
        self.sub_unmerged[u] = false;
        if nl + 1 < nr {
            let mid = nl + (nr - nl) / 2;
            self.drain_unmerged(u * 2, nl, mid, id, parent);
            self.drain_unmerged(u * 2 + 1, mid, nr, id, parent);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn enter(
        &mut self,
        u: usize,
        nl: usize,
        nr: usize,
        ql: usize,
        qr: usize,
        id: usize,
        parent: &mut [usize],
    ) {
        if let Some(top) = self.top_active(u) {
            union_roots(parent, id, top);
        }
        if ql <= nl && nr <= qr {
            self.drain_unmerged(u, nl, nr, id, parent);
            self.cover[u].push(id);
            self.sub_rep[u] = Some(id);
            return;
        }
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            self.enter(u * 2, nl, mid, ql, qr, id, parent);
        }
        if qr > mid {
            self.enter(u * 2 + 1, mid, nr, ql, qr, id, parent);
        }
        self.sub_unmerged[u] = true;
        self.pull(u, false);
    }

    fn leave(&mut self, u: usize, nl: usize, nr: usize, ql: usize, qr: usize) {
        if ql <= nl && nr <= qr {
            self.pull(u, nl + 1 == nr);
            return;
        }
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            self.leave(u * 2, nl, mid, ql, qr);
        }
        if qr > mid {
            self.leave(u * 2 + 1, mid, nr, ql, qr);
        }
        self.pull(u, false);
    }
}

/// Unions every pair of rectangles overlapping strictly along the sweep axis
/// and intersecting closed along the orthogonal axis in `O(N log N)`.
fn sweep_touch_axis(rects: &[Rect], swap_xy: bool, parent: &mut [usize]) {
    let mut coords: Vec<i64> = Vec::with_capacity(rects.len().saturating_mul(2));
    let mut events: Vec<(i64, u8, usize)> = Vec::with_capacity(rects.len().saturating_mul(2));
    for (i, r) in rects.iter().enumerate() {
        let (s0, s1, t0, t1) = if swap_xy {
            (r.y0, r.y1, r.x0, r.x1)
        } else {
            (r.x0, r.x1, r.y0, r.y1)
        };
        if s0 < s1 && t0 <= t1 {
            coords.push(t0);
            coords.push(t1);
            events.push((s0, 1, i));
            events.push((s1, 0, i));
        }
    }
    if events.is_empty() {
        return;
    }
    coords.sort_unstable();
    coords.dedup();
    // Process Leave (0) before Enter (1) at equal sweep coordinates so two
    // rectangles are simultaneously active iff they overlap strictly on the
    // sweep axis (`x > 0` for X sweep, `y > 0` for Y sweep).
    events.sort_unstable_by_key(|&(s, kind, i)| (s, kind, i));

    let m = coords.len();
    let mut ranges: Vec<(usize, usize)> = vec![(0, 0); rects.len()];
    for (i, r) in rects.iter().enumerate() {
        let (s0, s1, t0, t1) = if swap_xy {
            (r.y0, r.y1, r.x0, r.x1)
        } else {
            (r.x0, r.x1, r.y0, r.y1)
        };
        if s0 < s1 && t0 <= t1 {
            let q0 = coords.binary_search(&t0).expect("t0 present");
            let q1 = coords.binary_search(&t1).expect("t1 present") + 1;
            ranges[i] = (q0, q1);
        }
    }

    let mut tree = TouchSegTree::new(rects.len(), m);
    for (_, kind, i) in events {
        let (q0, q1) = ranges[i];
        if kind == 0 {
            tree.active[i] = false;
            tree.leave(1, 0, m, q0, q1);
        } else {
            tree.active[i] = true;
            tree.enter(1, 0, m, q0, q1, i, parent);
        }
    }
}

/// `rects`' indices grouped by touch, transitively, as shapes of one layer
/// join (`Rect::touches`): each group in the order of its indices, the
/// groups in the order of their first.
pub fn regions(rects: &[Rect]) -> Vec<Vec<usize>> {
    if rects.is_empty() {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    if rects.len() <= 64 {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by_key(|&i| rects[i].x0);
        for (k, &i) in order.iter().enumerate() {
            let a = &rects[i];
            for &j in &order[k + 1..] {
                if rects[j].x0 > a.x1 {
                    break;
                }
                if a.touches(&rects[j]) {
                    union_roots(&mut parent, i, j);
                }
            }
        }
    } else {
        // `Rect::touches` holds iff `(x > 0 && y >= 0) || (x >= 0 && y > 0)`,
        // resolved in two symmetric `O(N log N)` sweep-line passes.
        sweep_touch_axis(rects, false, &mut parent);
        sweep_touch_axis(rects, true, &mut parent);
    }
    // Each root's group, in the order of its first index: Python sorted
    // the groups, lists of ascending indices that share none, which
    // orders them by their first.
    let mut group_of = vec![usize::MAX; rects.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..rects.len() {
        let root = find_root(&mut parent, i);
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

/// Intervals, each by its index among those given, kept so that those that
/// come within a span are found without reading every one: in classes by
/// length, each of lengths below a power of two, sorted by their starts,
/// so that an interval of a class that reaches into a span starts at most
/// the class's bound before it. The shapes of a side that moves are
/// searched by it, across the way that the side moves, for those that come
/// within a space of a shape of the other side (spacing.rs's `apart`,
/// rows/seams.rs's).
pub struct Intervals {
    classes: Vec<(i128, Vec<(i128, usize)>)>,
}

impl Intervals {
    /// The index of `intervals`, each from its start to its end, in nm: a
    /// rectangle's ends, so that a length is below 2^64 and its class's
    /// bound at most 2^64.
    pub fn of(intervals: impl Iterator<Item = (i64, i64)>) -> Intervals {
        let mut by: BTreeMap<u32, Vec<(i128, usize)>> = BTreeMap::new();
        for (k, (lo, hi)) in intervals.enumerate() {
            // Below 2^bits, as a length of 0, or an end before the start,
            // is below 2^0.
            let length = (i128::from(hi) - i128::from(lo)).max(0).unsigned_abs();
            let bits = 128 - length.leading_zeros();
            by.entry(bits).or_default().push((i128::from(lo), k));
        }
        let classes = by
            .into_iter()
            .map(|(bits, mut starts)| {
                starts.sort_unstable();
                (1i128 << bits, starts)
            })
            .collect();
        Intervals { classes }
    }

    /// Calls `found` with each interval, by index, that may reach into
    /// the span from `lo` to `hi`, ends excluded: every one that starts
    /// before `hi` and ends after `lo`, and perhaps others. The span's ends
    /// may lie past 64 bits by a 64-bit length, as a rectangle's ends
    /// widened by a space do, which `i128` holds exactly with a class's
    /// bound taken off.
    pub fn within(&self, lo: i128, hi: i128, mut found: impl FnMut(usize)) {
        for (bound, starts) in &self.classes {
            let from = starts.partition_point(|&(start, _)| start <= lo - bound);
            let to = starts.partition_point(|&(start, _)| start < hi);
            for &(_, k) in starts.get(from..to).unwrap_or(&[]) {
                found(k);
            }
        }
    }
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
