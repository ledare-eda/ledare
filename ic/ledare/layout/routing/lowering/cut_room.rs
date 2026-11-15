//! Where cuts fit within the shapes that a cut lands on, by a PDK's
//! enclosures and spaces, as cut_room.py finds it (proposals/
//! lowering_in_rust.md, "Starting early"): where the lowering draws a
//! via's cuts after the solve ([`places`], which cuts.py's `contact_cuts`
//! reads), and whether two fit ([`fits`]). The connections that cuts make,
//! which the redundant cuts' check reads, are
//! ic/ledare/layout/cut_connections.py's.
//!
//! A cut lies within one shape of the conductor below and one of the
//! conductor above, each enclosing it by its sides on two opposite sides
//! and by its ends on the other two, either way round, and keeps the
//! layer's space from every other cut along x or along y. A place across
//! two shapes of a conductor, or nearer another cut on a diagonal, as
//! DRC's corner space may allow, isn't measured. A place is a cut's bottom
//! left corner, and a range of places, (x0, y0, x1, y1), is closed, so it
//! may be a line or a point, as a rectangle can't.
//!
//! Each function gives what the Python's gives, in the same order. The
//! Python sorts every set before it iterates one, as a `BTreeSet` keeps
//! them here; each of its `min`s by a key ends the key with the candidate
//! itself, so that no two tie, and where candidates tie otherwise, in
//! `_frame` and `_placed`, the first wins, as here; and its `//` and `%`
//! are Python's (`exact`), as `_paired`'s axes divide coordinates that may
//! be negative. Coordinates are exact as Python's ints are: the shapes'
//! edges, 64 bits, are taken as i128, in which every sum, difference,
//! doubling and mirror image of them runs (a frame's mirror image of a shape
//! about the single cut's centre may pass 64 bits); a range's area is a
//! u128, and the square of a distance, which may pass 128 bits, a 256-bit
//! pair of halves (`Squared`). Places and ranges are i128 too, which narrow
//! where the Python's do, at the cuts' message.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fmt;

use exact::{floor_div_wide, floor_mod_wide, true_divide_wide};
use geometry::Rect;
use python_format::{format_g, true_divide};

/// A closed range of places, (x0, y0, x1, y1), in nm, exact as the
/// Python's ints: past 64 bits in a mirror image's frame, and where an
/// enclosure below 0 or a size below 1 nm reaches past a shape's edges.
pub type Range = (i128, i128, i128, i128);

/// A place: a cut's bottom left corner, (x, y), in nm, exact alike.
pub type Place = (i128, i128);

type Span = Range;
type Point = Place;

/// One of a place's coordinates, x or y.
type Coordinate = fn(&Point) -> i128;

/// A rectangle as the crate computes with it: a shape's or a cut's edges as
/// i128, which its mirror images may pass 64 bits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Box4 {
    x0: i128,
    y0: i128,
    x1: i128,
    y1: i128,
}

impl Box4 {
    fn of(r: &Rect) -> Box4 {
        Box4 {
            x0: r.x0.into(),
            y0: r.y0.into(),
            x1: r.x1.into(),
            y1: r.y1.into(),
        }
    }

    /// Whether the two share area (`Rect.overlaps`).
    fn overlaps(&self, other: &Box4) -> bool {
        self.x0 < other.x1 && other.x0 < self.x1 && self.y0 < other.y1 && other.y0 < self.y1
    }
}

fn boxes(rects: &[Rect]) -> Vec<Box4> {
    rects.iter().map(Box4::of).collect()
}

/// A length given as i64, a size, a space or an enclosure, as the crate
/// computes with it.
fn wide(nm: i64) -> i128 {
    nm.into()
}

/// How far a cut's conductor below and its conductor above must enclose
/// it: each on two opposite sides, and by its ends on the other two, as
/// (sides, ends).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Enclosures {
    pub below: (i64, i64),
    pub above: (i64, i64),
}

/// What [`places`] refuses, in the words of the Python's `LayoutError`, a
/// refusal of the request's geometry, which a result holds as `Refused` of
/// kind REQUEST (lowering.proto): a shape, another cut or the single cut off
/// the grid, or the cut's size or its bounds; or cuts `size` wide `space`
/// apart whose pitch isn't positive, where it would place them (`_stacked`):
/// where it divides a range by the pitch, of 0, or would take a place that
/// the cuts that it took before leave free, as a cut at a pitch under 1 nm
/// rules out no place, its own included, which it would take again and
/// again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Shape { rect: Rect, grid: i64 },
    Cut { grid: i64 },
    Pitch { size: i128, space: i128 },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Shape { rect, grid } => write!(f, "{rect} is off the {grid} nm grid"),
            Refused::Cut { grid } => {
                write!(f, "the cut or its bounds are off the {grid} nm grid")
            }
            Refused::Pitch { size, space } => {
                let um = |nm: i128| format_g(true_divide_wide(nm, 1000));
                write!(
                    f,
                    "cuts {} um wide and {} um apart, whose pitch, {} um, isn't positive, stand \
                     on each other where the lowering places as many as fit",
                    um(*size),
                    um(*space),
                    um(size + space)
                )
            }
        }
    }
}

