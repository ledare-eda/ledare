// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's width pass (the old relaxed_rules.py's `widen_lines`): metal added beside
//! a cell's least-width lines by the PDK's relaxed figure, where the
//! finished cell has room (the crate `relaxed_room`), each mirrored pair or
//! matched group alike or not at all, decided in rounds so that neither the
//! order of drawing nor a mirror of the cell changes what is added; why it
//! leaves each line that it doesn't widen by the whole figure; and G13's
//! check of the finished cell, apart from the pass (`room_findings`).
//! The old relaxed_rules.py called these through ledare.layout._core
//! (proposals/done/layout_in_rust.md, step 4; decisions/layout_library.md, "A
//! finished cell draws G13's wider metal lines ...").
//!
//! Each answer is the old relaxed_rules.py's on the same shapes, its words and its
//! order. A shape is the crate `joined`'s `Shape`, which compares and
//! hashes as Python's `Shape` does, its source aside, and orders as
//! `_shape_key` does (`Shape::key_order`, a copy that mirrored_test.py holds
//! to Python's); of two that tie there, a drawn one comes before a relaxed
//! strip. The candidates are drawn lines alone, so no two of them tie, and
//! no set's order reaches an answer.

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::{Rect, Side};
use joined::Shape;
use relaxed_room::{
    Failure, Kept, Metal, Near, PLATE_SPACE, Room, WIDE_STUB_SPACE, apart, blocker, edge,
    pair_strips_wide_stub, plate_breaks, reach, rect, strip, wide_stub_breaks,
};
use statements::Relaxation;
use tech::{Error, Tech};

/// Why the width pass leaves a line below the whole figure.
pub const UNIT_STATED: &str = "least_widths keeps a line of its mirror pair or matched group";
pub const NO_IMAGE: &str = "its net's mirror image has no drawn line to widen alike";
pub const NO_PARTNER: &str = "its matched net has no drawn partner line to widen alike";
pub const IMAGE_BLOCKED: &str = "its mirror image has no room for the same addition";
pub const GROUP_BLOCKED: &str = "its matched group has no room for the same addition";
pub const GROUP_SPLIT: &str = "no room to split, as its matched group widens alike";
pub const AMBIGUOUS: &str = "it stands on the cell's mirror axis with room on one side or the \
                             other but not both, which has no mirror-symmetric choice";
pub const CONTESTED: &str = "a facing line wants the same room, and neither takes it";
pub const STEP: &str = "only a smaller grid step had room beside a line at the least space";
pub const PARTIAL: &str = "only a stretch between wider metal had room";
/// What explains a G13 finding: a block's statement, or the pass's outcome.
pub const STATED: &str = "least_widths";

/// A shape of the cell as drawn: its shape, as Python's compares, its
/// source (cell.proto's `Shape.Source`) and the path of the drawing that
/// drew it, "" for the cell's own (`Shape.scope`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub shape: Shape,
    pub source: i32,
    pub scope: String,
}

impl Drawn {
    fn metal(&self) -> Metal<'_> {
        Metal {
            layer: &self.shape.layer,
            rect: self.shape.rect,
            net: &self.shape.net,
        }
    }
}

/// The axis that a least-width line runs along, or about which a shape is
/// mirrored: "x" before "y", as Python's strs order them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    X,
    Y,
}

/// The axis along which `rect`, narrower than the layer's relaxed width (or at
/// its least width where the PDK states no relaxed figure), runs the other way,
/// together with that narrower width in nm: "x" for a vertical line, whose
/// width is along x.
fn line_axis(tech: &Tech, layer: &str, rect: &Rect) -> Result<Option<(Axis, i64)>, Failure> {
    let least = i128::from(tech.width(layer)?);
    let target = tech.relaxed_width(layer)?.map(i128::from);
    let (w, h) = rect.spans();
    let narrow = |span: i128| match target {
        Some(t) if t > least => least <= span && span < t,
        _ => span == least,
    };
    if narrow(w) && h > w {
        Ok(Some((Axis::X, edge(w)?)))
    } else if narrow(h) && w > h {
        Ok(Some((Axis::Y, edge(h)?)))
    } else {
        Ok(None)
    }
}

/// `r` mirrored about the line `axis` = `center` (`_mirror`).
pub fn mirror(r: &Rect, axis: Axis, center: i64) -> Result<Rect, Failure> {
    let twice = 2 * i128::from(center);
    match axis {
        Axis::X => rect(
            twice - i128::from(r.x1),
            i128::from(r.y0),
            twice - i128::from(r.x0),
            i128::from(r.y1),
        ),
        Axis::Y => rect(
            i128::from(r.x0),
            twice - i128::from(r.y1),
            i128::from(r.x1),
            twice - i128::from(r.y0),
        ),
    }
}

/// The axes about which a cell's mirrored shapes stand: its origin's
/// vertical, and its box's centre lines (`_mirror_axes`).
pub fn mirror_axes(bbox: &Rect) -> [(Axis, i64); 3] {
    [(Axis::X, 0), (Axis::X, bbox.cx()), (Axis::Y, bbox.cy())]
}

/// The metal lines among `shapes` below their layer's relaxed width (or at its
/// least width where the PDK states no relaxed figure), by their places there,
/// in the order of `_shape_key`, of two that tie the first given
/// (the old relaxed_rules.py's `least_width_lines`): longer than wide, none of
/// G13's own strips.
pub fn least_width_lines(tech: &Tech, shapes: &[Shape]) -> Result<Vec<usize>, Failure> {
    let metals = &tech.pdk().layout.metals;
    let mut found = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        if metals.contains(&s.layer)
            && !s.relaxed_strip
            && line_axis(tech, &s.layer, &s.rect)?.is_some()
        {
            found.push(i);
        }
    }
    found.sort_by(|&a, &b| shapes[a].key_order(&shapes[b]));
    Ok(found)
}

/// Python's `a // b`, rounding down, of a `b` that isn't 0.
fn floor_div(a: i128, b: i128) -> i128 {
    let quotient = a / b;
    if a % b != 0 && ((a < 0) != (b < 0)) {
        quotient - 1
    } else {
        quotient
    }
}

