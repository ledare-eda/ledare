// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The latch-up tap distance of taps.py, in Rust (proposals/done/rows_in_rust.md,
//! step 8), which taps.py calls through ledare.layout._core: a cell's
//! shapes read as a drawing (`read`), each diffusion's furthest point from
//! the contacts of its region's taps, around n-wells (`Distances::furthest`,
//! `Distances::at`), the greatest sum of a point's distances to two tap
//! rows' (`widest_sum`), the space to an n-well that a PDK's rules step by
//! (`Distances::well_space`) and what the rules allow at it (`limit`).
//! taps.py's docstring says what each reads and why; this says how it is
//! computed, which is as taps.py computed it in NumPy, to the bit.
//!
//! Its arithmetic is in floats, of IEEE's operations that round correctly
//! (+, -, *, / and the square root), each in the order that NumPy's
//! expressions wrote them, element by element (decisions/rows.md, "The
//! placement computes as another language can, ..."): a length is the
//! square root of the sum of the squares (`length`), never a hypot; no sum
//! of many floats, but reductions by min and max, which are exact in any
//! order, and the first of equals where NumPy's argmax took it; a selection
//! orders its ties by index, a stable sort; and Dijkstra's queue pops by
//! distance, then index, as heapq's tuples compare. No operation makes a
//! NaN, nor a negative zero from the drawing's coordinates, so a min or a
//! max is the same whichever of equals it returns. rustc contracts no `a *
//! b + c` into a fused multiply-add, and nothing here asks it to.
//!
//! The drawing's coordinates are ints, which NumPy turned into floats
//! (`Rect::floats`), rounding to the nearest, ties to even, as Python's
//! `float()` does too; and Python compared an int with a float exactly,
//! which a float comparison here equals for every coordinate within 2^53
//! nm of the origin, where each int is a float. What it computes of one
//! rectangle is a method of geometry's `Rect`, which mirrored_test.py
//! holds to Python's arithmetic: its middle and its diagonal as Python's
//! ints and floats gave them (`Rect::middle`, `Rect::diagonal`), and
//! whether a well holds a diffusion's middle, compared doubled, in
//! integers, as geometry's `encloses` compares them, the same answer for
//! every edge within 2^52 nm of the origin (`Rect::holds_middle`).
//!
//! Its speed is a search's: a point's distance is the least of its
//! targets', of which those that can't be less than the least found are
//! never tested for a well in the way, which changes no answer, as a min
//! is exact; and Dijkstra's steps between bend points are found as each is
//! settled.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fmt;
use std::sync::OnceLock;

use geometry::{Empty, Rect};
use tech::{TapError, Tech};

/// How far, at most, the furthest point's distance is below what `furthest`
/// gives, in nm: a grid step of both PDKs (taps.py's `TOLERANCE_NM`). Each
/// `Furthest` carries it, as its `tolerance`.
pub const TOLERANCE_NM: f64 = 5.0;

/// The fraction of a segment by which it must pass through a well, not
/// along its edge or past its corner, to be blocked by it: a float's
/// rounding, for a segment through a corner exactly.
const GRAZING: f64 = 1e-9;

/// The most points that one batch of the search evaluates against the
/// targets near them, which keeps the batch, ordered along x, near few
/// targets.
const BATCH: usize = 256;

/// How many targets of each of two fields, the nearest a cell's corners,
/// `paired` pairs: any pair bounds a cell's sum, and the nearest bound it
/// best, so a few cost little and lose little.
const PAIRED: usize = 3;

/// The length of the vector (dx, dy): the square root of dx * dx + dy * dy,
/// each operation rounded once, in that order.
pub fn length(dx: f64, dy: f64) -> f64 {
    (dx * dx + dy * dy).sqrt()
}

/// The layers of a cell that the tap distance reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Nwell,
    Nplus,
    Pplus,
    Tap,
    Contact,
    Diff,
}

impl Layer {
    /// The layer of a shape of layer `name`, None for one that it doesn't
    /// read.
    pub fn of(name: &str) -> Option<Layer> {
        match name {
            "nwell" => Some(Layer::Nwell),
            "nplus" => Some(Layer::Nplus),
            "pplus" => Some(Layer::Pplus),
            "tap" => Some(Layer::Tap),
            "contact" => Some(Layer::Contact),
            "diff" => Some(Layer::Diff),
            _ => None,
        }
    }
}

/// What `read` takes of a cell's shapes, by their indices: its n-wells, the
/// contacts on its taps and its n-type diffusion outside n-wells, each in
/// the shapes' order, the diffusion's `diff` before its `tap`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub wells: Vec<usize>,
    pub contacts: Vec<usize>,
    pub ncomp: Vec<usize>,
}

/// A cell's shapes, flat, read as taps.py's `Drawing.of` reads them:
/// `nwell`; `contact` on a tap, `tap` under `pplus` and in no `nwell`, a
/// substrate tap, or under `nplus` and in an `nwell`, a well tap; and
/// `diff` and `tap` under `nplus` and in no `nwell`.
pub fn read(shapes: &[(Layer, Rect)]) -> Read {
    let on = |layer: Layer| -> Vec<usize> {
        (0..shapes.len())
            .filter(|&i| shapes[i].0 == layer)
            .collect()
    };
    let under = |rect: &Rect, layer: &[usize]| layer.iter().any(|&i| rect.overlaps(&shapes[i].1));
    let (wells, n_type, p_type) = (on(Layer::Nwell), on(Layer::Nplus), on(Layer::Pplus));
    let (tap, diff) = (on(Layer::Tap), on(Layer::Diff));
    let taps: Vec<usize> = tap
        .iter()
        .copied()
        .filter(|&i| {
            let t = &shapes[i].1;
            (under(t, &p_type) && !under(t, &wells)) || (under(t, &n_type) && under(t, &wells))
        })
        .collect();
    let contacts = on(Layer::Contact)
        .into_iter()
        .filter(|&i| under(&shapes[i].1, &taps))
        .collect();
    let ncomp = diff
        .iter()
        .chain(&tap)
        .copied()
        .filter(|&i| {
            let r = &shapes[i].1;
            under(r, &n_type) && !under(r, &wells)
        })
        .collect();
    Read {
        wells,
        contacts,
        ncomp,
    }
}