impl std::error::Error for Refused {}

/// Where the bottom left corner of a cut `size` wide may be within `r`, by
/// `enclosure`, its sides and its ends, either way round: a range for each
/// way, in order, one where both are the same.
pub fn corners(r: &Rect, enclosure: (i64, i64), size: i64) -> Vec<Range> {
    corners_of(
        &Box4::of(r),
        (wide(enclosure.0), wide(enclosure.1)),
        wide(size),
    )
}

fn corners_of(r: &Box4, enclosure: (i128, i128), size: i128) -> Vec<Span> {
    let (sides, ends) = enclosure;
    BTreeSet::from([(sides, ends), (ends, sides)])
        .into_iter()
        .filter_map(|(ex, ey)| {
            let (x0, y0) = (r.x0 + ex, r.y0 + ey);
            let (x1, y1) = (r.x1 - ex - size, r.y1 - ey - size);
            (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1, y1))
        })
        .collect()
}

/// Where a cut `size` wide may be within one of `lows`, shapes of the
/// conductor below, and one of `highs`, of the conductor above, by their
/// `enclosures`: a range for each pair of shapes that overlap, each way
/// round, each once, in order, whatever order the shapes are in.
pub fn ranges(lows: &[Rect], highs: &[Rect], size: i64, enclosures: &Enclosures) -> Vec<Range> {
    ranges_of(&boxes(lows), &boxes(highs), wide(size), enclosures)
}

fn ranges_of(lows: &[Box4], highs: &[Box4], size: i128, enclosures: &Enclosures) -> Vec<Span> {
    let (below, above) = (enclosures.below, enclosures.above);
    let (below, above) = (
        (wide(below.0), wide(below.1)),
        (wide(above.0), wide(above.1)),
    );
    let mut found = BTreeSet::new();
    for low in lows {
        for high in highs {
            if !low.overlaps(high) {
                continue;
            }
            for a in corners_of(low, below, size) {
                for b in corners_of(high, above, size) {
                    let both = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
                    if both.0 <= both.2 && both.1 <= both.3 {
                        found.insert(both);
                    }
                }
            }
        }
    }
    found.into_iter().collect()
}

/// The places in `places` that put a cut `size` wide `space` from each of
/// `cuts` along x or along y, at the extremes of where they may be: each
/// cut rules out an open range of places, so the free places furthest
/// apart, along x or along y, lie at an end of `places` or of a range that
/// a cut rules out, both ways. By x, then y.
pub fn free(places: Range, cuts: &[Rect], size: i64, space: i64) -> Vec<Place> {
    free_of(places, &boxes(cuts), wide(size), wide(space))
}

fn free_of(places: Span, cuts: &[Box4], size: i128, space: i128) -> Vec<Point> {
    let (x0, y0, x1, y1) = places;
    let near: Vec<Box4> = cuts
        .iter()
        .filter(|c| {
            c.x1 + space > x0
                && c.x0 - space - size < x1
                && c.y1 + space > y0
                && c.y0 - space - size < y1
        })
        .copied()
        .collect();
    let ends = |low: i128, high: i128, edges: &dyn Fn(&Box4) -> (i128, i128)| -> Vec<i128> {
        let mut found = BTreeSet::from([low, high]);
        for c in &near {
            let (after, before) = edges(c);
            found.insert(after);
            found.insert(before);
        }
        found
            .into_iter()
            .filter(|&v| low <= v && v <= high)
            .collect()
    };
    let xs = ends(x0, x1, &|c| (c.x1 + space, c.x0 - space - size));
    let ys = ends(y0, y1, &|c| (c.y1 + space, c.y0 - space - size));
    let mut found = Vec::new();
    for &x in &xs {
        for &y in &ys {
            if clear_of((x, y), &near, size, space) {
                found.push((x, y));
            }
        }
    }
    found
}

/// Whether a cut `size` wide at `place` is `space` from each of `cuts`,
/// along x or along y.
pub fn clear(at: Place, cuts: &[Rect], size: i64, space: i64) -> bool {
    clear_of(at, &boxes(cuts), wide(size), wide(space))
}

/// A rectangle's edges, (x0, y0, x1, y1), in nm, exact as the Python's
/// ints: a cut placed past a shape's edges by an enclosure below 0, which
/// may pass 64 bits.
pub type Edges = (i128, i128, i128, i128);

/// [`clear`] of `cuts` whose edges are exact (`clear`), as cuts.py's
/// `_clashing` reads the cuts that [`places`] gives.
pub fn clear_exact(at: Place, cuts: &[Edges], size: i64, space: i64) -> bool {
    let cuts: Vec<Box4> = cuts
        .iter()
        .map(|&(x0, y0, x1, y1)| Box4 { x0, y0, x1, y1 })
        .collect();
    clear_of(at, &cuts, wide(size), wide(space))
}