/// Symmetric splitting first, then a free edge on either side
/// (the old relaxed_rules.py's `_options`): the ways to add `amount` beside `line`.
fn options(tech: &Tech, line: &Shape, bbox: &Rect, amount: i64) -> Result<Vec<Vec<Rect>>, Failure> {
    let Some((along, _)) = line_axis(tech, &line.layer, &line.rect)? else {
        return Ok(Vec::new());
    };
    let (low, high) = match along {
        Axis::X => (Side::Left, Side::Right),
        Axis::Y => (Side::Bottom, Side::Top),
    };
    // Python's ints: a split of 64 bits and a grid of any sign, its `//`
    // rounding down, whatever the sign of the grid, a grid of 0 the
    // division's error, which the relaxed width raised already.
    let grid = i128::from(tech.grid());
    if grid == 0 {
        return Err(Error::NoGrid.into());
    }
    let amount = i128::from(amount);
    let mut half = floor_div(amount, 2 * grid) * grid;
    let mut extra = amount - 2 * half;
    let (station, midpoint) = match along {
        Axis::X => (line.rect.cx(), bbox.cx()),
        Axis::Y => (line.rect.cy(), bbox.cy()),
    };
    if extra != 0 {
        if station == midpoint {
            // An odd grid step cannot be split on a mirror axis. The
            // smallest even number of grid steps that meets the figure has
            // an exact mirror image.
            half += grid;
            extra = 0;
        } else if station > midpoint {
            (half, extra) = (half + extra, -extra);
        }
    }
    let mut split = Vec::new();
    for (side, nm) in [(low, half), (high, half + extra)] {
        if nm > 0 {
            split.push(strip(&line.rect, side, nm)?);
        }
    }
    let (first, second) = if station <= midpoint {
        (low, high)
    } else {
        (high, low)
    };
    Ok(vec![
        split,
        vec![strip(&line.rect, first, amount)?],
        vec![strip(&line.rect, second, amount)?],
    ])
}

/// The candidates of `pool`, by their places in `lines`, in the order of
/// `_shape_key`.
fn sorted(lines: &[Drawn], pool: &BTreeSet<usize>) -> Vec<usize> {
    let mut found: Vec<usize> = pool.iter().copied().collect();
    found.sort_by(|&a, &b| lines[a].shape.key_order(&lines[b].shape));
    found
}

#[cfg(test)]
thread_local! {
    /// The probes by shape that `probe` counted on this thread, which the
    /// tests count to hold the units' setup to a probe of a map per line.
    pub(crate) static PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a probe of a map by shape, as the tests read (`PROBES`): every
/// lookup of a line by its shape in the units' setup goes through it,
/// where a scan of the lines made that setup quadratic (commit 1f33ff9c9).
fn probe() {
    #[cfg(test)]
    PROBES.with(|probes| probes.set(probes.get() + 1));
}

/// The candidates that no unit holds yet, by their places, each the first
/// of the candidates equal to it, as Python's set held one of them: all of
/// them, those of a matched net, and each one's place by its shape.
pub(crate) struct Pool<'a> {
    all: BTreeSet<usize>,
    matched: BTreeSet<usize>,
    by_shape: HashMap<&'a Shape, usize>,
}

impl<'a> Pool<'a> {
    /// `candidates`, by their places in `lines`, each the first of those
    /// equal to it, those of `matched` nets apart.
    pub(crate) fn new(lines: &'a [Drawn], candidates: &[usize], matched: &HashSet<String>) -> Self {
        let mut pool = Pool {
            all: BTreeSet::new(),
            matched: BTreeSet::new(),
            by_shape: HashMap::new(),
        };
        for &line in candidates {
            probe();
            let shape = &lines[line].shape;
            if let std::collections::hash_map::Entry::Vacant(entry) = pool.by_shape.entry(shape) {
                entry.insert(line);
                pool.all.insert(line);
                if matched.contains(&shape.net) {
                    pool.matched.insert(line);
                }
            }
        }
        pool
    }

    fn remove(&mut self, line: usize) {
        self.all.remove(&line);
        self.matched.remove(&line);
    }
}

/// A geometric mirror image of `line` among `pool`, on its net's mirror
/// image, about one of the cell's mirror axes (the old relaxed_rules.py's
/// `_pair`), with the axis and its centre. The pool's lines are distinct,
/// drawn lines, so the one that the Python's scan found first, of the
/// image's layer, net and rectangle, is the one of that shape.
fn pair(
    lines: &[Drawn],
    line: usize,
    pool: &Pool<'_>,
    images: &HashMap<String, String>,
    bbox: &Rect,
) -> Result<Option<(usize, Axis, i64)>, Failure> {
    let shape = &lines[line].shape;
    let Some(image) = images.get(&shape.net) else {
        return Ok(None);
    };
    for (along, center) in mirror_axes(bbox) {
        let reflected = Shape {
            layer: shape.layer.clone(),
            rect: mirror(&shape.rect, along, center)?,
            net: image.clone(),
            relaxed_strip: false,
        };
        probe();
        if let Some(&other) = pool.by_shape.get(&reflected)
            && pool.all.contains(&other)
            && reflected != *shape
        {
            return Ok(Some((other, along, center)));
        }
    }
    Ok(None)
}

/// Whether two least-width lines of different nets run beside each other,
/// as matched members' private routes do (the old relaxed_rules.py's `_related`):
/// along one axis, at most three spaces apart, beside each other for 1 um
/// or more, and each at least three quarters of the other's length.
fn related(tech: &Tech, a: &Shape, b: &Shape) -> Result<bool, Failure> {
    if a.net == b.net || a.layer != b.layer {
        return Ok(false);
    }
    let Some((along, width)) = line_axis(tech, &a.layer, &a.rect)? else {
        return Ok(false);
    };
    if line_axis(tech, &b.layer, &b.rect)? != Some((along, width)) {
        return Ok(false);
    }
    let (ar, br) = (&a.rect, &b.rect);
    let gap = |a0: i64, a1: i64, b0: i64, b1: i64| -> i128 {
        0i128
            .max(i128::from(b0) - i128::from(a1))
            .max(i128::from(a0) - i128::from(b1))
    };
    let over = |a0: i64, a1: i64, b0: i64, b1: i64| i128::from(a1.min(b1)) - i128::from(a0.max(b0));
    let (apart, together, lengths) = match along {
        Axis::X => (
            gap(ar.x0, ar.x1, br.x0, br.x1),
            over(ar.y0, ar.y1, br.y0, br.y1),
            (ar.spans().1, br.spans().1),
        ),
        Axis::Y => (
            gap(ar.y0, ar.y1, br.y0, br.y1),
            over(ar.x0, ar.x1, br.x0, br.x1),
            (ar.spans().0, br.spans().0),
        ),
    };
    // Python's `0 < apart <= 3 * space` reads the space only where the
    // lines stand apart.
    if apart <= 0 {
        return Ok(false);
    }
    let space = i128::from(tech.space(&a.layer, None)?);
    Ok(apart <= 3 * space
        && together >= 1000
        && 4 * lengths.0.min(lengths.1) >= 3 * lengths.0.max(lengths.1))
}