/// What the tap distance reads of a cell, in nm: its n-wells, the contacts
/// on its taps and its n-type diffusion outside n-wells (taps.py's
/// `Drawing`), each in the order that `read` finds it.
///
/// Mirrored: `ledare.layout.rows.taps.taps.Drawing`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawing {
    pub wells: Vec<Rect>,
    pub contacts: Vec<Rect>,
    pub ncomp: Vec<Rect>,
}

/// How far the furthest point of a diffusion can be from the contacts of
/// the taps of its region, around n-wells, in nm, and the furthest found,
/// (x, y) (taps.py's `Furthest`): infinite where no tap of its region
/// reaches it. `tolerance` is how far, at most, the furthest point's
/// distance is below `distance`, and so how far a measure of the same
/// diffusion again, its taps moved, may exceed its furthest point's
/// distance then (`TOLERANCE_NM`, as the search gives it): a slack derived
/// from `distance` leaves it out of the limit, as rows/taps.rs's `holds`
/// does (decisions/rows.md, "As a lowering spreads the rows, ...").
///
/// Mirrored: `ledare.layout.rows.taps.taps.Furthest`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Furthest {
    pub distance: f64,
    pub x: f64,
    pub y: f64,
    pub tolerance: f64,
}

/// `widest_sum` of two drawings whose wells differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtherWells;

impl fmt::Display for OtherWells {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("two drawings of other wells")
    }
}

/// The tap distance of each diffusion of a drawing (taps.py's
/// `Distances`): its wells, the contacts on its taps and its n-type
/// diffusion outside wells, with each region's paths found when a
/// diffusion in it is first measured, and each piece of diffusion's space
/// to an n-well when one is first asked.
pub struct Distances {
    drawing: Drawing,
    /// The wells that touch, by their indices (`geometry::regions`).
    groups: Vec<Vec<usize>>,
    /// Each well's group.
    group: Vec<usize>,
    /// The substrate's field, then each group's.
    fields: Vec<OnceLock<Field>>,
    /// Each piece of `ncomp`'s least space to an n-well.
    spaces: OnceLock<Vec<f64>>,
}

impl Distances {
    pub fn new(drawing: Drawing) -> Distances {
        let groups = geometry::regions(&drawing.wells);
        let mut group = vec![0; drawing.wells.len()];
        for (g, members) in groups.iter().enumerate() {
            for &i in members {
                group[i] = g;
            }
        }
        let fields = (0..=groups.len()).map(|_| OnceLock::new()).collect();
        Distances {
            drawing,
            groups,
            group,
            fields,
            spaces: OnceLock::new(),
        }
    }

    /// The group of the wells that `rect`'s middle is in, by the first well
    /// that holds it, edges included (`Rect::holds_middle`); None for the
    /// substrate.
    fn group_of(&self, rect: &Rect) -> Option<usize> {
        self.drawing
            .wells
            .iter()
            .position(|w| w.holds_middle(rect))
            .map(|i| self.group[i])
    }

    /// The region that `rect`'s middle is in: an n-well's, the n-wells that
    /// touch it among them, by their first shape's index, or None for the
    /// substrate.
    pub fn region(&self, rect: &Rect) -> Option<usize> {
        self.group_of(rect).map(|g| self.groups[g][0])
    }

    /// The paths of a region, by its group, to its taps' contacts, found
    /// once.
    fn field(&self, group: Option<usize>) -> &Field {
        let slot = group.map_or(0, |g| g + 1);
        self.fields[slot].get_or_init(|| {
            let space = match group {
                None => Space::Substrate(Substrate::new(&self.drawing.wells)),
                Some(g) => Space::Well(Well::new(
                    self.groups[g]
                        .iter()
                        .map(|&i| self.drawing.wells[i])
                        .collect(),
                )),
            };
            let contacts: Vec<Rect> = self
                .drawing
                .contacts
                .iter()
                .filter(|c| self.group_of(c) == group)
                .copied()
                .collect();
            Field::new(space, &contacts)
        })
    }

    /// How far the furthest point of `diffusion` can be from the contacts
    /// of the taps of its region, around n-wells, and where it is, within
    /// `TOLERANCE_NM`.
    pub fn furthest(&self, diffusion: &Rect) -> Furthest {
        search(&[self.field(self.group_of(diffusion))], diffusion)
    }

    /// How far each point (px, py) of `diffusion` is from the contacts of
    /// the taps of its region, around n-wells, exactly: infinite where none
    /// reaches it. `px` and `py` are as long. No placement reads it: it is
    /// the brute force that the crates' tests hold the searches to, this
    /// crate's and the rows'.
    pub fn at(&self, diffusion: &Rect, px: &[f64], py: &[f64]) -> Vec<f64> {
        Targets::every(self.field(self.group_of(diffusion))).evaluate(px, py)
    }