fn clear_of(place: Point, cuts: &[Box4], size: i128, space: i128) -> bool {
    let (x, y) = place;
    !cuts.iter().any(|c| {
        c.x0 - space - size < x && x < c.x1 + space && c.y0 - space - size < y && y < c.y1 + space
    })
}

/// Whether two cuts `size` wide fit, `space` apart, each within one of
/// `lows`, the shapes of the conductor below that a single cut lands on,
/// and one of `highs`, of the conductor above, by their `enclosures`, and
/// each `space` from every one of `others`, the layer's other cuts near
/// them, along x or along y: so that the single cut and a second could be
/// drawn there.
pub fn fits(
    lows: &[Rect],
    highs: &[Rect],
    others: &[Rect],
    size: i64,
    space: i64,
    enclosures: &Enclosures,
) -> bool {
    let (others, size, space) = (boxes(others), wide(size), wide(space));
    let found: Vec<Point> = ranges_of(&boxes(lows), &boxes(highs), size, enclosures)
        .into_iter()
        .flat_map(|r| free_of(r, &others, size, space))
        .collect();
    if found.is_empty() {
        return false;
    }
    let pitch = size + space;
    let spread = |v: Coordinate| {
        let (low, high) = bounds_of(found.iter().map(v));
        high - low
    };
    spread(|p| p.0) >= pitch || spread(|p| p.1) >= pitch
}

/// The places of as many cuts `size` wide as fit, as [`fits`] reads room
/// for them, within `lows` and `highs` by their `enclosures`, with their
/// corners within `bounds` where given, `space` apart and from each of
/// `others`; `array_space` apart instead where they are an array of at
/// least `array_cuts` both ways (GF180MCU's V*.2b), and on the `grid`, on
/// which every shape, cut, bound and size must stand, as a layout's do,
/// else [`Refused`], as where it would place cuts at a pitch, `size` and
/// the space between them, that isn't positive, as they would stand on
/// each other. `origin` is the single cut that they replace. Two
/// places or more exactly where [`fits`] finds room for two, and none
/// elsewhere, the single cut staying, so that the lowering leaves no
/// single cut that the redundant cuts' check finds room beside, on the
/// shapes that both see.
///
/// The more of two ways, the first where they tie: the largest array that
/// fits in one range, centred in it, as `primitives.cuts` centres an array
/// in a region, half a grid step towards `origin`'s centre where the slack
/// is an odd number of steps, less those that another cut stands too near;
/// and cuts placed one at a time from `origin` outward, each at the free
/// place that ranks first, across the ranges. Of the ranges' arrays, the
/// largest, then the one that ranks first (`Ranking`: its distances to
/// `origin` and to the ranges' middle, then to each other cut and to each
/// corner of the shapes, sorted), then the one of the largest range, then
/// the one most centred in its range. Where neither way gives two, the two
/// free places furthest apart, along x, or along y where they don't spread
/// a pitch along x, which [`fits`] finds wherever it finds room for two.
///
/// The places don't depend on the order of the shapes or the other cuts.
/// They are found in a frame of `origin`'s, whichever of the four, its own
/// or its mirror images about its centre's vertical, its horizontal or
/// both, sees the least serialisation of the shapes, the other cuts and
/// `bounds`, which a mirror image's frame sees too, and are mapped back;
/// ties that nothing a mirror keeps breaks, as between places that are
/// images under a symmetry of the configuration about its diagonal or a
/// quarter turn, go by the bottom left of that frame. So mirror images of
/// the shapes, `others`, `bounds` and `origin`, about x or about y or
/// both, give mirror images of the places, but for one exception. A
/// configuration that is its own mirror image, about one of those lines or
/// `origin`'s centre, takes a fill that is its own mirror image too, of
/// two cuts or more (`symmetric`), where one fits on the grid: all of
/// the centred array of a range symmetric about `origin`, its slack even,
/// or cuts placed a place and its images at a time, in pairs about an axis
/// at half a grid step. Where none fits, as where the axis would cut each
/// cut of a row across two shapes, it takes one that is its own image
/// under one of its mirror images where one fits, else the frame's own:
/// then two fit, as [`fits`] finds, but the places aren't their own mirror
/// image, and a mirror image of the configuration may take the image of
/// another fill, up to a pitch from it.
///
/// Panics where `grid` is 0, as the Python raises, or where `size` isn't
/// positive and a cut is drawn, as the Python's `Rect` raises: a fault,
/// not a refusal.
#[allow(clippy::too_many_arguments)]
pub fn places(
    lows: &[Rect],
    highs: &[Rect],
    others: &[Rect],
    size: i64,
    space: i64,
    enclosures: &Enclosures,
    grid: i64,
    origin: &Rect,
    bounds: Option<Range>,
    array_space: i64,
    array_cuts: i64,
) -> Result<Vec<Place>, Refused> {
    let off = |v: i128| floor_mod_wide(v, wide(grid)) != 0;
    for r in lows.iter().chain(highs).chain(others).chain([origin]) {
        if [r.x0, r.y0, r.x1, r.y1].into_iter().any(|v| off(wide(v))) {
            return Err(Refused::Shape { rect: *r, grid });
        }
    }
    if off(wide(size)) || bounds.is_some_and(|b| [b.0, b.1, b.2, b.3].into_iter().any(off)) {
        return Err(Refused::Cut { grid });
    }
    let (lows, highs, others, origin) =
        (boxes(lows), boxes(highs), boxes(others), Box4::of(origin));
    let (size, space, grid) = (wide(size), wide(space), wide(grid));
    let (array_space, array_cuts) = (wide(array_space), wide(array_cuts));
    let (flip, keeping) = frame(&lows, &highs, &others, size, &origin, bounds);
    let flipped = |rects: &[Box4]| -> Vec<Box4> { rects.iter().map(|r| flip.rect(r)).collect() };
    let (frame_lows, frame_highs, frame_others) =
        (flipped(&lows), flipped(&highs), flipped(&others));
    let frame_bounds = bounds.map(|b| flip.range(b));
    let mut found = placed(
        &frame_lows,
        &frame_highs,
        &frame_others,
        size,
        space,
        enclosures,
        grid,
        &origin,
        frame_bounds,
        array_space,
        array_cuts,
    )?;
    if !keeping.is_empty() {
        let ranges = within(&frame_lows, &frame_highs, size, enclosures, frame_bounds);
        let shapes = [frame_lows.as_slice(), frame_highs.as_slice()].concat();
        let rank = Ranking::new(&origin, &ranges, size, &shapes, &frame_others);
        found = symmetric(
            found,
            &ranges,
            &rank,
            &frame_others,
            size,
            space,
            grid,
            &keeping,
            array_space,
            array_cuts,
        )?;
    }
    // Back in the shapes' frame.
    let mut mapped: Vec<Place> = found.into_iter().map(|p| flip.place(p)).collect();
    mapped.sort();
    Ok(mapped)
}