/// The one nearest matched line beside `line` (`related`), with the axis
/// between them and its centre; None where none is, or two are as near
/// (the old relaxed_rules.py's `_parallel_partner`).
fn parallel_partner(
    tech: &Tech,
    lines: &[Drawn],
    line: usize,
    pool: &Pool<'_>,
    matched: &HashSet<String>,
) -> Result<Option<(usize, Axis, i64)>, Failure> {
    let shape = &lines[line].shape;
    let Some((along, _)) = line_axis(tech, &shape.layer, &shape.rect)? else {
        return Ok(None);
    };
    let mut matches: Vec<(u128, usize)> = Vec::new();
    for &other in &pool.matched {
        let o = &lines[other].shape;
        if !matched.contains(&o.net) || !related(tech, shape, o)? {
            continue;
        }
        matches.push((apart(&shape.rect, &o.rect), other));
    }
    matches.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| lines[a.1].shape.key_order(&lines[b.1].shape))
    });
    if matches.is_empty() || (matches.len() > 1 && matches[0].0 == matches[1].0) {
        return Ok(None);
    }
    let other = &lines[matches[0].1].shape;
    // Python's `//`, rounding down, of a sum that may pass 64 bits.
    let middle = |a: i64, b: i64| (i128::from(a) + i128::from(b)).div_euclid(2) as i64;
    let center = match along {
        Axis::X => middle(shape.rect.cx(), other.rect.cx()),
        Axis::Y => middle(shape.rect.cy(), other.rect.cy()),
    };
    Ok(Some((matches[0].1, along, center)))
}

/// `line` with every line that its matched nets' routes reach, beside it
/// (`related`) or as its mirror image, and theirs in turn, in the order of
/// `_shape_key`, whatever order `pool` is in (the old relaxed_rules.py's
/// `_matched_group`).
fn matched_group(
    tech: &Tech,
    lines: &[Drawn],
    line: usize,
    pool: &Pool<'_>,
    matched: &HashSet<String>,
    images: &HashMap<String, String>,
    bbox: &Rect,
) -> Result<Vec<usize>, Failure> {
    let mut group: BTreeSet<usize> = BTreeSet::from([line]);
    let mut pending = vec![line];
    while let Some(owner) = pending.pop() {
        let mut near: BTreeSet<usize> = BTreeSet::new();
        for &other in &pool.matched {
            let o = &lines[other].shape;
            if matched.contains(&o.net) && related(tech, &lines[owner].shape, o)? {
                near.insert(other);
            }
        }
        if let Some((mirrored, _, _)) = pair(lines, owner, pool, images, bbox)? {
            near.insert(mirrored);
        }
        let fresh: BTreeSet<usize> = near.difference(&group).copied().collect();
        for other in sorted(lines, &fresh) {
            group.insert(other);
            pending.push(other);
        }
    }
    Ok(sorted(lines, &group))
}

/// The same added widths on the other member's reflected edges
/// (the old relaxed_rules.py's `_paired_strips`).
fn paired_strips(
    line: &Rect,
    other: &Rect,
    strips: &[Rect],
    along: Axis,
) -> Result<Vec<Rect>, Failure> {
    strips
        .iter()
        .map(|s| {
            let (side, nm) = match along {
                Axis::X => (
                    if s.x1 <= line.x0 {
                        Side::Right
                    } else {
                        Side::Left
                    },
                    s.spans().0,
                ),
                Axis::Y => (
                    if s.y1 <= line.y0 {
                        Side::Top
                    } else {
                        Side::Bottom
                    },
                    s.spans().1,
                ),
            };
            strip(other, side, edge(nm)?)
        })
        .collect()
}

/// Whether `line` stands at least pitch beside a parallel run of its
/// layer among `originals` (the old relaxed_rules.py's `_pitch_neighbor`): one of
/// the first five metals, at exactly the layer's space beside it, for 1 um
/// or more.
fn pitch_neighbor(tech: &Tech, line: &Shape, originals: &[Drawn]) -> Result<bool, Failure> {
    let metals = &tech.pdk().layout.metals;
    if !metals.iter().take(5).any(|m| *m == line.layer) {
        return Ok(false);
    }
    let Some((along, _)) = line_axis(tech, &line.layer, &line.rect)? else {
        return Ok(false);
    };
    let gap = i128::from(tech.space(&line.layer, None)?);
    for other in originals {
        let o = &other.shape;
        if o == line || o.layer != line.layer {
            continue;
        }
        let (a, b) = (&line.rect, &o.rect);
        let (beside, together) = match along {
            Axis::X => (
                i128::from(b.x0) - i128::from(a.x1) == gap
                    || i128::from(a.x0) - i128::from(b.x1) == gap,
                i128::from(a.y1.min(b.y1)) - i128::from(a.y0.max(b.y0)),
            ),
            Axis::Y => (
                i128::from(b.y0) - i128::from(a.y1) == gap
                    || i128::from(a.y0) - i128::from(b.y1) == gap,
                i128::from(a.x1.min(b.x1)) - i128::from(a.x0.max(b.x0)),
            ),
        };
        if beside && together >= 1000 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Uncovered stretches of `strip`, 1 um or longer, between metal of
/// `line`'s net and layer among `own` already as wide as `strip`
/// (the old relaxed_rules.py's `_supported_gaps`): ending an addition at existing
/// wide metal or at the line's end introduces no new width step.
fn supported_gaps(line: &Shape, s: &Rect, own: &[&Kept]) -> Result<Vec<Rect>, Failure> {
    let vertical = line.rect.spans().1 > line.rect.spans().0;
    let (low, high) = if vertical { (s.y0, s.y1) } else { (s.x0, s.x1) };
    let mut covered_spans: Vec<(i64, i64)> = own
        .iter()
        .filter(|o| o.layer == line.layer && o.net == line.net)
        .map(|o| o.rect)
        .filter(|r| {
            let across = if vertical {
                r.x0 <= s.x0 && s.x1 <= r.x1
            } else {
                r.y0 <= s.y0 && s.y1 <= r.y1
            };
            let along = if vertical {
                r.y1 > low && r.y0 < high
            } else {
                r.x1 > low && r.x0 < high
            };
            across && along
        })
        .map(|r| {
            if vertical {
                (low.max(r.y0), high.min(r.y1))
            } else {
                (low.max(r.x0), high.min(r.x1))
            }
        })
        .collect();
    if covered_spans.is_empty() {
        return Ok(Vec::new());
    }
    covered_spans.sort();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (start, stop) in covered_spans {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(stop),
            _ => merged.push((start, stop)),
        }
    }
    let mut gaps = Vec::new();
    let mut cursor = low;
    for (start, stop) in merged.into_iter().chain([(high, high)]) {
        if i128::from(start) - i128::from(cursor) >= 1000 {
            gaps.push(if vertical {
                rect(
                    i128::from(s.x0),
                    i128::from(cursor),
                    i128::from(s.x1),
                    i128::from(start),
                )?
            } else {
                rect(
                    i128::from(cursor),
                    i128::from(s.y0),
                    i128::from(start),
                    i128::from(s.y1),
                )?
            });
        }
        cursor = cursor.max(stop);
    }
    Ok(gaps)
}

/// One supported stretch of `line`, the longest, where the whole line
/// can't widen; none where two are as long (the old relaxed_rules.py's
/// `_partial_widening`).
fn partial_widening(
    tech: &Tech,
    room: &Room,
    line: &Drawn,
    near: &Near,
    amount: i64,
    clearance: i128,
) -> Result<Vec<Rect>, Failure> {
    let shape = &line.shape;
    let vertical = shape.rect.spans().1 > shape.rect.spans().0;
    let own: Vec<&Kept> = near
        .near(&[shape.layer.as_str()], &shape.rect, amount)
        .into_iter()
        .filter(|s| s.net == shape.net)
        .collect();
    let mut choices: Vec<Rect> = Vec::new();
    for strips in options(tech, shape, &room.bbox, amount)? {
        if strips.len() != 1 {
            continue;
        }
        for s in supported_gaps(shape, &strips[0], &own)? {
            let local = if vertical {
                rect(
                    i128::from(shape.rect.x0),
                    i128::from(s.y0),
                    i128::from(shape.rect.x1),
                    i128::from(s.y1),
                )?
            } else {
                rect(
                    i128::from(s.x0),
                    i128::from(shape.rect.y0),
                    i128::from(s.x1),
                    i128::from(shape.rect.y1),
                )?
            };
            let metal = Metal {
                layer: &shape.layer,
                rect: local,
                net: &shape.net,
            };
            if blocker(tech, room, metal, &[s], near, clearance, true)?.is_empty() {
                choices.push(s);
            }
        }
    }
    let length = |r: &Rect| if vertical { r.spans().1 } else { r.spans().0 };
    let Some(longest) = choices.iter().map(length).max() else {
        return Ok(Vec::new());
    };
    let winners: Vec<Rect> = choices
        .into_iter()
        .filter(|r| length(r) == longest)
        .collect();
    Ok(if winners.len() == 1 {
        winners
    } else {
        Vec::new()
    })
}

/// Lines that widen alike or not at all (the old relaxed_rules.py's `_Unit`): one
/// line; a line and its mirror image about `axis` at `center`, or its
/// matched partner beside it (`parallel`); or a matched group of three or
/// more (`group`), each member split alike. Lines by their places in the
/// pass's lines.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    lines: Vec<usize>,
    axis: Option<(Axis, i64)>,
    parallel: bool,
    group: bool,
}