    /// Each piece of n-type diffusion outside n-wells' least space to an
    /// n-well, as `Rect::distance` gives it, found once. A space past
    /// 2^64 nm, which no `Rect` of 64 bits reaches but corner to corner,
    /// panics.
    fn spaces(&self) -> &[f64] {
        self.spaces.get_or_init(|| {
            let drawing = &self.drawing;
            drawing
                .ncomp
                .iter()
                .map(|n| {
                    drawing
                        .wells
                        .iter()
                        .map(|w| n.distance(w).expect("a space past 2^64 nm"))
                        .fold(f64::INFINITY, f64::min)
                })
                .collect()
        })
    }

    /// The least space from an n-well to n-type diffusion outside n-wells
    /// within `within` nm of `diffusion` either way, in nm, each piece
    /// whole; infinite where there is none. The window is `diffusion`
    /// grown by `within` (`Rect::grown`), which is refused, as Python's
    /// `Rect` refuses it, where that leaves it empty.
    pub fn well_space(&self, diffusion: &Rect, within: i64) -> Result<f64, Empty> {
        let window = diffusion.grown(within, within)?;
        Ok(self
            .drawing
            .ncomp
            .iter()
            .zip(self.spaces())
            .filter(|(n, _)| n.meets(&window))
            .map(|(_, &space)| space)
            .fold(f64::INFINITY, f64::min))
    }
}

/// The greatest sum, over the points of `diffusion`, of a point's
/// distances to the contacts of its region's taps in `a` and in `b`,
/// around n-wells: two drawings of the same wells, each with another tap
/// row's contacts. Its `tolerance` is how far, at most, the greatest sum
/// is below its `distance`.
pub fn widest_sum(a: &Distances, b: &Distances, diffusion: &Rect) -> Result<Furthest, OtherWells> {
    if a.drawing.wells != b.drawing.wells {
        return Err(OtherWells);
    }
    let fields = [
        a.field(a.group_of(diffusion)),
        b.field(b.group_of(diffusion)),
    ];
    Ok(search(&fields, diffusion))
}

/// What the PDK's rules allow a diffusion at its space to an n-well
/// (the old taps.py's `limit`), in nm, and, where a rule steps by that space, the
/// least space asked and its reach, the least reach of equals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub allowed: i64,
    pub space: Option<(f64, i64)>,
}

/// What `tech`'s rules allow `diffusion`, of a transistor of
/// `device_class`, at its space to an n-well in `distances`
/// (`Tech::tap_distance`).
pub fn limit(
    tech: &Tech,
    distances: &Distances,
    diffusion: &Rect,
    device_class: &str,
) -> Result<Limit, TapError<Empty>> {
    let mut asked: Vec<(f64, i64)> = Vec::new();
    let mut well_space = |within: i64| {
        let space = distances.well_space(diffusion, within)?;
        asked.push((space, within));
        Ok(space)
    };
    let allowed = tech.tap_distance(device_class, &mut well_space)?;
    // The least by space, then reach, as Python's tuples compare.
    let space = asked.into_iter().reduce(|best, next| {
        if next.0 < best.0 || (next.0 == best.0 && next.1 < best.1) {
            next
        } else {
            best
        }
    });
    Ok(Limit { allowed, space })
}

/// A diffusion's space to an n-well, `space` nm, as what chose its limit,
/// looked for within `within` nm (`Limit::space`): "n-well 0.76 um from
/// n-diffusion", or where it found none, "no n-well near n-diffusion within
/// 50 um" (`taps::describe_space`).
pub fn describe_space(space: f64, within: i64) -> String {
    if space.is_infinite() {
        return format!(
            "no n-well near n-diffusion within {} um",
            python_format::format_g(python_format::true_divide(within, 1000))
        );
    }
    format!(
        "n-well {} um from n-diffusion",
        python_format::format_fixed(space / 1000.0, 2)
    )
}

/// Where a region's paths may go: its free space, the points at which a
/// shortest path in it may bend (`corners`), and the segments that leave
/// it.
enum Space {
    Substrate(Substrate),
    Well(Well),
}

impl Space {
    fn corners(&self) -> &[(f64, f64)] {
        match self {
            Space::Substrate(s) => &s.corners,
            Space::Well(w) => &w.corners,
        }
    }

    /// Whether the segment from p to q leaves the region's free space, from
    /// a point in it to a point in it.
    fn blocked(&self, p: (f64, f64), q: (f64, f64)) -> bool {
        match self {
            Space::Substrate(s) => s.blocked(p, q),
            Space::Well(w) => w.blocked(p, q),
        }
    }

    /// Whether every segment within `bounds`, (x0, y0, x1, y1), stays in
    /// the free space.
    fn clear(&self, bounds: [f64; 4]) -> bool {
        match self {
            Space::Substrate(s) => s.clear(bounds),
            Space::Well(w) => w.clear(bounds),
        }
    }
}

/// Which of the four quadrants around (x, y), in the order (-1, -1), (1,
/// -1), (1, 1), (-1, 1), the union of `rects` covers next to it: the
/// point's quarter turns that lie inside a rectangle, half a nanometre
/// away diagonally.
fn quadrants(x: f64, y: f64, rects: &[[f64; 4]]) -> [bool; 4] {
    let mut inside = [false; 4];
    for (k, (sx, sy)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let (qx, qy) = (x + sx * 0.5, y + sy * 0.5);
        inside[k] = rects
            .iter()
            .any(|r| r[0] < qx && qx < r[2] && r[1] < qy && qy < r[3]);
    }
    inside
}