/// Whether `places` stand in at least `cuts` columns and `cuts` rows. Only
/// the places count: another cut near enough to join their array, which
/// GF180MCU's V*.2b counts too, doesn't: DRC holds that, and no layout
/// reaches it, as a contact's via fills one row along its head.
pub fn is_array(places: &[Place], cuts: i64) -> bool {
    is_array_of(places, cuts.into())
}

fn is_array_of(places: &[Point], cuts: i128) -> bool {
    let count = |v: Coordinate| places.iter().map(v).collect::<BTreeSet<_>>().len();
    usize::try_from(cuts)
        .is_ok_and(|cuts| cuts > 0 && count(|p| p.0) >= cuts && count(|p| p.1) >= cuts)
}

/// The ranges of places within `lows` and `highs`, cut to `bounds`
/// (`_within`).
fn within(
    lows: &[Box4],
    highs: &[Box4],
    size: i128,
    enclosures: &Enclosures,
    bounds: Option<Span>,
) -> Vec<Span> {
    let found = ranges_of(lows, highs, size, enclosures);
    let Some(b) = bounds else {
        return found;
    };
    found
        .into_iter()
        .map(|r| (r.0.max(b.0), r.1.max(b.1), r.2.min(b.2), r.3.min(b.3)))
        .filter(|r| r.0 <= r.2 && r.1 <= r.3)
        .collect()
}

/// Of a configuration that is its own mirror image under `keeping`, the
/// places `found` where they are their own images too; else a fill that
/// is, of two cuts or more, where one fits: the more of those of `found`
/// whose images are places too and of cuts placed a mirror image's set at
/// a time ([`paired`]), the first where they tie. Where none fits under
/// all of `keeping`, as where the axis would cut each cut of a row across
/// two shapes, a fill that is its own image under one of them, the first
/// of the mirror images about the vertical, the horizontal and both that
/// has one; and `found` only where none of them has a fill of two
/// (`_symmetric`).
#[allow(clippy::too_many_arguments)]
fn symmetric(
    found: Vec<Point>,
    within: &[Span],
    rank: &Ranking,
    others: &[Box4],
    size: i128,
    space: i128,
    grid: i128,
    keeping: &[Flip],
    array_space: i128,
    array_cuts: i128,
) -> Result<Vec<Point>, Refused> {
    let have: BTreeSet<Point> = found.iter().copied().collect();
    let mut groups = vec![keeping.to_vec()];
    if keeping.len() > 1 {
        groups.extend(keeping.iter().map(|&k| vec![k]));
    }
    for group in &groups {
        let own = |p: &Point| group.iter().all(|k| have.contains(&k.place(*p)));
        if found.iter().all(own) {
            return Ok(found);
        }
        let kept: Vec<Point> = found.iter().copied().filter(own).collect();
        let mut pairs = paired(within, others, size, space, grid, rank, group)?;
        if array_space != 0 && is_array_of(&pairs, array_cuts) {
            pairs = paired(within, others, size, array_space, grid, rank, group)?;
        }
        let best = if pairs.len() > kept.len() {
            pairs
        } else {
            kept
        };
        if best.len() >= 2 {
            return Ok(best);
        }
    }
    Ok(found)
}