/// One way to widen a unit (the old relaxed_rules.py's `_Attempt`): its addition,
/// the space that it keeps, and, by member, its strips; or, for a line on
/// the cell's mirror axis, its two sides alone (`either`), of which it
/// takes one only if the other has no room; or a stretch of it
/// (`partial`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    addition: i64,
    /// A space and an addition's sum, which may pass 64 bits.
    clearance: i128,
    strips: Vec<Vec<Rect>>,
    either: Option<(Vec<Rect>, Vec<Rect>)>,
    partial: bool,
}

/// A unit's proposed attempt in a round (the old relaxed_rules.py's `_Choice`):
/// the unit, by its place, the attempt's index among the unit's, and the
/// strips by member that it adds.
#[derive(Clone, Debug)]
struct Choice {
    unit: usize,
    index: usize,
    strips: Vec<Vec<Rect>>,
}

/// Python's `range(delta, 0, -grid)`: from `delta` by steps of the grid's
/// negation toward 0, 0 left out, each within `delta` and 0. A grid below
/// 0 steps away from 0, so nothing where `delta` is above it, as Python's
/// range gives nothing; a grid of 0, which the relaxed width already
/// divided by, the Tech's error of that division.
fn down_to_zero(delta: i64, grid: i64) -> Result<Vec<i64>, Failure> {
    let step = -i128::from(grid);
    if step == 0 {
        return Err(Error::NoGrid.into());
    }
    let mut found = Vec::new();
    let mut addition = i128::from(delta);
    while (step < 0 && addition > 0) || (step > 0 && addition < 0) {
        // Between `delta` and 0, so within 64 bits.
        found.push(addition as i64);
        addition += step;
    }
    Ok(found)
}

/// A unit's ways to widen, the most preferred first (the old relaxed_rules.py's
/// `_attempts`): the whole figure, then, where every member stands beside a
/// line at the least space, each smaller grid step; each a split, then one
/// side or the other (a group splits alone); then, for a line alone without
/// such a neighbour, a supported stretch of it.
fn attempts(
    tech: &Tech,
    lines: &[Drawn],
    unit: &Unit,
    bbox: &Rect,
    originals: &[Drawn],
) -> Result<Vec<Attempt>, Failure> {
    let lead = &lines[unit.lines[0]].shape;
    let target = tech
        .relaxed_width(&lead.layer)?
        .expect("a least-width line's layer has the relaxed figure");
    let least = tech.width(&lead.layer)?;
    let Some((along, width)) = line_axis(tech, &lead.layer, &lead.rect)? else {
        return Ok(Vec::new());
    };
    let delta = target - width;
    let full_relax = i128::from(target) - i128::from(least);
    let mut beside = true;
    for &line in &unit.lines {
        if !pitch_neighbor(tech, &lines[line].shape, originals)? {
            beside = false;
            break;
        }
    }
    let additions: Vec<i64> = if beside {
        down_to_zero(delta, tech.grid())?
    } else {
        vec![delta]
    };
    let on_center = match along {
        Axis::X => lead.rect.cx() == bbox.cx(),
        Axis::Y => lead.rect.cy() == bbox.cy(),
    };
    let mut result = Vec::new();
    for addition in additions {
        // A parallel line at the least space takes a grid step even where
        // the whole figure does not fit, as a PDK's guideline for such pairs
        // asks. Only the whole figure claims that density is free, and so
        // keeps the relaxed space too.
        let clearance = i128::from(tech.space(&lead.layer, None)?)
            + if addition == delta { full_relax } else { 0 };
        if unit.group {
            let mut strips = Vec::new();
            for &line in &unit.lines {
                let ways = options(tech, &lines[line].shape, bbox, addition)?;
                strips.push(
                    ways.into_iter()
                        .next()
                        .expect("a least-width line has its ways"),
                );
            }
            result.push(Attempt {
                addition,
                clearance,
                strips,
                either: None,
                partial: false,
            });
            continue;
        }
        let ways = options(tech, lead, bbox, addition)?;
        for (index, strips) in ways.iter().enumerate() {
            if unit.lines.len() == 2 {
                let other = &lines[unit.lines[1]].shape;
                let (along, center) = unit.axis.expect("a pair's axis");
                let opposite = if unit.parallel {
                    paired_strips(&lead.rect, &other.rect, strips, along)?
                } else {
                    strips
                        .iter()
                        .map(|s| mirror(s, along, center))
                        .collect::<Result<_, _>>()?
                };
                result.push(Attempt {
                    addition,
                    clearance,
                    strips: vec![strips.clone(), opposite],
                    either: None,
                    partial: false,
                });
            } else if on_center && index == 1 {
                result.push(Attempt {
                    addition,
                    clearance,
                    strips: Vec::new(),
                    either: Some((ways[1].clone(), ways[2].clone())),
                    partial: false,
                });
                break;
            } else {
                result.push(Attempt {
                    addition,
                    clearance,
                    strips: vec![strips.clone()],
                    either: None,
                    partial: false,
                });
            }
        }
    }
    if unit.lines.len() == 1 && !beside {
        result.push(Attempt {
            addition: delta,
            clearance: i128::from(tech.space(&lead.layer, None)?) + full_relax,
            strips: Vec::new(),
            either: None,
            partial: true,
        });
    }
    Ok(result)
}