/// The points of the union of `rects`' outline where a shortest path
/// around it, or in it, may bend: its corners where `covered` of the four
/// quadrants around them are inside it, 1 for a path around it, 3 for one
/// in it, and those where two opposite quadrants are, where it pinches;
/// along x, then y.
fn bends(rects: &[Rect], covered: usize) -> Vec<(f64, f64)> {
    let edges = |of: fn(&Rect) -> [i64; 2]| {
        let mut found: Vec<i64> = rects.iter().flat_map(of).collect();
        found.sort_unstable();
        found.dedup();
        found
    };
    let (xs, ys) = (edges(|r| [r.x0, r.x1]), edges(|r| [r.y0, r.y1]));
    let boxes: Vec<[f64; 4]> = rects.iter().map(Rect::floats).collect();
    let mut kept = Vec::new();
    for &x in &xs {
        for &y in &ys {
            let (x, y) = (x as f64, y as f64);
            let inside = quadrants(x, y, &boxes);
            let count = inside.iter().filter(|&&q| q).count();
            let pinch = count == 2 && inside[0] == inside[2];
            if count == covered || pinch {
                kept.push((x, y));
            }
        }
    }
    kept
}

/// The substrate: everywhere but in the n-wells. A path may run along a
/// well's edge, but not through it, nor between two wells that touch, along
/// the edge that they share. It bends only at the outline's convex
/// corners.
struct Substrate {
    wells: Vec<[f64; 4]>,
    corners: Vec<(f64, f64)>,
    /// Where two wells touch along an edge, which is inside their union:
    /// (x, y0, y1) along y, and (y, x0, x1) along x.
    seams_along_y: Vec<[f64; 3]>,
    seams_along_x: Vec<[f64; 3]>,
}

impl Substrate {
    fn new(wells: &[Rect]) -> Substrate {
        let mut seams_along_y = Vec::new();
        let mut seams_along_x = Vec::new();
        for (i, a) in wells.iter().enumerate() {
            for b in &wells[i + 1..] {
                let (low, high) = (a.y0.max(b.y0), a.y1.min(b.y1));
                if low < high {
                    if a.x1 == b.x0 {
                        seams_along_y.push([a.x1 as f64, low as f64, high as f64]);
                    } else if b.x1 == a.x0 {
                        seams_along_y.push([a.x0 as f64, low as f64, high as f64]);
                    }
                }
                let (low, high) = (a.x0.max(b.x0), a.x1.min(b.x1));
                if low < high {
                    if a.y1 == b.y0 {
                        seams_along_x.push([a.y1 as f64, low as f64, high as f64]);
                    } else if b.y1 == a.y0 {
                        seams_along_x.push([a.y0 as f64, low as f64, high as f64]);
                    }
                }
            }
        }
        Substrate {
            wells: wells.iter().map(Rect::floats).collect(),
            corners: bends(wells, 1),
            seams_along_y,
            seams_along_x,
        }
    }

    fn blocked(&self, p: (f64, f64), q: (f64, f64)) -> bool {
        if self.wells.iter().any(|w| through(p, q, w)) {
            return true;
        }
        // Along a seam: the segment on its line, overlapping it.
        let along = |seams: &[[f64; 3]], p: f64, q: f64, a: f64, b: f64| {
            seams.iter().any(|&[at, low, high]| {
                let start = a.min(b).max(low);
                let end = a.max(b).min(high);
                p == at && q == at && end - start > 0.0
            })
        };
        along(&self.seams_along_y, p.0, q.0, p.1, q.1)
            || along(&self.seams_along_x, p.1, q.1, p.0, q.0)
    }

    fn clear(&self, [x0, y0, x1, y1]: [f64; 4]) -> bool {
        if self
            .wells
            .iter()
            .any(|w| w[0] < x1 && x0 < w[2] && w[1] < y1 && y0 < w[3])
        {
            return false;
        }
        // A box as thin as a line can lie along a seam, inside the wells.
        !self
            .seams_along_y
            .iter()
            .any(|&[at, low, high]| x0 == x1 && x1 == at && y1.min(high) > y0.max(low))
            && !self
                .seams_along_x
                .iter()
                .any(|&[at, low, high]| y0 == y1 && y1 == at && x1.min(high) > x0.max(low))
    }
}

/// An n-well, the union of the shapes that touch: a path stays in it, and
/// bends only at its outline's concave corners.
struct Well {
    rects: Vec<[f64; 4]>,
    corners: Vec<(f64, f64)>,
}

impl Well {
    fn new(rects: Vec<Rect>) -> Well {
        // A rectangle holds every segment between its points.
        let corners = if rects.len() > 1 {
            bends(&rects, 3)
        } else {
            Vec::new()
        };
        Well {
            rects: rects.iter().map(Rect::floats).collect(),
            corners,
        }
    }

    fn blocked(&self, p: (f64, f64), q: (f64, f64)) -> bool {
        self.rects.len() != 1 && !covered(p, q, &self.rects)
    }

    fn clear(&self, [x0, y0, x1, y1]: [f64; 4]) -> bool {
        self.rects
            .iter()
            .any(|r| r[0] <= x0 && r[1] <= y0 && x1 <= r[2] && y1 <= r[3])
    }
}