/// Cuts placed in the ranges `within`, a place and its images under
/// `keeping` at a time, each set at the free place that ranks first
/// ([`Ranking`]) of those whose images are places `space` apart, or the
/// place itself: so the places are their own mirror images. The places
/// tried are the free places at the ranges' extremes, and those moved onto
/// each axis of `keeping`, where a cut can stand on it, and to the nearest
/// place a pitch from its image across it, as a pair about an axis at half
/// a grid step must stand (`_paired`).
fn paired(
    within: &[Span],
    others: &[Box4],
    size: i128,
    space: i128,
    grid: i128,
    rank: &Ranking,
    keeping: &[Flip],
) -> Result<Vec<Point>, Refused> {
    let pitch = size + space;
    // The other cuts, then those taken, as the Python's `[*others, *taken]`.
    let mut taken: Vec<Box4> = others.to_vec();
    let mut chosen = BTreeSet::new();
    let snapped = |v: i128| floor_div_wide(v, grid) * grid;
    // Where a cut's corner stands on an axis, twice its coordinate, where
    // it can, and where a pair's stand nearest it.
    let axis = |doubled: i128| -> [Option<i128>; 3] {
        let at = (floor_mod_wide(doubled - size, 2 * grid) == 0)
            .then(|| floor_div_wide(doubled - size, 2));
        let pair = snapped(floor_div_wide(doubled - size - pitch, 2));
        [at, Some(pair), Some(doubled - size - pair)]
    };
    let lines = |of: fn(&Flip) -> Option<i128>| -> BTreeSet<i128> {
        keeping
            .iter()
            .filter_map(of)
            .flat_map(axis)
            .flatten()
            .collect()
    };
    let (xs, ys) = (lines(|k| k.x), lines(|k| k.y));
    let images = |p: Point| -> Vec<Point> {
        let mut group = BTreeSet::from([p]);
        group.extend(keeping.iter().map(|k| k.place(p)));
        group.into_iter().collect()
    };
    let placeable = |p: Point, taken: &[Box4]| -> bool {
        let group = images(p);
        group.iter().all(|&q| {
            within
                .iter()
                .any(|r| r.0 <= q.0 && q.0 <= r.2 && r.1 <= q.1 && q.1 <= r.3)
                && clear_of(q, taken, size, space)
                && clear_of(
                    q,
                    &group
                        .iter()
                        .filter(|&&o| o != q)
                        .map(|&o| cut(o, size))
                        .collect::<Vec<_>>(),
                    size,
                    space,
                )
        })
    };
    loop {
        let mut tried = BTreeSet::new();
        for p in candidates(within, &taken, size, space) {
            let across: BTreeSet<i128> = xs.iter().copied().chain([p.0]).collect();
            let along: BTreeSet<i128> = ys.iter().copied().chain([p.1]).collect();
            for &x in &across {
                for &y in &along {
                    tried.insert((x, y));
                }
            }
        }
        let Some(p) = tried
            .into_iter()
            .filter(|&p| placeable(p, &taken))
            .min_by_key(|&p| (rank.rank((2 * p.0 + size, 2 * p.1 + size)), p))
        else {
            break;
        };
        if pitch <= 0 {
            return Err(Refused::Pitch { size, space });
        }
        for q in images(p) {
            chosen.insert(q);
            taken.push(cut(q, size));
        }
    }
    Ok(chosen.into_iter().collect())
}

/// A mirror image about the vertical, the horizontal or both through a
/// point, each twice its coordinate, or none, as `None`; of a rectangle,
/// of a cut's corner and of a range of corners of cuts `size` wide
/// (`_Flip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flip {
    x: Option<i128>,
    y: Option<i128>,
    size: i128,
}

impl Flip {
    fn rect(&self, r: &Box4) -> Box4 {
        let (x0, x1) = self.x.map_or((r.x0, r.x1), |x| (x - r.x1, x - r.x0));
        let (y0, y1) = self.y.map_or((r.y0, r.y1), |y| (y - r.y1, y - r.y0));
        Box4 { x0, y0, x1, y1 }
    }

    fn place(&self, p: Point) -> Point {
        (
            self.x.map_or(p.0, |x| x - p.0 - self.size),
            self.y.map_or(p.1, |y| y - p.1 - self.size),
        )
    }