/// The metal rectangle covering `line` and its widening `strips` along the
/// strips' extent: the full widened line for a whole-line attempt, or the
/// widened stretch of `line` beside a partial strip. Representing an addition
/// as one continuous rectangle keeps overlapping same-net lines of different
/// starting widths (such as a 290 nm wire landing on a 280 nm via pad) from
/// seeing a bogus gap between one line and the other's outer strip.
fn widened_rect(line: &Rect, strips: &[Rect]) -> Option<Rect> {
    let added = Rect::bounding(strips.iter().copied())?;
    let (w, h) = line.spans();
    Some(if h > w {
        Rect::new(
            line.x0.min(added.x0),
            added.y0,
            line.x1.max(added.x1),
            added.y1,
        )
    } else {
        Rect::new(
            added.x0,
            line.y0.min(added.y0),
            added.x1,
            line.y1.max(added.y1),
        )
    })
}

/// The index of `shapes`' widened rectangles as the room reads them, each of a
/// member of `unit` but those of `left_out`, on that member's layer and net.
fn index_of(
    lines: &[Drawn],
    members: &[usize],
    strips: &[Vec<Rect>],
    left_out: Option<usize>,
) -> Near {
    let mut near = Near::new();
    for (j, (&line, extra)) in members.iter().zip(strips).enumerate() {
        if Some(j) == left_out {
            continue;
        }
        let shape = &lines[line].shape;
        if let Some(rect) = widened_rect(&shape.rect, extra) {
            near.add(Kept {
                layer: shape.layer.clone(),
                rect,
                net: shape.net.clone(),
                relaxed_strip: false,
            });
        }
    }
    near
}

/// What an attempt adds where it has room: the strips by member, or None
/// and why not.
type Tried = (Option<Vec<Vec<Rect>>>, String);

/// The strips by member that `attempt` adds where `near` leaves room, or
/// None and why not (the old relaxed_rules.py's `_try`).
fn attempt_room(
    tech: &Tech,
    room: &Room,
    lines: &[Drawn],
    unit: &Unit,
    attempt: &Attempt,
    near: &Near,
) -> Result<Tried, Failure> {
    if attempt.partial {
        let strips = partial_widening(
            tech,
            room,
            &lines[unit.lines[0]],
            near,
            attempt.addition,
            attempt.clearance,
        )?;
        return Ok(if strips.is_empty() {
            (None, "no supported stretch".into())
        } else {
            (Some(vec![strips]), String::new())
        });
    }
    if let Some((one, other)) = &attempt.either {
        let line = lines[unit.lines[0]].metal();
        let mut sides = Vec::new();
        for strips in [one, other] {
            if blocker(tech, room, line, strips, near, attempt.clearance, true)?.is_empty() {
                sides.push(strips.clone());
            }
        }
        if sides.len() == 2 {
            return Ok((None, AMBIGUOUS.into()));
        }
        if sides.is_empty() {
            let why = blocker(tech, room, line, one, near, attempt.clearance, true)?;
            return Ok((None, why));
        }
        return Ok((Some(vec![sides.remove(0)]), String::new()));
    }
    for (&line, strips) in unit.lines.iter().zip(&attempt.strips) {
        let why = blocker(
            tech,
            room,
            lines[line].metal(),
            strips,
            near,
            attempt.clearance,
            true,
        )?;
        if !why.is_empty() {
            return Ok((None, why));
        }
    }
    // The members' additions keep their room from one another too.
    for (i, (&line, strips)) in unit.lines.iter().zip(&attempt.strips).enumerate() {
        let others = index_of(lines, &unit.lines, &attempt.strips, Some(i));
        let why = blocker(
            tech,
            room,
            lines[line].metal(),
            strips,
            &others,
            attempt.clearance,
            true,
        )?;
        if !why.is_empty() && why != WIDE_STUB_SPACE {
            return Ok((None, "the addition beside its own mirror or partner".into()));
        }
        for (&other_line, other_strips) in unit.lines[i + 1..].iter().zip(&attempt.strips[i + 1..])
        {
            if pair_strips_wide_stub(
                tech,
                room,
                lines[line].metal(),
                strips,
                lines[other_line].metal(),
                other_strips,
                near,
            )? {
                return Ok((None, "the addition beside its own mirror or partner".into()));
            }
        }
    }
    Ok((Some(attempt.strips.clone()), String::new()))
}