/// Whether the segment from p to q passes through the inside of `rect`, not
/// only along its edges or past its corners.
fn through(p: (f64, f64), q: (f64, f64), rect: &[f64; 4]) -> bool {
    let mut low = 0.0_f64;
    let mut high = 1.0_f64;
    for (p, q, a, b) in [(p.0, q.0, rect[0], rect[2]), (p.1, q.1, rect[1], rect[3])] {
        let d = q - p;
        let (enter, leave) = if d == 0.0 {
            if a < p && p < b {
                (f64::NEG_INFINITY, f64::INFINITY)
            } else {
                (f64::INFINITY, f64::NEG_INFINITY)
            }
        } else {
            let (t0, t1) = ((a - p) / d, (b - p) / d);
            (t0.min(t1), t0.max(t1))
        };
        low = low.max(enter);
        high = high.min(leave);
    }
    high - low > GRAZING
}

/// Whether the segment from p to q is in the union of `rects`, edges
/// included: the stretches of it that the rectangles hold, in order along
/// it, by their start, ties as listed, leave no gap from its start to its
/// end.
fn covered(p: (f64, f64), q: (f64, f64), rects: &[[f64; 4]]) -> bool {
    let mut stretches: Vec<(f64, f64)> = rects
        .iter()
        .map(|rect| {
            let (mut low, mut high) = (0.0_f64, 1.0_f64);
            for (p, q, a, b) in [(p.0, q.0, rect[0], rect[2]), (p.1, q.1, rect[1], rect[3])] {
                let d = q - p;
                let (enter, leave) = if d == 0.0 {
                    if a <= p && p <= b {
                        (0.0, 1.0)
                    } else {
                        (2.0, -1.0)
                    }
                } else {
                    let (t0, t1) = ((a - p) / d, (b - p) / d);
                    (t0.min(t1), t0.max(t1))
                };
                low = low.max(enter);
                high = high.min(leave);
            }
            if low > high + GRAZING {
                (f64::INFINITY, f64::NEG_INFINITY)
            } else {
                (low, high)
            }
        })
        .collect();
    // A stable sort, as NumPy's argsort of kind "stable".
    stretches.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("no NaN"));
    let mut reached = 0.0_f64;
    for (i, &(low, high)) in stretches.iter().enumerate() {
        let before = if i == 0 { 0.0 } else { reached };
        if low > before + GRAZING && before < 1.0 - GRAZING {
            return false;
        }
        reached = if i == 0 {
            high.max(0.0)
        } else {
            reached.max(high.max(0.0))
        };
    }
    reached >= 1.0 - GRAZING
}

/// From (x, y) to the nearest point of `contact`, the distance.
fn straight(x: f64, y: f64, c: &[f64; 4]) -> f64 {
    let dx = (c[0] - x).max(x - c[2]).max(0.0);
    let dy = (c[1] - y).max(y - c[3]).max(0.0);
    length(dx, dy)
}

/// The nearest point of `contact` to (x, y).
fn nearest(x: f64, y: f64, c: &[f64; 4]) -> (f64, f64) {
    (x.max(c[0]).min(c[2]), y.max(c[1]).min(c[3]))
}

/// A float that heapq orders as Python's tuples compare: by value, then
/// index. No NaN reaches it.
#[derive(PartialEq)]
struct Queued(f64, usize);

impl Eq for Queued {}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Queued {
    /// Reversed, as `BinaryHeap` pops the greatest.
    fn cmp(&self, other: &Self) -> Ordering {
        let by_value = other.0.partial_cmp(&self.0).expect("no NaN");
        by_value.then(other.1.cmp(&self.1))
    }
}

/// A region's taps' contacts, and how far each point at which a path in it
/// may bend is from the nearest of them, around its wells.
struct Field {
    space: Space,
    contacts: Vec<[f64; 4]>,
    reach: Vec<f64>,
}

impl Field {
    fn new(space: Space, contacts: &[Rect]) -> Field {
        let contacts: Vec<[f64; 4]> = contacts.iter().map(Rect::floats).collect();
        let reach = Field::reach(&space, &contacts);
        Field {
            space,
            contacts,
            reach,
        }
    }

    fn corners(&self) -> &[(f64, f64)] {
        self.space.corners()
    }

    /// Whether the segment from p to q stays in the region.
    fn seen(&self, p: (f64, f64), q: (f64, f64)) -> bool {
        !self.space.blocked(p, q)
    }

    /// How far each bend point is from the nearest contact, along paths in
    /// the region: Dijkstra's algorithm from the contacts that each sees,
    /// the queue popping by distance, then index, as heapq's tuples do.
    fn reach(space: &Space, contacts: &[[f64; 4]]) -> Vec<f64> {
        let corners = space.corners();
        let n = corners.len();
        if n == 0 || contacts.is_empty() {
            return vec![f64::INFINITY; n];
        }
        let seen = |p: (f64, f64), q: (f64, f64)| !space.blocked(p, q);
        let mut reach: Vec<f64> = corners
            .iter()
            .map(|&(x, y)| {
                let mut best = f64::INFINITY;
                for c in contacts {
                    let direct = straight(x, y, c);
                    if direct < best && seen((x, y), nearest(x, y, c)) {
                        best = direct;
                    }
                }
                best
            })
            .collect();
        let mut done = vec![false; n];
        let mut queue: BinaryHeap<Queued> = reach
            .iter()
            .enumerate()
            .filter(|(_, r)| r.is_finite())
            .map(|(i, &r)| Queued(r, i))
            .collect();
        while let Some(Queued(distance, i)) = queue.pop() {
            if done[i] || distance > reach[i] {
                continue;
            }
            done[i] = true;
            let (x, y) = corners[i];
            for (j, &(vx, vy)) in corners.iter().enumerate() {
                // A step that can't be shorter needn't be tested.
                let further = distance + length(x - vx, y - vy);
                if further < reach[j] && seen((x, y), (vx, vy)) {
                    reach[j] = further;
                    if !done[j] {
                        queue.push(Queued(further, j));
                    }
                }
            }
        }
        reach
    }
}