    fn range(&self, r: Span) -> Span {
        let (x0, y0) = self.place((r.0, r.1));
        let (x1, y1) = self.place((r.2, r.3));
        (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    }
}

/// How a frame sees the shapes below, the shapes above and the other cuts,
/// each relative to the single cut's centre, doubled, and the bounds, none
/// where none are given: compared as the Python compares its tuples.
type Seen = (Vec<[i128; 4]>, Vec<[i128; 4]>, Vec<[i128; 4]>, Vec<i128>);

/// Of `origin`'s frame and its mirror images about its centre's vertical,
/// horizontal and both, the one that sees the least serialisation of the
/// shapes, the other cuts and `bounds`, each relative to `origin`'s
/// centre, sorted, the first of those that tie: a configuration and its
/// mirror image choose frames in which they are one configuration. And the
/// mirror images that the configuration is its own image under, which see
/// what its own frame does (`_frame`).
fn frame(
    lows: &[Box4],
    highs: &[Box4],
    others: &[Box4],
    size: i128,
    origin: &Box4,
    bounds: Option<Span>,
) -> (Flip, Vec<Flip>) {
    let (cx, cy) = (origin.x0 + origin.x1, origin.y0 + origin.y1);
    let seen = |flip: &Flip| -> Seen {
        let relative = |rects: &[Box4]| -> Vec<[i128; 4]> {
            let mut found: Vec<[i128; 4]> = rects
                .iter()
                .map(|r| {
                    let m = flip.rect(r);
                    [2 * m.x0 - cx, 2 * m.y0 - cy, 2 * m.x1 - cx, 2 * m.y1 - cy]
                })
                .collect();
            found.sort();
            found
        };
        let b = bounds.map(|b| flip.range(b));
        (
            relative(lows),
            relative(highs),
            relative(others),
            b.map_or(Vec::new(), |b| {
                vec![2 * b.0 - cx, 2 * b.1 - cy, 2 * b.2 - cx, 2 * b.3 - cy]
            }),
        )
    };
    let flip = |x, y| Flip { x, y, size };
    let flips = [
        flip(None, None),
        flip(Some(cx), None),
        flip(None, Some(cy)),
        flip(Some(cx), Some(cy)),
    ];
    let seeing: Vec<Seen> = flips.iter().map(seen).collect();
    // The first of the least, as Python's `min` and `index` find it, as
    // `min_by` does.
    let (least, _) = seeing
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.cmp(b.1))
        .expect("four frames");
    let keeping = flips[1..]
        .iter()
        .zip(&seeing[1..])
        .filter(|(_, v)| **v == seeing[0])
        .map(|(f, _)| *f)
        .collect();
    (flips[least], keeping)
}

/// [`places`] in the frame that it chose, before the choice of a fill that
/// is its own mirror image (`_placed`).
#[allow(clippy::too_many_arguments)]
fn placed(
    lows: &[Box4],
    highs: &[Box4],
    others: &[Box4],
    size: i128,
    space: i128,
    enclosures: &Enclosures,
    grid: i128,
    origin: &Box4,
    bounds: Option<Span>,
    array_space: i128,
    array_cuts: i128,
) -> Result<Vec<Point>, Refused> {
    let found = within(lows, highs, size, enclosures, bounds);
    let shapes = [lows, highs].concat();
    let rank = Ranking::new(origin, &found, size, &shapes, others);
    let mut best: Vec<Point> = Vec::new();
    let mut best_key = None;
    for &r in &found {
        let filled: Vec<Point> = centred(r, size, space, grid, origin, array_space, array_cuts)?
            .into_iter()
            .filter(|&p| clear_of(p, others, size, space))
            .collect();
        if filled.is_empty() {
            continue;
        }
        let centre = centre(&filled, size);
        let mut sorted = filled.clone();
        sorted.sort();
        // Of arrays as large, the one that ranks first, then from the
        // largest range, then the most centred in it, all of which a mirror
        // image keeps, so that it picks the image of the same range; and
        // only where all of those tie, the bottom left.
        // Exact: each span of places below 2^64, within a shape of 64-bit
        // edges, and their product as u128.
        let span = |low: i128, high: i128| (high - low + 1).unsigned_abs();
        let area = span(r.0, r.2) * span(r.1, r.3);
        let key = (
            Reverse(filled.len()),
            rank.rank(centre),
            Reverse(area),
            squared(centre, (r.0 + r.2 + size, r.1 + r.3 + size)),
            sorted,
        );
        if best_key.as_ref().is_none_or(|known| key < *known) {
            best = filled;
            best_key = Some(key);
        }
    }
    let mut out = outward(&found, others, size, space, &rank)?;
    if array_space != 0 && is_array_of(&out, array_cuts) {
        out = outward(&found, others, size, array_space, &rank)?;
    }
    if out.len() > best.len() {
        best = out;
    }
    if best.len() >= 2 {
        return Ok(best);
    }
    Ok(furthest(&found, others, size, space, origin, &rank))
}

/// How a doubled point ranks, smaller first: the squares of its distances
/// to `origin`'s centre, to the middle of the cuts that the ranges hold,
/// to the centres of the other cuts, sorted, and to the shapes' corners,
/// sorted.
type Rank = (Squared, Squared, Vec<Squared>, Vec<Squared>);