/// Whether two units' additions, each with room alone, stand too near each
/// other (the old relaxed_rules.py's `_conflict`).
#[allow(clippy::too_many_arguments)]
fn conflict(
    tech: &Tech,
    room: &Room,
    lines: &[Drawn],
    units: &[Unit],
    attempts: &[Vec<Attempt>],
    a: &Choice,
    b: &Choice,
    near: &Near,
) -> Result<bool, Failure> {
    for (one, other) in [(a, b), (b, a)] {
        let theirs = index_of(lines, &units[other.unit].lines, &other.strips, None);
        let clearance = attempts[one.unit][one.index].clearance;
        for (&line, strips) in units[one.unit].lines.iter().zip(&one.strips) {
            let why = blocker(
                tech,
                room,
                lines[line].metal(),
                strips,
                &theirs,
                clearance,
                true,
            )?;
            if !why.is_empty() && why != WIDE_STUB_SPACE {
                return Ok(true);
            }
        }
    }
    for (&line_a, strips_a) in units[a.unit].lines.iter().zip(&a.strips) {
        for (&line_b, strips_b) in units[b.unit].lines.iter().zip(&b.strips) {
            if pair_strips_wide_stub(
                tech,
                room,
                lines[line_a].metal(),
                strips_a,
                lines[line_b].metal(),
                strips_b,
                near,
            )? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The units, by their places, whose proposed additions stand too near
/// another's (the old relaxed_rules.py's `_contested`).
fn contested(
    tech: &Tech,
    room: &Room,
    lines: &[Drawn],
    units: &[Unit],
    attempts: &[Vec<Attempt>],
    proposals: &[Choice],
    near: &Near,
) -> Result<HashSet<usize>, Failure> {
    let mut index = Near::new();
    let mut owners: Vec<usize> = Vec::new();
    for (number, choice) in proposals.iter().enumerate() {
        for (&line, strips) in units[choice.unit].lines.iter().zip(&choice.strips) {
            let shape = &lines[line].shape;
            for s in strips {
                index.add(Kept {
                    layer: shape.layer.clone(),
                    rect: *s,
                    net: shape.net.clone(),
                    relaxed_strip: false,
                });
                owners.push(number);
            }
        }
    }
    let mut found = HashSet::new();
    for (number, choice) in proposals.iter().enumerate() {
        let clearance = attempts[choice.unit][choice.index].clearance;
        let mut nearby: BTreeSet<usize> = BTreeSet::new();
        for (&line, strips) in units[choice.unit].lines.iter().zip(&choice.strips) {
            let shape = &lines[line].shape;
            let outer = Rect::bounding(std::iter::once(shape.rect).chain(strips.iter().copied()))
                .expect("the line and its strips");
            let distance = reach(tech, room, &shape.layer, clearance)?;
            for i in index.indices(&[shape.layer.as_str()], &outer, distance) {
                if owners[i] > number {
                    nearby.insert(owners[i]);
                }
            }
        }
        for other in nearby {
            if conflict(
                tech,
                room,
                lines,
                units,
                attempts,
                choice,
                &proposals[other],
                near,
            )? {
                found.insert(choice.unit);
                found.insert(proposals[other].unit);
            }
        }
    }
    Ok(found)
}

/// The lines of a guarded net left alone, by their places, each with why.
type Alone = Vec<(usize, &'static str)>;

/// The candidates as units, in a canonical order, and the lines of a
/// guarded net left alone for want of a mirror image or a partner, each
/// with why (the old relaxed_rules.py's `_units`). Of lines that are equal, as
/// Python's set holds one of them, the first stands for them all.
#[allow(clippy::too_many_arguments)]
fn units(
    tech: &Tech,
    lines: &[Drawn],
    candidates: &[usize],
    images: &HashMap<String, String>,
    matched: &HashSet<String>,
    guarded: &HashSet<String>,
    bbox: &Rect,
) -> Result<(Vec<Unit>, Alone), Failure> {
    let mut pool = Pool::new(lines, candidates, matched);
    let mut found: Vec<Unit> = Vec::new();
    let mut alone: Vec<(usize, &'static str)> = Vec::new();
    for &line in candidates {
        if !pool.all.contains(&line) {
            continue;
        }
        let net = &lines[line].shape.net;
        if matched.contains(net) {
            let group = matched_group(tech, lines, line, &pool, matched, images, bbox)?;
            if group.len() >= 3 {
                for &member in &group {
                    pool.remove(member);
                }
                found.push(Unit {
                    lines: group,
                    axis: None,
                    parallel: false,
                    group: true,
                });
                continue;
            }
        }
        pool.remove(line);
        let mut partner = pair(lines, line, &pool, images, bbox)?;
        let mut parallel = false;
        if partner.is_none() && matched.contains(net) {
            partner = parallel_partner(tech, lines, line, &pool, matched)?;
            parallel = partner.is_some();
        }
        let Some((other, along, center)) = partner else {
            if guarded.contains(net) {
                alone.push((
                    line,
                    if matched.contains(net) {
                        NO_PARTNER
                    } else {
                        NO_IMAGE
                    },
                ));
            } else {
                found.push(Unit {
                    lines: vec![line],
                    axis: None,
                    parallel: false,
                    group: false,
                });
            }
            continue;
        };
        pool.remove(other);
        found.push(Unit {
            lines: vec![line, other],
            axis: Some((along, center)),
            parallel,
            group: false,
        });
    }
    Ok((found, alone))
}

/// Why `line`, of a unit that no attempt widened, stays at the least width
/// (the old relaxed_rules.py's `_failed`): two units that wanted the same room, an
/// ambiguous side on the mirror axis, the rest of its unit's want of room
/// where it had room itself in some attempt (`roomy`), else what first
/// stopped it.
fn failed(unit: &Unit, flags: &HashSet<&'static str>, blocker: &str, roomy: bool) -> String {
    if flags.contains(CONTESTED) {
        return CONTESTED.into();
    }
    if flags.contains(AMBIGUOUS) {
        return AMBIGUOUS.into();
    }
    if unit.lines.len() > 1 && roomy {
        return if unit.group || unit.parallel {
            GROUP_BLOCKED
        } else {
            IMAGE_BLOCKED
        }
        .into();
    }
    if unit.group {
        return if blocker.is_empty() {
            GROUP_SPLIT.into()
        } else {
            format!("{GROUP_SPLIT}: {blocker}")
        };
    }
    if blocker.is_empty() {
        "no room".into()
    } else {
        format!("no room: {blocker}")
    }
}

/// A line widened (the old relaxed_rules.py's `Widening`): the line, by its place
/// among the cell's shapes as given, the strips added beside it, the
/// increase across its narrow axis, and whether only a stretch had room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widened {
    pub line: usize,
    pub strips: Vec<Rect>,
    pub nm: i64,
    pub partial: bool,
}

/// What the width pass found: each widening, in the order drawn, and why
/// each line not widened by the whole figure isn't, by its place among the
/// cell's shapes, in the candidates' order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widths {
    pub widened: Vec<Widened>,
    pub outcomes: Vec<(usize, String)>,
}

/// Relaxed metal beside the least-width lines of `originals`, a cell's own
/// shapes in `_in_order`'s order, where they and any required mirror fit
/// among `obstacles`, the cell's shapes and its children's, in that order
/// too, in `room` (the old relaxed_rules.py's `widen_lines`, but for its adding the
/// strips to the cell, which its caller does). `images` maps a schematic's
/// paired nets; a line of a paired or matched net (`matched`) is left at
/// its least width unless its drawn mirror, or every line of its matched
/// group, takes the same addition. The lines are decided in rounds: in
/// each, every undecided unit proposes its most preferred way that has room
/// among the shapes so far, and those whose additions stand clear of every
/// other's take them; two that don't both move on to their next ways. A
/// line that `least_widths` covers, by its net and layer, and that the cell
/// drew itself, stays as drawn, and so does every line of its unit.
pub fn widen_lines(
    tech: &Tech,
    room: &Room,
    originals: &[Drawn],
    obstacles: &[Kept],
    images: &HashMap<String, String>,
    matched: &HashSet<String>,
    least_widths: &[Relaxation],
) -> Result<Widths, Failure> {
    let shapes: Vec<Shape> = originals.iter().map(|d| d.shape.clone()).collect();
    let candidates = least_width_lines(tech, &shapes)?;
    let mut guarded: HashSet<String> = matched.clone();
    for (net, image) in images {
        if image != net {
            guarded.insert(net.clone());
        }
    }
    let (units, alone) = units(
        tech,
        originals,
        &candidates,
        images,
        matched,
        &guarded,
        &room.bbox,
    )?;
    // Each candidate's reason, by its shape, as Python's dict of shapes
    // holds one for each that is equal.
    let mut reasons: HashMap<Shape, String> = HashMap::new();
    for (line, why) in alone {
        reasons.insert(originals[line].shape.clone(), why.into());
    }
    // The lines that stand as one, the same metal of one net that two
    // drawings drew: a unit takes the first, as a shape's equality leaves
    // out its drawing, and each line keeps its own scope. Each shape's
    // candidates, in their order, so that a line finds them by one probe.
    let mut owners: HashMap<&Shape, Vec<usize>> = HashMap::new();
    for &c in &candidates {
        probe();
        owners.entry(&originals[c].shape).or_default().push(c);
    }
    let stated = |line: usize| -> bool {
        probe();
        owners
            .get(&originals[line].shape)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .all(|&own| {
                let o = &originals[own];
                o.scope.is_empty()
                    && least_widths.iter().any(|s| {
                        (s.nets.is_empty() || s.nets.contains(&o.shape.net))
                            && (s.layers.is_empty() || s.layers.contains(&o.shape.layer))
                    })
            })
    };
    let mut pending: Vec<Option<usize>> = vec![None; units.len()];
    let mut attempts_of: Vec<Vec<Attempt>> = vec![Vec::new(); units.len()];
    let mut flags: Vec<HashSet<&'static str>> = vec![HashSet::new(); units.len()];
    // What first stopped each line, and the lines that had room themselves
    // in an attempt that the rest of their unit lacked room for.
    let mut first_blocker: HashMap<Shape, String> = HashMap::new();
    let mut roomy: HashSet<Shape> = HashSet::new();
    for (u, unit) in units.iter().enumerate() {
        if unit.lines.iter().any(|&line| stated(line)) {
            for &line in &unit.lines {
                let why = if stated(line) { STATED } else { UNIT_STATED };
                reasons.insert(originals[line].shape.clone(), why.into());
            }
            continue;
        }
        pending[u] = Some(0);
        attempts_of[u] = attempts(tech, originals, unit, &room.bbox, originals)?;
    }
    let mut near = Near::new();
    for o in obstacles {
        near.add(o.clone());
    }
    // The proposals that each round takes, drawn once every round is done.
    let mut accepted: Vec<Choice> = Vec::new();
    while pending.iter().any(Option::is_some) {
        let mut proposals: Vec<Choice> = Vec::new();
        for u in 0..units.len() {
            let Some(mut index) = pending[u] else {
                continue;
            };
            let unit = &units[u];
            let mut choice = None;
            while index < attempts_of[u].len() {
                let attempt = &attempts_of[u][index];
                let (strips, why) = attempt_room(tech, room, originals, unit, attempt, &near)?;
                if let Some(strips) = strips {
                    choice = Some(Choice {
                        unit: u,
                        index,
                        strips,
                    });
                    break;
                }
                if why == AMBIGUOUS {
                    flags[u].insert(AMBIGUOUS);
                }
                if unit.lines.len() == 1 {
                    first_blocker
                        .entry(originals[unit.lines[0]].shape.clone())
                        .or_insert(why);
                } else {
                    for (&line, extra) in unit.lines.iter().zip(&attempt.strips) {
                        let own = blocker(
                            tech,
                            room,
                            originals[line].metal(),
                            extra,
                            &near,
                            attempt.clearance,
                            true,
                        )?;
                        let shape = originals[line].shape.clone();
                        if own.is_empty() {
                            roomy.insert(shape);
                        } else {
                            first_blocker.entry(shape).or_insert(own);
                        }
                    }
                }
                index += 1;
            }
            pending[u] = Some(index);
            match choice {
                None => {
                    pending[u] = None;
                    for &line in &unit.lines {
                        let shape = &originals[line].shape;
                        let why = failed(
                            unit,
                            &flags[u],
                            first_blocker.get(shape).map_or("", String::as_str),
                            roomy.contains(shape),
                        );
                        reasons.insert(shape.clone(), why);
                    }
                }
                Some(choice) => proposals.push(choice),
            }
        }
        let fought = contested(
            tech,
            room,
            originals,
            &units,
            &attempts_of,
            &proposals,
            &near,
        )?;
        for choice in proposals {
            let u = choice.unit;
            if fought.contains(&u) {
                pending[u] = Some(choice.index + 1);
                flags[u].insert(CONTESTED);
                continue;
            }
            pending[u] = None;
            for (&line, strips) in units[u].lines.iter().zip(&choice.strips) {
                let shape = &originals[line].shape;
                if let Some(rect) = widened_rect(&shape.rect, strips) {
                    // The widened line (or stretch), so overlapping same-net
                    // lines settled in a later round see continuous metal.
                    near.add(Kept {
                        layer: shape.layer.clone(),
                        rect,
                        net: shape.net.clone(),
                        relaxed_strip: true,
                    });
                }
            }
            accepted.push(choice);
        }
    }
    // The strips that, on the finished geometry, break a MIM capacitor's
    // space from its bottom plate as its decks grow it, or a layer's
    // wide-metal stub space, go without, each with its unit, as a unit widens
    // alike or not at all, again until none does: each round withholds a
    // unit, or ends.
    let mut withheld: HashMap<usize, &'static str> = HashMap::new();
    for _ in 0..=accepted.len() {
        let mut added: Vec<Metal<'_>> = Vec::new();
        let mut by: Vec<usize> = Vec::new();
        for choice in &accepted {
            if withheld.contains_key(&choice.unit) {
                continue;
            }
            for (&line, strips) in units[choice.unit].lines.iter().zip(&choice.strips) {
                let shape = &originals[line].shape;
                for s in strips {
                    added.push(Metal {
                        layer: &shape.layer,
                        rect: *s,
                        net: &shape.net,
                    });
                    by.push(choice.unit);
                }
            }
        }
        let broken: HashSet<usize> = plate_breaks(tech, room, &added)?
            .into_iter()
            .map(|k| by[k])
            .collect();
        if !broken.is_empty() {
            for unit in broken {
                withheld.entry(unit).or_insert(PLATE_SPACE);
            }
            continue;
        }
        let broken: HashSet<usize> = wide_stub_breaks(tech, room, &added)?
            .into_iter()
            .map(|k| by[k])
            .collect();
        if broken.is_empty() {
            break;
        }
        for unit in broken {
            withheld.entry(unit).or_insert(WIDE_STUB_SPACE);
        }
    }
    let mut widened = Vec::new();
    for choice in &accepted {
        let unit = &units[choice.unit];
        let attempt = &attempts_of[choice.unit][choice.index];
        if let Some(&why) = withheld.get(&choice.unit) {
            for &line in &unit.lines {
                reasons.insert(originals[line].shape.clone(), format!("no room: {why}"));
            }
            continue;
        }
        for (&line, strips) in unit.lines.iter().zip(&choice.strips) {
            widened.push(Widened {
                line,
                strips: strips.clone(),
                nm: attempt.addition,
                partial: attempt.partial,
            });
            let layer = &originals[line].shape.layer;
            let target = tech
                .relaxed_width(layer)?
                .expect("a least-width line's layer has the relaxed figure");
            let width = line_axis(tech, layer, &originals[line].shape.rect)?
                .map_or(tech.width(layer)?, |(_, w)| w);
            if attempt.partial {
                reasons.insert(originals[line].shape.clone(), PARTIAL.into());
            } else if attempt.addition < target - width {
                reasons.insert(originals[line].shape.clone(), STEP.into());
            }
        }
    }
    let outcomes = candidates
        .iter()
        .filter_map(|&line| {
            reasons
                .get(&originals[line].shape)
                .map(|why| (line, why.clone()))
        })
        .collect();
    Ok(Widths { widened, outcomes })
}

/// Whether `line` has room for the whole relaxed figure among `near`,
/// split or on either side alone, whatever pairing or matching would ask
/// of it (the old relaxed_rules.py's `full_width_room`). The line's rules are
/// `tech`'s and the room's `room_tech`'s, as the Python read its `tech` and
/// its room's.
pub fn full_width_room(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    line: &Shape,
    near: &Near,
) -> Result<bool, Failure> {
    let Some(target) = tech.relaxed_width(&line.layer)? else {
        return Ok(false);
    };
    let Some((_, width)) = line_axis(tech, &line.layer, &line.rect)? else {
        return Ok(false);
    };
    let delta = target - width;
    let least = tech.width(&line.layer)?;
    let metal = Metal {
        layer: &line.layer,
        rect: line.rect,
        net: &line.net,
    };
    for strips in options(tech, line, &room.bbox, delta)? {
        // Python's sum, which may pass 64 bits.
        let clearance =
            i128::from(tech.space(&line.layer, None)?) + (i128::from(target) - i128::from(least));
        if blocker(room_tech, room, metal, &strips, near, clearance, true)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A finding of G13's check (the old relaxed_rules.py's `G13Line` of a line): the
/// line, by its place among the lines given, the figure, the width drawn,
/// and what explains it: a statement's reason, the pass's outcome, or
/// nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub target: i64,
    pub drawn: i64,
    pub explained: Explained,
}

/// What explains a finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Explained {
    /// A `least_widths` statement, with its reason.
    Stated(String),
    /// The width pass's outcome for the line.
    Outcome(String),
    /// Nothing, which the sign-off fails.
    Unexplained,
}

/// G13's check (the old relaxed_rules.py's `room_findings`), the lines' rules
/// `tech`'s and the room's `room_tech`'s: each of `lines`, a
/// cell's least-width lines as it drew them, that the finished cell, in
/// `near` (its shapes and its children's), leaves below the whole relaxed
/// figure although it has room for it (`full_width_room`), apart from the
/// width pass's pairing and matching, in the order of `_shape_key`; with
/// what explains it: a `least_widths` statement that covers it, of the
/// cell's own lines alone, else the pass's outcome for the line and its
/// drawing (`outcomes`, each the line and its reason), else nothing.
/// `widened` are the pass's widenings, each its line, its increase and
/// whether only a stretch had room.
#[allow(clippy::too_many_arguments)]
pub fn room_findings(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    lines: &[Drawn],
    widened: &[(Shape, i64, bool)],
    outcomes: &[(Drawn, String)],
    near: &Near,
    least_widths: &[Relaxation],
) -> Result<Vec<Finding>, Failure> {
    let mut completed: HashSet<&Shape> = HashSet::new();
    for (line, nm, partial) in widened {
        if *partial {
            continue;
        }
        let target = tech.relaxed_width(&line.layer)?.unwrap_or(0);
        let width =
            line_axis(tech, &line.layer, &line.rect)?.map_or(tech.width(&line.layer)?, |(_, w)| w);
        if i128::from(*nm) >= i128::from(target) - i128::from(width) {
            completed.insert(line);
        }
    }
    // By its line and the drawing that drew it, so that the outcome of a
    // line of one drawing's explains no other drawing's line that stands on
    // it; the last of two alike stands, as Python's dict keeps it.
    let mut answers: HashMap<(&Shape, &str), &str> = HashMap::new();
    for (line, why) in outcomes {
        answers.insert((&line.shape, line.scope.as_str()), why.as_str());
    }
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| lines[a].shape.key_order(&lines[b].shape));
    let mut found = Vec::new();
    for i in order {
        let line = &lines[i];
        let shape = &line.shape;
        if completed.contains(shape) || !full_width_room(tech, room_tech, room, shape, near)? {
            continue;
        }
        let target = tech
            .relaxed_width(&shape.layer)?
            .expect("a line with room for the figure has its layer's");
        // As the width pass, a statement of the cell's explains its own
        // lines alone, by the scope that a line carries.
        let statement = least_widths.iter().find(|s| {
            line.scope.is_empty()
                && (s.nets.is_empty() || s.nets.contains(&shape.net))
                && (s.layers.is_empty() || s.layers.contains(&shape.layer))
        });
        let most = widened
            .iter()
            .filter(|(l, _, partial)| l == shape && !partial)
            .map(|(_, nm, _)| *nm)
            .max()
            .unwrap_or(0);
        let width = line_axis(tech, &shape.layer, &shape.rect)?
            .map_or(tech.width(&shape.layer)?, |(_, w)| w);
        let drawn = width + most;
        let explained = match (statement, answers.get(&(shape, line.scope.as_str()))) {
            (Some(s), _) => Explained::Stated(s.why.clone()),
            (None, Some(why)) => Explained::Outcome((*why).into()),
            (None, None) => Explained::Unexplained,
        };
        found.push(Finding {
            line: i,
            target,
            drawn,
            explained,
        });
    }
    Ok(found)
}

#[cfg(test)]
#[path = "relaxed_widths_tests.rs"]
mod tests;