/// The contacts and bend points of a field that a diffusion's points may be
/// nearest, by their indices in the field, each with whether every point
/// of the diffusion sees it, so that a segment to it needn't be tested.
#[derive(Clone)]
struct Targets<'a> {
    field: &'a Field,
    contacts: Vec<usize>,
    corners: Vec<usize>,
    seen_contacts: Vec<bool>,
    seen_corners: Vec<bool>,
}

/// Each cell: its middle x, y, half its width and half its height.
type Cell = [f64; 4];

impl<'a> Targets<'a> {
    /// All of `field`'s, none taken as seen.
    fn every(field: &'a Field) -> Targets<'a> {
        let (c, v) = (field.contacts.len(), field.corners().len());
        Targets {
            field,
            contacts: (0..c).collect(),
            corners: (0..v).collect(),
            seen_contacts: vec![false; c],
            seen_corners: vec![false; v],
        }
    }

    /// Those that a point of `diffusion` no further than `bound` from its
    /// nearest can be nearest: each contact within `bound` of the
    /// diffusion, and each bend point that is, with its own distance; with
    /// whether every point of the diffusion sees each, which it does where
    /// nothing blocks the box around both.
    fn near(&self, diffusion: &Rect, bound: f64) -> Targets<'a> {
        let field = self.field;
        let [dx0, dy0, dx1, dy1] = diffusion.floats();
        let contacts: Vec<usize> = self
            .contacts
            .iter()
            .copied()
            .filter(|&i| {
                let c = &field.contacts[i];
                let gap_x = 0.0_f64.max((c[0] - dx1).max(dx0 - c[2]));
                let gap_y = 0.0_f64.max((c[1] - dy1).max(dy0 - c[3]));
                length(gap_x, gap_y) <= bound
            })
            .collect();
        let corners: Vec<usize> = self
            .corners
            .iter()
            .copied()
            .filter(|&i| {
                let (x, y) = field.corners()[i];
                let gap_x = 0.0_f64.max((x - dx1).max(dx0 - x));
                let gap_y = 0.0_f64.max((y - dy1).max(dy0 - y));
                length(gap_x, gap_y) + field.reach[i] <= bound
            })
            .collect();
        let seen = |x0: f64, y0: f64, x1: f64, y1: f64| {
            field
                .space
                .clear([dx0.min(x0), dy0.min(y0), dx1.max(x1), dy1.max(y1)])
        };
        let seen_contacts = contacts
            .iter()
            .map(|&i| {
                let [x0, y0, x1, y1] = field.contacts[i];
                seen(x0, y0, x1, y1)
            })
            .collect();
        let seen_corners = corners
            .iter()
            .map(|&i| {
                let (x, y) = field.corners()[i];
                seen(x, y, x, y)
            })
            .collect();
        Targets {
            field,
            contacts,
            corners,
            seen_contacts,
            seen_corners,
        }
    }

    /// Those within `reach` of the box around `cells`, of which each of
    /// their points' nearest is one where none of them is further than
    /// `reach` from its nearest.
    fn within(&self, cells: &[Cell], reach: f64) -> Targets<'a> {
        let lowest = |f: fn(&Cell) -> f64| cells.iter().map(f).fold(f64::INFINITY, f64::min);
        let highest = |f: fn(&Cell) -> f64| cells.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        let x0 = lowest(|c| c[0] - c[2]) - reach;
        let x1 = highest(|c| c[0] + c[2]) + reach;
        let y0 = lowest(|c| c[1] - c[3]) - reach;
        let y1 = highest(|c| c[1] + c[3]) + reach;
        let field = self.field;
        let mut kept = Targets {
            field,
            contacts: Vec::new(),
            corners: Vec::new(),
            seen_contacts: Vec::new(),
            seen_corners: Vec::new(),
        };
        for (&i, &seen) in self.contacts.iter().zip(&self.seen_contacts) {
            let c = &field.contacts[i];
            if c[2] >= x0 && c[0] <= x1 && c[3] >= y0 && c[1] <= y1 {
                kept.contacts.push(i);
                kept.seen_contacts.push(seen);
            }
        }
        for (&i, &seen) in self.corners.iter().zip(&self.seen_corners) {
            let (x, y) = field.corners()[i];
            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                kept.corners.push(i);
                kept.seen_corners.push(seen);
            }
        }
        kept
    }

    /// Each point's distance to the nearest contact along paths in the
    /// region: straight to a contact that it sees, or to a bend point that
    /// it sees and on from there; infinite where it reaches none. A target
    /// no nearer than the nearest found is not tested for a well in the
    /// way, as it changes no least.
    fn evaluate(&self, px: &[f64], py: &[f64]) -> Vec<f64> {
        let field = self.field;
        px.iter()
            .zip(py)
            .map(|(&x, &y)| {
                let mut best = f64::INFINITY;
                for (&i, &seen) in self.contacts.iter().zip(&self.seen_contacts) {
                    let c = &field.contacts[i];
                    let direct = straight(x, y, c);
                    if direct < best && (seen || field.seen((x, y), nearest(x, y, c))) {
                        best = direct;
                    }
                }
                for (&i, &seen) in self.corners.iter().zip(&self.seen_corners) {
                    let (vx, vy) = field.corners()[i];
                    let via = length(x - vx, y - vy) + field.reach[i];
                    if via < best && (seen || field.seen((x, y), (vx, vy))) {
                        best = via;
                    }
                }
                best
            })
            .collect()
    }

    /// How far each target that every point of the diffusion sees is from
    /// each corner of `cell`, in the order (-1, -1), (-1, 1), (1, -1), (1,
    /// 1): straight to a contact, or to a bend point and on from there; the
    /// contacts first, then the bend points.
    fn at_corners(&self, cell: &Cell) -> Vec<[f64; 4]> {
        let field = self.field;
        let corners = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
            .map(|(sx, sy): (f64, f64)| (cell[0] + sx * cell[2], cell[1] + sy * cell[3]));
        let contacts = self
            .contacts
            .iter()
            .zip(&self.seen_contacts)
            .filter(|&(_, &seen)| seen)
            .map(|(&i, _)| {
                let c = &field.contacts[i];
                corners.map(|(x, y)| straight(x, y, c))
            });
        let bends = self
            .corners
            .iter()
            .zip(&self.seen_corners)
            .filter(|&(_, &seen)| seen)
            .map(|(&i, _)| {
                let (vx, vy) = field.corners()[i];
                let reach = field.reach[i];
                corners.map(|(x, y)| length(x - vx, y - vy) + reach)
            });
        contacts.chain(bends).collect()
    }

    /// How far, at most, any point of `cell` is from its nearest target:
    /// the least, over the targets that every point of the diffusion sees,
    /// of the greatest distance of the cell's corners from it; infinite
    /// where no target is seen from everywhere.
    fn bound(&self, cell: &Cell) -> f64 {
        self.at_corners(cell)
            .iter()
            .map(greatest)
            .fold(f64::INFINITY, f64::min)
    }
}

