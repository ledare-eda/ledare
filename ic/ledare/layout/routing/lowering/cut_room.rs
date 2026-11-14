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
//! be negative. Lengths are i64, which the crate's overflow checks make
//! panic rather than wrap where Python's int would go on, and the squares
//! of distances that rank places, and a range's area, i128.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fmt;

use exact::{floor_div, floor_mod};
use geometry::Rect;

/// A closed range of places, (x0, y0, x1, y1), in nm.
pub type Range = (i64, i64, i64, i64);

/// A place: a cut's bottom left corner, (x, y), in nm.
pub type Place = (i64, i64);

/// One of a place's coordinates, x or y.
type Coordinate = fn(&Place) -> i64;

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
/// the grid, or the cut's size or its bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffGrid {
    Shape { rect: Rect, grid: i64 },
    Cut { grid: i64 },
}

impl fmt::Display for OffGrid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OffGrid::Shape { rect, grid } => write!(f, "{rect} is off the {grid} nm grid"),
            OffGrid::Cut { grid } => {
                write!(f, "the cut or its bounds are off the {grid} nm grid")
            }
        }
    }
}

impl std::error::Error for OffGrid {}

/// Where the bottom left corner of a cut `size` wide may be within `r`, by
/// `enclosure`, its sides and its ends, either way round: a range for each
/// way, in order, one where both are the same.
pub fn corners(r: &Rect, enclosure: (i64, i64), size: i64) -> Vec<Range> {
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
    let mut found = BTreeSet::new();
    for low in lows {
        for high in highs {
            if !low.overlaps(high) {
                continue;
            }
            for a in corners(low, enclosures.below, size) {
                for b in corners(high, enclosures.above, size) {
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
    let (x0, y0, x1, y1) = places;
    let near: Vec<Rect> = cuts
        .iter()
        .filter(|c| {
            c.x1 + space > x0
                && c.x0 - space - size < x1
                && c.y1 + space > y0
                && c.y0 - space - size < y1
        })
        .copied()
        .collect();
    let ends = |low: i64, high: i64, edges: &dyn Fn(&Rect) -> (i64, i64)| -> Vec<i64> {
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
            if clear((x, y), &near, size, space) {
                found.push((x, y));
            }
        }
    }
    found
}

/// Whether a cut `size` wide at `place` is `space` from each of `cuts`,
/// along x or along y.
pub fn clear(place: Place, cuts: &[Rect], size: i64, space: i64) -> bool {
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
    let found: Vec<Place> = ranges(lows, highs, size, enclosures)
        .into_iter()
        .flat_map(|r| free(r, others, size, space))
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
/// else [`OffGrid`]. `origin` is the single cut that they replace. Two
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
) -> Result<Vec<Place>, OffGrid> {
    let off = |v: i64| floor_mod(v, grid) != 0;
    for r in lows.iter().chain(highs).chain(others).chain([origin]) {
        if [r.x0, r.y0, r.x1, r.y1].into_iter().any(off) {
            return Err(OffGrid::Shape { rect: *r, grid });
        }
    }
    if off(size) || bounds.is_some_and(|b| [b.0, b.1, b.2, b.3].into_iter().any(off)) {
        return Err(OffGrid::Cut { grid });
    }
    let (flip, keeping) = frame(lows, highs, others, size, origin, bounds);
    let flipped = |rects: &[Rect]| -> Vec<Rect> { rects.iter().map(|r| flip.rect(r)).collect() };
    let (frame_lows, frame_highs, frame_others) = (flipped(lows), flipped(highs), flipped(others));
    let frame_bounds = bounds.map(|b| flip.range(b));
    let mut found = placed(
        &frame_lows,
        &frame_highs,
        &frame_others,
        size,
        space,
        enclosures,
        grid,
        origin,
        frame_bounds,
        array_space,
        array_cuts,
    );
    if !keeping.is_empty() {
        let ranges = within(&frame_lows, &frame_highs, size, enclosures, frame_bounds);
        let shapes = [frame_lows.as_slice(), frame_highs.as_slice()].concat();
        let rank = Ranking::new(origin, &ranges, size, &shapes, &frame_others);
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
        );
    }
    let mut mapped: Vec<Place> = found.into_iter().map(|p| flip.place(p)).collect();
    mapped.sort();
    Ok(mapped)
}

/// Whether `places` stand in at least `cuts` columns and `cuts` rows. Only
/// the places count: another cut near enough to join their array, which
/// GF180MCU's V*.2b counts too, doesn't: DRC holds that, and no layout
/// reaches it, as a contact's via fills one row along its head.
pub fn is_array(places: &[Place], cuts: i64) -> bool {
    let count = |v: Coordinate| places.iter().map(v).collect::<BTreeSet<_>>().len();
    usize::try_from(cuts)
        .is_ok_and(|cuts| cuts > 0 && count(|p| p.0) >= cuts && count(|p| p.1) >= cuts)
}

/// The ranges of places within `lows` and `highs`, cut to `bounds`
/// (`_within`).
fn within(
    lows: &[Rect],
    highs: &[Rect],
    size: i64,
    enclosures: &Enclosures,
    bounds: Option<Range>,
) -> Vec<Range> {
    let found = ranges(lows, highs, size, enclosures);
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
    found: Vec<Place>,
    within: &[Range],
    rank: &Ranking,
    others: &[Rect],
    size: i64,
    space: i64,
    grid: i64,
    keeping: &[Flip],
    array_space: i64,
    array_cuts: i64,
) -> Vec<Place> {
    let have: BTreeSet<Place> = found.iter().copied().collect();
    let mut groups = vec![keeping.to_vec()];
    if keeping.len() > 1 {
        groups.extend(keeping.iter().map(|&k| vec![k]));
    }
    for group in &groups {
        let own = |p: &Place| group.iter().all(|k| have.contains(&k.place(*p)));
        if found.iter().all(own) {
            return found;
        }
        let kept: Vec<Place> = found.iter().copied().filter(own).collect();
        let mut pairs = paired(within, others, size, space, grid, rank, group);
        if array_space != 0 && is_array(&pairs, array_cuts) {
            pairs = paired(within, others, size, array_space, grid, rank, group);
        }
        let best = if pairs.len() > kept.len() {
            pairs
        } else {
            kept
        };
        if best.len() >= 2 {
            return best;
        }
    }
    found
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
    within: &[Range],
    others: &[Rect],
    size: i64,
    space: i64,
    grid: i64,
    rank: &Ranking,
    keeping: &[Flip],
) -> Vec<Place> {
    let pitch = size + space;
    // The other cuts, then those taken, as the Python's `[*others, *taken]`.
    let mut taken: Vec<Rect> = others.to_vec();
    let mut chosen = BTreeSet::new();
    let snapped = |v: i64| floor_div(v, grid) * grid;
    // Where a cut's corner stands on an axis, twice its coordinate, where
    // it can, and where a pair's stand nearest it.
    let axis = |doubled: i64| -> [Option<i64>; 3] {
        let at = (floor_mod(doubled - size, 2 * grid) == 0).then(|| floor_div(doubled - size, 2));
        let pair = snapped(floor_div(doubled - size - pitch, 2));
        [at, Some(pair), Some(doubled - size - pair)]
    };
    let lines = |of: fn(&Flip) -> Option<i64>| -> BTreeSet<i64> {
        keeping
            .iter()
            .filter_map(of)
            .flat_map(axis)
            .flatten()
            .collect()
    };
    let (xs, ys) = (lines(|k| k.x), lines(|k| k.y));
    let images = |p: Place| -> Vec<Place> {
        let mut group = BTreeSet::from([p]);
        group.extend(keeping.iter().map(|k| k.place(p)));
        group.into_iter().collect()
    };
    let placeable = |p: Place, taken: &[Rect]| -> bool {
        let group = images(p);
        group.iter().all(|&q| {
            within
                .iter()
                .any(|r| r.0 <= q.0 && q.0 <= r.2 && r.1 <= q.1 && q.1 <= r.3)
                && clear(q, taken, size, space)
                && clear(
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
            let across: BTreeSet<i64> = xs.iter().copied().chain([p.0]).collect();
            let along: BTreeSet<i64> = ys.iter().copied().chain([p.1]).collect();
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
        for q in images(p) {
            chosen.insert(q);
            taken.push(cut(q, size));
        }
    }
    chosen.into_iter().collect()
}

/// A mirror image about the vertical, the horizontal or both through a
/// point, each twice its coordinate, or none, as `None`; of a rectangle,
/// of a cut's corner and of a range of corners of cuts `size` wide
/// (`_Flip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flip {
    x: Option<i64>,
    y: Option<i64>,
    size: i64,
}

impl Flip {
    fn rect(&self, r: &Rect) -> Rect {
        let (x0, x1) = self.x.map_or((r.x0, r.x1), |x| (x - r.x1, x - r.x0));
        let (y0, y1) = self.y.map_or((r.y0, r.y1), |y| (y - r.y1, y - r.y0));
        Rect::new(x0, y0, x1, y1)
    }

    fn place(&self, p: Place) -> Place {
        (
            self.x.map_or(p.0, |x| x - p.0 - self.size),
            self.y.map_or(p.1, |y| y - p.1 - self.size),
        )
    }

    fn range(&self, r: Range) -> Range {
        let (x0, y0) = self.place((r.0, r.1));
        let (x1, y1) = self.place((r.2, r.3));
        (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    }
}

/// How a frame sees the shapes below, the shapes above and the other cuts,
/// each relative to the single cut's centre, doubled, and the bounds, none
/// where none are given: compared as the Python compares its tuples.
type Seen = (Vec<[i64; 4]>, Vec<[i64; 4]>, Vec<[i64; 4]>, Vec<i64>);

/// Of `origin`'s frame and its mirror images about its centre's vertical,
/// horizontal and both, the one that sees the least serialisation of the
/// shapes, the other cuts and `bounds`, each relative to `origin`'s
/// centre, sorted, the first of those that tie: a configuration and its
/// mirror image choose frames in which they are one configuration. And the
/// mirror images that the configuration is its own image under, which see
/// what its own frame does (`_frame`).
fn frame(
    lows: &[Rect],
    highs: &[Rect],
    others: &[Rect],
    size: i64,
    origin: &Rect,
    bounds: Option<Range>,
) -> (Flip, Vec<Flip>) {
    let (cx, cy) = (origin.x0 + origin.x1, origin.y0 + origin.y1);
    let seen = |flip: &Flip| -> Seen {
        let relative = |rects: &[Rect]| -> Vec<[i64; 4]> {
            let mut found: Vec<[i64; 4]> = rects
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
) -> Vec<Place> {
    let found = within(lows, highs, size, enclosures, bounds);
    let shapes = [lows, highs].concat();
    let rank = Ranking::new(origin, &found, size, &shapes, others);
    let mut best: Vec<Place> = Vec::new();
    let mut best_key = None;
    for &r in &found {
        let filled: Vec<Place> = centred(r, size, space, grid, origin, array_space, array_cuts)
            .into_iter()
            .filter(|&p| clear(p, others, size, space))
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
        let area = i128::from(r.2 - r.0 + 1) * i128::from(r.3 - r.1 + 1);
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
    let mut out = outward(&found, others, size, space, &rank);
    if array_space != 0 && is_array(&out, array_cuts) {
        out = outward(&found, others, size, array_space, &rank);
    }
    if out.len() > best.len() {
        best = out;
    }
    if best.len() >= 2 {
        return best;
    }
    furthest(&found, others, size, space, origin, &rank)
}

/// How a doubled point ranks, smaller first: the squares of its distances
/// to `origin`'s centre, to the middle of the cuts that the ranges hold,
/// to the centres of the other cuts, sorted, and to the shapes' corners,
/// sorted.
type Rank = (i128, i128, Vec<i128>, Vec<i128>);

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
    centre: (i64, i64),
    middle: (i64, i64),
    near: Vec<(i64, i64)>,
    // Each corner once, as the Python's set of them.
    corners: Vec<(i64, i64)>,
}

impl Ranking {
    fn new(origin: &Rect, found: &[Range], size: i64, shapes: &[Rect], others: &[Rect]) -> Ranking {
        let corners: BTreeSet<(i64, i64)> = shapes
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

    fn rank(&self, point: (i64, i64)) -> Rank {
        let sorted = |points: &[(i64, i64)]| -> Vec<i128> {
            let mut found: Vec<i128> = points.iter().map(|&o| squared(point, o)).collect();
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
fn centre(places: &[Place], size: i64) -> (i64, i64) {
    let (x0, x1) = bounds_of(places.iter().map(|p| p.0));
    let (y0, y1) = bounds_of(places.iter().map(|p| p.1));
    (x0 + x1 + size, y0 + y1 + size)
}

/// The square of the distance between two points (`_squared`).
fn squared(a: (i64, i64), b: (i64, i64)) -> i128 {
    let dx = i128::from(a.0) - i128::from(b.0);
    let dy = i128::from(a.1) - i128::from(b.1);
    dx * dx + dy * dy
}

/// Twice the middle of the cuts `size` wide that the ranges `found` hold,
/// in nm, (0, 0) for none (`_middle`).
fn middle(found: &[Range], size: i64) -> (i64, i64) {
    if found.is_empty() {
        return (0, 0);
    }
    let low = |v: fn(&Range) -> i64| found.iter().map(v).min().expect("a range");
    let high = |v: fn(&Range) -> i64| found.iter().map(v).max().expect("a range");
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
    r: Range,
    size: i64,
    space: i64,
    grid: i64,
    origin: &Rect,
    array_space: i64,
    array_cuts: i64,
) -> Vec<Place> {
    let (x0, y0, x1, y1) = r;
    let mut pitch = size + space;
    let counts = |pitch: i64| (floor_div(x1 - x0, pitch) + 1, floor_div(y1 - y0, pitch) + 1);
    let (mut columns, mut rows) = counts(pitch);
    if array_space != 0 && columns.min(rows) >= array_cuts {
        pitch = size + array_space;
        (columns, rows) = counts(pitch);
    }
    let start = |low: i64, high: i64, count: i64, towards: i64| -> i64 {
        let steps = floor_div(high - low - (count - 1) * pitch, grid);
        let mut half = floor_div(steps, 2);
        // Up where `towards`, doubled, is past the range's centre, doubled.
        if floor_mod(steps, 2) != 0 && towards > low + high + size {
            half += 1;
        }
        low + half * grid
    };
    let left = start(x0, x1, columns, origin.x0 + origin.x1);
    let bottom = start(y0, y1, rows, origin.y0 + origin.y1);
    (0..rows)
        .flat_map(|j| (0..columns).map(move |i| (left + i * pitch, bottom + j * pitch)))
        .collect()
}

/// The free places at the extremes of the ranges `found`, each once, in
/// order (`_candidates`).
fn candidates(found: &[Range], cuts: &[Rect], size: i64, space: i64) -> Vec<Place> {
    let places: BTreeSet<Place> = found
        .iter()
        .flat_map(|&r| free(r, cuts, size, space))
        .collect();
    places.into_iter().collect()
}

/// Cuts placed one at a time in the ranges `found`, from the single cut
/// outward: each at the free place that ranks first ([`Ranking`]), the
/// nearest the single cut, then the bottom left (`_outward`).
fn outward(found: &[Range], others: &[Rect], size: i64, space: i64, rank: &Ranking) -> Vec<Place> {
    // The other cuts, then those taken, as the Python's `[*others, *taken]`.
    let mut taken: Vec<Rect> = others.to_vec();
    let mut chosen = Vec::new();
    let mut left = candidates(found, others, size, space);
    while let Some(&p) = left
        .iter()
        .min_by_key(|&&p| (rank.rank((2 * p.0 + size, 2 * p.1 + size)), p))
    {
        chosen.push(p);
        taken.push(cut(p, size));
        left = candidates(found, &taken, size, space);
    }
    chosen
}

/// The two free places of the ranges `found` furthest apart along x, a
/// pitch or more, else along y; of several at one extreme, the one nearest
/// `origin` across, then the one that ranks first ([`Ranking`]), then the
/// bottom left. None where no two are a pitch apart (`_furthest`).
fn furthest(
    found: &[Range],
    others: &[Rect],
    size: i64,
    space: i64,
    origin: &Rect,
    rank: &Ranking,
) -> Vec<Place> {
    let candidates = candidates(found, others, size, space);
    if candidates.is_empty() {
        return Vec::new();
    }
    let pitch = size + space;
    // Each axis, a place's coordinate along it and across it, and
    // `origin`'s across it.
    let axes: [(Coordinate, Coordinate, i64); 2] =
        [(|p| p.0, |p| p.1, origin.y0), (|p| p.1, |p| p.0, origin.x0)];
    for (along, across, at) in axes {
        let (low, high) = bounds_of(candidates.iter().map(along));
        if high - low < pitch {
            continue;
        }
        let nearest = |value: i64| -> Place {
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
fn bounds_of(values: impl Iterator<Item = i64>) -> (i64, i64) {
    values
        .fold(None, |found: Option<(i64, i64)>, v| {
            Some(found.map_or((v, v), |(low, high)| (low.min(v), high.max(v))))
        })
        .expect("a value")
}

/// The cut `size` wide at `place`, which panics where `size` isn't
/// positive, in the words that the Python's `Rect` raises.
fn cut(place: Place, size: i64) -> Rect {
    let (x, y) = place;
    Rect::checked(x, y, x + size, y + size).unwrap_or_else(|empty| panic!("{empty}"))
}

#[cfg(test)]
#[path = "cut_room_tests.rs"]
mod tests;