/// How a doubled point ranks, by squares of distances, smaller first: its
/// distance to `origin`'s centre, then to the middle of the cuts that the
/// ranges `found` hold, then its distances to the centres of the `others`,
/// sorted, then those to the corners of the `shapes`, sorted (`_ranking`).
/// A mirror image of the shapes, the other cuts and `origin` keeps each of
/// them, so two places tie only where they stand as far from `origin` and
/// from the ranges' middle and see one multiset of distances to the other
/// cuts and one to the shapes' corners, as two places that are each
/// other's image under a symmetry of the configuration do, about its
/// diagonal or turned a quarter; only those go by the bottom left of the
/// frame that [`places`] chose, which a mirror image chooses too.
struct Ranking {
    centre: Point,
    middle: Point,
    near: Vec<Point>,
    // Each corner once, as the Python's set of them.
    corners: Vec<Point>,
}

impl Ranking {
    fn new(origin: &Box4, found: &[Span], size: i128, shapes: &[Box4], others: &[Box4]) -> Ranking {
        let corners: BTreeSet<Point> = shapes
            .iter()
            .flat_map(|r| {
                [r.x0, r.x1]
                    .into_iter()
                    .flat_map(move |x| [r.y0, r.y1].map(|y| (2 * x, 2 * y)))
            })
            .collect();
        Ranking {
            centre: (origin.x0 + origin.x1, origin.y0 + origin.y1),
            middle: middle(found, size),
            near: others.iter().map(|o| (o.x0 + o.x1, o.y0 + o.y1)).collect(),
            corners: corners.into_iter().collect(),
        }
    }

    fn rank(&self, point: Point) -> Rank {
        let sorted = |points: &[Point]| -> Vec<Squared> {
            let mut found: Vec<Squared> = points.iter().map(|&o| squared(point, o)).collect();
            found.sort();
            found
        };
        (
            squared(point, self.centre),
            squared(point, self.middle),
            sorted(&self.near),
            sorted(&self.corners),
        )
    }
}

/// Twice the centre of the cuts `size` wide at `places`, in nm, so that it
/// is a whole number (`_centre`).
fn centre(places: &[Point], size: i128) -> Point {
    let (x0, x1) = bounds_of(places.iter().map(|p| p.0));
    let (y0, y1) = bounds_of(places.iter().map(|p| p.1));
    (x0 + x1 + size, y0 + y1 + size)
}

/// The square of a distance, exact as the Python's int is: its high and its
/// low 128 bits, which order as it does. The points' coordinates, doubled
/// and in a mirror image's frame, pass 64 bits, and their squares 128.
pub type Squared = (u128, u128);

/// `a` times `b`, its high and its low 128 bits.
fn product(a: u128, b: u128) -> Squared {
    const LOW: u128 = u64::MAX as u128;
    let (a1, a0, b1, b0) = (a >> 64, a & LOW, b >> 64, b & LOW);
    let (low, middle, high) = (a0 * b0, (a0 * b1, a1 * b0), a1 * b1);
    let (across, first) = middle.0.overflowing_add(middle.1);
    let (across, second) = across.overflowing_add(low >> 64);
    let carried = (u128::from(first) + u128::from(second)) << 64;
    (
        high + (across >> 64) + carried,
        (across << 64) | (low & LOW),
    )
}

/// The square of the distance between two points (`_squared`).
pub fn squared(a: Point, b: Point) -> Squared {
    let (dx, dy) = ((a.0 - b.0).unsigned_abs(), (a.1 - b.1).unsigned_abs());
    let ((x1, x0), (y1, y0)) = (product(dx, dx), product(dy, dy));
    let (low, carry) = x0.overflowing_add(y0);
    (x1 + y1 + u128::from(carry), low)
}

/// Twice the middle of the cuts `size` wide that the ranges `found` hold,
/// in nm, (0, 0) for none (`_middle`).
fn middle(found: &[Span], size: i128) -> Point {
    if found.is_empty() {
        return (0, 0);
    }
    let low = |v: fn(&Span) -> i128| found.iter().map(v).min().expect("a range");
    let high = |v: fn(&Span) -> i128| found.iter().map(v).max().expect("a range");
    (
        low(|r| r.0) + high(|r| r.2) + size,
        low(|r| r.1) + high(|r| r.3) + size,
    )
}

/// The places of the largest array of cuts `size` wide whose corners are
/// in `r`, centred in it, on the `grid`: where its slack is an odd number
/// of grid steps, half a step towards `origin`'s centre, or towards the
/// bottom left where `origin` is at the range's centre (`_centred`). By
/// rows, from the bottom, each from the left.
fn centred(
    r: Span,
    size: i128,
    space: i128,
    grid: i128,
    origin: &Box4,
    array_space: i128,
    array_cuts: i128,
) -> Result<Vec<Point>, Refused> {
    let (x0, y0, x1, y1) = r;
    let mut pitch = size + space;
    let counts = |pitch: i128| {
        (
            floor_div_wide(x1 - x0, pitch) + 1,
            floor_div_wide(y1 - y0, pitch) + 1,
        )
    };
    if pitch == 0 {
        return Err(Refused::Pitch { size, space });
    }
    let (mut columns, mut rows) = counts(pitch);
    if array_space != 0 && columns.min(rows) >= array_cuts {
        pitch = size + array_space;
        if pitch == 0 {
            return Err(Refused::Pitch {
                size,
                space: array_space,
            });
        }
        (columns, rows) = counts(pitch);
    }
    let start = |low: i128, high: i128, count: i128, towards: i128| -> i128 {
        let steps = floor_div_wide(high - low - (count - 1) * pitch, grid);
        let mut half = floor_div_wide(steps, 2);
        // Up where `towards`, doubled, is past the range's centre, doubled.
        if floor_mod_wide(steps, 2) != 0 && towards > low + high + size {
            half += 1;
        }
        low + half * grid
    };
    let left = start(x0, x1, columns, origin.x0 + origin.x1);
    let bottom = start(y0, y1, rows, origin.y0 + origin.y1);
    Ok((0..rows)
        .flat_map(|j| (0..columns).map(move |i| (left + i * pitch, bottom + j * pitch)))
        .collect())
}