fn greatest(far: &[f64; 4]) -> f64 {
    far.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// How great, at most, the sum of any point of `cell` is, of its distances
/// to its nearest target of `a` and of `b`: the least, over pairs of
/// targets that every point of the diffusion sees, one of each, of the
/// greatest at the cell's corners of the two's distances together; of the
/// `PAIRED` of each that are nearest the corners, ties by index. Infinite
/// where either sees none from everywhere.
fn paired(a: &Targets<'_>, b: &Targets<'_>, cell: &Cell) -> f64 {
    let mut picked: Vec<Vec<[f64; 4]>> = Vec::with_capacity(2);
    for targets in [a, b] {
        let far = targets.at_corners(cell);
        if far.is_empty() {
            return f64::INFINITY;
        }
        let most: Vec<f64> = far.iter().map(greatest).collect();
        let mut order: Vec<usize> = (0..far.len()).collect();
        // A stable sort: the nearest, ties by index.
        order.sort_by(|&i, &j| most[i].partial_cmp(&most[j]).expect("no NaN"));
        picked.push(order.into_iter().take(PAIRED).map(|i| far[i]).collect());
    }
    let mut least = f64::INFINITY;
    for p in &picked[0] {
        for q in &picked[1] {
            let sum = [p[0] + q[0], p[1] + q[1], p[2] + q[2], p[3] + q[3]];
            least = least.min(greatest(&sum));
        }
    }
    least
}

/// Each cell cut in two across its longer side: every cell's lower half,
/// then every cell's upper half.
fn halved(cells: &[Cell]) -> Vec<Cell> {
    let halves: Vec<(Cell, f64, f64)> = cells
        .iter()
        .map(|&[x, y, w, h]| {
            let wide = w >= h;
            let (w, h) = if wide { (w / 2.0, h) } else { (w, h / 2.0) };
            let (dx, dy) = if wide { (w, 0.0) } else { (0.0, h) };
            ([x, y, w, h], dx, dy)
        })
        .collect();
    let low = halves
        .iter()
        .map(|&([x, y, w, h], dx, dy)| [x - dx, y - dy, w, h]);
    let high = halves
        .iter()
        .map(|&([x, y, w, h], dx, dy)| [x + dx, y + dy, w, h]);
    low.chain(high).collect()
}

/// The index of the first greatest of `values`, as NumPy's argmax.
fn argmax(values: &[f64]) -> usize {
    let mut best = 0;
    for (i, &v) in values.iter().enumerate() {
        if v > values[best] {
            best = i;
        }
    }
    best
}

/// Each point's sum over `values`, the fields' in order.
fn summed(values: &[Vec<f64>]) -> Vec<f64> {
    let mut total = values[0].clone();
    for more in &values[1..] {
        for (t, &v) in total.iter_mut().zip(more) {
            *t += v;
        }
    }
    total
}

/// `values` reordered by `order`.
fn reordered<T: Copy>(values: &[T], order: &[usize]) -> Vec<T> {
    order.iter().map(|&i| values[i]).collect()
}

/// `values` twice over, as the halves of `halved` follow.
fn twice<T: Copy>(values: &[T]) -> Vec<T> {
    values.iter().chain(values).copied().collect()
}

/// The point of `diffusion` furthest from the contacts of `fields`, one or
/// two of its region's: of one, from its contacts; of two, the sum of its
/// distances from each one's (`widest_sum`). Branch and bound, as taps.py's
/// docstring says, each cell's sum no greater than its middle's and its
/// half diagonal for each field, nor than each field's bound added, nor, of
/// two, than `paired`'s.
fn search(fields: &[&Field], diffusion: &Rect) -> Furthest {
    let d = diffusion;
    let [x0, y0, x1, y1] = d.floats();
    let (cx, cy) = d.middle();
    let half = d.diagonal() / 2.0;
    let every: Vec<Targets<'_>> = fields.iter().map(|f| Targets::every(f)).collect();
    // The corners and the middle first: the furthest point is often a
    // corner.
    let px = [x0, x1, x0, x1, cx];
    let py = [y0, y0, y1, y1, cy];
    let first: Vec<Vec<f64>> = every.iter().map(|e| e.evaluate(&px, &py)).collect();
    if !first.iter().flatten().all(|v| v.is_finite()) {
        return Furthest {
            distance: f64::INFINITY,
            x: cx,
            y: cy,
            tolerance: TOLERANCE_NM,
        };
    }
    // A point's nearest target is no further than the furthest point,
    // which is no further than the middle's distance and the half diagonal.
    let targets: Vec<Targets<'_>> = every
        .iter()
        .zip(&first)
        .map(|(e, f)| e.near(d, f[4] + half + TOLERANCE_NM))
        .collect();
    let total = summed(&first);
    let best = argmax(&total);
    let mut found = total[best];
    let mut at = (px[best], py[best]);
    // Each cell with how far its furthest point can be from each field's
    // contacts (`reach`) and how great its sum can be (`bounds`);
    // `ceiling`, how great those dropped can.
    let mut cells: Vec<Cell> = vec![[cx, cy, d.width() as f64 / 2.0, d.height() as f64 / 2.0]];
    let mut reach: Vec<Vec<f64>> = first
        .iter()
        .zip(&targets)
        .map(|(f, t)| vec![(f[4] + half).min(t.bound(&cells[0]))])
        .collect();
    let mut bounds = if fields.len() == 2 {
        let paired = paired(&targets[0], &targets[1], &cells[0]);
        vec![
            (total[4] + 2.0 * half)
                .min(reach[0][0] + reach[1][0])
                .min(paired),
        ]
    } else {
        reach[0].clone()
    };
    let mut ceiling = found;
    while !cells.is_empty() {
        let threshold = found + TOLERANCE_NM;
        let (kept, dropped): (Vec<usize>, Vec<usize>) =
            (0..cells.len()).partition(|&i| bounds[i] > threshold);
        if !dropped.is_empty() {
            let most = dropped
                .iter()
                .map(|&i| bounds[i])
                .fold(f64::NEG_INFINITY, f64::max);
            if most > ceiling {
                ceiling = most;
            }
        }
        if kept.is_empty() {
            break;
        }
        // A half's points are no further than its whole's, so their nearest
        // targets are within that of them; batched along x, so that each
        // batch's targets are those near it.
        let halves = halved(&reordered(&cells, &kept));
        let doubled_bounds = twice(&reordered(&bounds, &kept));
        let doubled_reach: Vec<Vec<f64>> =
            reach.iter().map(|r| twice(&reordered(r, &kept))).collect();
        let mut order: Vec<usize> = (0..halves.len()).collect();
        order.sort_by(|&i, &j| halves[i][0].partial_cmp(&halves[j][0]).expect("no NaN"));
        cells = reordered(&halves, &order);
        bounds = reordered(&doubled_bounds, &order);
        reach = doubled_reach.iter().map(|r| reordered(r, &order)).collect();
        let n = cells.len();
        let mut values: Vec<Vec<f64>> = vec![Vec::with_capacity(n); fields.len()];
        let mut limits: Vec<Vec<f64>> = vec![Vec::with_capacity(n); fields.len()];
        let mut pairs: Vec<f64> = Vec::with_capacity(n);
        for start in (0..n).step_by(BATCH) {
            let end = (start + BATCH).min(n);
            let batch = &cells[start..end];
            let near: Vec<Targets<'_>> = targets
                .iter()
                .zip(&reach)
                .map(|(t, r)| {
                    let furthest = r[start..end]
                        .iter()
                        .copied()
                        .fold(f64::NEG_INFINITY, f64::max);
                    t.within(batch, furthest)
                })
                .collect();
            let xs: Vec<f64> = batch.iter().map(|c| c[0]).collect();
            let ys: Vec<f64> = batch.iter().map(|c| c[1]).collect();
            for (k, t) in near.iter().enumerate() {
                values[k].extend(t.evaluate(&xs, &ys));
                limits[k].extend(batch.iter().map(|c| t.bound(c)));
            }
            if near.len() == 2 {
                pairs.extend(batch.iter().map(|c| paired(&near[0], &near[1], c)));
            }
        }
        let diagonal: Vec<f64> = cells.iter().map(|c| length(c[2], c[3])).collect();
        for k in 0..fields.len() {
            for i in 0..n {
                reach[k][i] = reach[k][i].min((values[k][i] + diagonal[i]).min(limits[k][i]));
            }
        }
        let total = summed(&values);
        if fields.len() == 2 {
            for i in 0..n {
                let sum = (total[i] + 2.0 * diagonal[i]).min(reach[0][i] + reach[1][i]);
                bounds[i] = bounds[i].min(sum.min(pairs[i]));
            }
        } else {
            bounds = reach[0].clone();
        }
        let best = argmax(&total);
        if total[best] > found {
            found = total[best];
            at = (cells[best][0], cells[best][1]);
        }
    }
    Furthest {
        distance: if ceiling > found { ceiling } else { found },
        x: at.0,
        y: at.1,
        tolerance: TOLERANCE_NM,
    }
}

#[cfg(test)]
#[path = "taps_tests.rs"]
mod tests;