/// The free places at the extremes of the ranges `found`, each once, in
/// order (`_candidates`).
fn candidates(found: &[Span], cuts: &[Box4], size: i128, space: i128) -> Vec<Point> {
    let places: BTreeSet<Point> = found
        .iter()
        .flat_map(|&r| free_of(r, cuts, size, space))
        .collect();
    places.into_iter().collect()
}

/// Cuts placed one at a time in the ranges `found`, from the single cut
/// outward: each at the free place that ranks first ([`Ranking`]), the
/// nearest the single cut, then the bottom left (`_outward`).
fn outward(
    found: &[Span],
    others: &[Box4],
    size: i128,
    space: i128,
    rank: &Ranking,
) -> Result<Vec<Point>, Refused> {
    // The other cuts, then those taken, as the Python's `[*others, *taken]`.
    let mut taken: Vec<Box4> = others.to_vec();
    let mut chosen = Vec::new();
    let mut left = candidates(found, others, size, space);
    if !left.is_empty() && size + space <= 0 {
        return Err(Refused::Pitch { size, space });
    }
    while let Some(&p) = left
        .iter()
        .min_by_key(|&&p| (rank.rank((2 * p.0 + size, 2 * p.1 + size)), p))
    {
        chosen.push(p);
        taken.push(cut(p, size));
        left = candidates(found, &taken, size, space);
    }
    Ok(chosen)
}

/// The two free places of the ranges `found` furthest apart along x, a
/// pitch or more, else along y; of several at one extreme, the one nearest
/// `origin` across, then the one that ranks first ([`Ranking`]), then the
/// bottom left. None where no two are a pitch apart (`_furthest`).
fn furthest(
    found: &[Span],
    others: &[Box4],
    size: i128,
    space: i128,
    origin: &Box4,
    rank: &Ranking,
) -> Vec<Point> {
    let candidates = candidates(found, others, size, space);
    if candidates.is_empty() {
        return Vec::new();
    }
    let pitch = size + space;
    // Each axis, a place's coordinate along it and across it, and
    // `origin`'s across it.
    let axes: [(Coordinate, Coordinate, i128); 2] =
        [(|p| p.0, |p| p.1, origin.y0), (|p| p.1, |p| p.0, origin.x0)];
    for (along, across, at) in axes {
        let (low, high) = bounds_of(candidates.iter().map(along));
        if high - low < pitch {
            continue;
        }
        let nearest = |value: i128| -> Point {
            *candidates
                .iter()
                .filter(|p| along(p) == value)
                .min_by_key(|&&p| {
                    (
                        (across(&p) - at).abs(),
                        rank.rank((2 * p.0 + size, 2 * p.1 + size)),
                        p,
                    )
                })
                .expect("a place at the extreme")
        };
        return vec![nearest(low), nearest(high)];
    }
    Vec::new()
}

/// The least and the greatest of `values`, which aren't none.
fn bounds_of(values: impl Iterator<Item = i128>) -> (i128, i128) {
    values
        .fold(None, |found: Option<(i128, i128)>, v| {
            Some(found.map_or((v, v), |(low, high)| (low.min(v), high.max(v))))
        })
        .expect("a value")
}

/// The cut `size` wide at `place`, which panics where `size` isn't
/// positive, in the words that the Python's `Rect` raises: its edges in um,
/// each as Python's ":g" writes its true quotient, which past 64 bits, where
/// no layout reaches, is the float's of the float's.
fn cut(place: Point, size: i128) -> Box4 {
    let (x, y) = place;
    if size <= 0 {
        let um = |nm: i128| match i64::try_from(nm) {
            Ok(nm) => format_g(true_divide(nm, 1000)),
            Err(_) => format_g(nm as f64 / 1000.0),
        };
        panic!(
            "empty rectangle ({}, {})-({}, {}) um",
            um(x),
            um(y),
            um(x + size),
            um(y + size)
        );
    }
    Box4 {
        x0: x,
        y0: y,
        x1: x + size,
        y1: y + size,
    }
}

#[cfg(test)]
#[path = "cut_room_tests.rs"]
mod tests;
