// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The row of diffusion that a PDK asks for between a large marker that
//! keeps the diffusion fill out and a transistor's channel
//! (decisions/rows.md, "A channel near a large fill-excluding marker needs
//! a substrate tie row between them, ..."): GF180MCU's DCF.8b of RES_MK and
//! DCF.11b of NDMY, "There must be at least one row of dummy COMP (or
//! substrate tie) between" the marker "and the transistor channel active
//! if" the marker's "both side (x and y) dimensions are greater than" 80
//! um (`LayoutRules.intervening_rows`, `InterveningRows` in
//! ledare/pdk/pdk.proto). The drawing program's `finish` runs it.
//!
//! `unprotected` holds a finished cell to the rule as the DRC package's own
//! deck reads it (drc/gf180mcuD/sections/dummy_rows.drc), flat, whoever drew
//! the marker, the channel or the row, so that `Layout.finish` refuses what
//! the deck would find, naming the tap row that answers it, before the DRC
//! test does:
//!
//! - a region of a layer is its shapes merged as KLayout merges them, shapes
//!   that touch at a corner alone joined (`merged`), which isn't how Ledare's
//!   connectivity joins conductors;
//! - a marker is a region of its layer, which needs a row where its bounding
//!   box is larger than the figure both ways;
//! - a channel is a region of diffusion under poly, a tap's diffusion among
//!   the diffusion as GF180MCU's COMP is both, but for one that touches a
//!   resistor's marker or body; its active, the region of diffusion that
//!   holds it, needs a row where an edge of it faces one of the marker's
//!   nearer than the fill's reach, DCF.1a's 20 um, as the deck's
//!   `separation` finds them (`separation`): parallel edges on the outer
//!   sides of each other, by their Euclidean distance, so that diffusion
//!   wholly inside the marker needs none, and further off the foundry's fill
//!   draws the row (the package's reading);
//! - a row is a contacted substrate tie: diffusion under the p implant, of a
//!   region that a contact touches, outside the n-wells; the corridor between
//!   the marker's box and the channel's, across the larger of their gaps in x
//!   and in y, as wide as the channel's side and `gap_nm` past each end, its
//!   corners sorted where the channel stands inside the marker's box, as
//!   `RBA::Box` sorts them, must hold rows that cover the channel's side from
//!   end to end, the first reaching its near end, with gaps of at most
//!   `gap_nm`, DCF.2a's space between the fill's squares.
//!
//! Ledare draws no dummy COMP, so its rows are taps: a tap row of the
//! substrate's net, which spans the rows (`tap`), a resistor row's tap, a
//! butted tap. The figures are the descriptor's; a PDK that asks for no such
//! row leaves `intervening_rows` unset, and the check holds nothing.
//!
//! Exactness: every collection is read and written in the order that
//! intervening_rows.py once read and wrote it, its sorts stable as Python's are;
//! a midpoint of a boundary's grid is a float of Python's `/`, compared
//! with a rectangle's ints exactly, as Python compares an int with a float;
//! a separation is a float of the portable `hypot` (`//third_party/cpython:portable_hypot`,
//! CPython 3.12's algorithm) of the two ints, each
//! made a float as Python makes one; and the words write a length in um as
//! Python's format "g" does. A corridor whose edge passes 64 bits is refused
//! (`Edge`), naming the edge, as Python's `Rect` refuses one.

use geometry::Rect;
use portable_hypot::hypot;
use python_format::{format_g, repr, true_divide, true_divide_wide};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The layers of the cell's diffusion, its transistors' and its taps', the
/// poly over it, the p implant, the contacts, the n-wells and a resistor's
/// body, as every descriptor names them.
const DIFFUSION: [&str; 2] = ["diff", "tap"];
const POLY: &str = "poly";
const P_IMPLANT: &str = "pplus";
const CONTACT: &str = "contact";
const NWELL: &str = "nwell";
const RESISTOR: [&str; 2] = ["res_mk", "resistor"];

/// A shape of the cell's, flat: its layer, its rectangle and its net.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
}

/// A marker layer of the descriptor's and the rule that asks for a row
/// beside its large regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkerLayer<'a> {
    pub layer: &'a str,
    pub rule: &'a str,
}

/// The descriptor's `InterveningRows`: its markers, in its order, the side
/// that a marker's box passes both ways to need a row, the fill's reach and
/// the greatest gap between rows, each in nm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figures<'a> {
    pub markers: Vec<MarkerLayer<'a>>,
    pub marker_side_nm: i64,
    pub reach_nm: i64,
    pub gap_nm: i64,
}

/// An edge of a region's boundary: the side that faces out of the region,
/// "left", "right", "bottom" or "top"; where it stands across (its x of a
/// left or right edge, its y else); and where it runs from and to along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge<'a> {
    pub side: &'a str,
    pub at: i64,
    pub low: i64,
    pub high: i64,
}

/// Why a check refuses: a marker's edge of a side of no word, as Python's
/// dict of the facing sides raised a KeyError of it; a corridor's edge past
/// 64 bits, the first of x0, y0, x1 and y1 that is, as Python's `Rect`
/// refuses one, naming it; or the caller's error,
/// of its naming of a channel's place.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal<E> {
    UnknownSide(String),
    Edge(i128),
    Named(E),
}

/// Where `a` and `b` share area, or None.
fn intersection(a: &Rect, b: &Rect) -> Option<Rect> {
    if !a.overlaps(b) {
        return None;
    }
    Some(Rect::new(
        a.x0.max(b.x0),
        a.y0.max(b.y0),
        a.x1.min(b.x1),
        a.y1.min(b.y1),
    ))
}

/// What of `rect` `cut` leaves, as up to four rectangles.
fn minus(rect: &Rect, cut: &Rect) -> Vec<Rect> {
    if !rect.overlaps(cut) {
        return vec![*rect];
    }
    let mut left = Vec::new();
    if rect.x0 < cut.x0 {
        left.push(Rect::new(rect.x0, rect.y0, cut.x0, rect.y1));
    }
    if cut.x1 < rect.x1 {
        left.push(Rect::new(cut.x1, rect.y0, rect.x1, rect.y1));
    }
    let (x0, x1) = (rect.x0.max(cut.x0), rect.x1.min(cut.x1));
    if rect.y0 < cut.y0 {
        left.push(Rect::new(x0, rect.y0, x1, cut.y0));
    }
    if cut.y1 < rect.y1 {
        left.push(Rect::new(x0, cut.y1, x1, rect.y1));
    }
    left
}

/// Whether `a` and `b` share area, an edge or a corner, as KLayout's merge
/// joins polygons.
pub fn joined(a: &Rect, b: &Rect) -> bool {
    a.x1.min(b.x1) >= a.x0.max(b.x0) && a.y1.min(b.y1) >= a.y0.max(b.y0)
}

/// The pairs of `rects`, by index, whose x ranges overlap or touch, a
/// corner's touch among them, each given to `visit` in the order that a
/// sweep in x meets them: each rectangle, by its left end, the earlier
/// first where two are level, with each of those met before it whose range
/// still reaches its left end, in the order that they were met. The pairs
/// are visited as found, not gathered, as there may be as many as the
/// square of the rectangles, which share an x span, where the caller keeps
/// few of them.
fn meeting(rects: &[Rect], mut visit: impl FnMut(usize, usize)) {
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&k| rects[k].x0);
    let mut reaching: Vec<usize> = Vec::new();
    for k in order {
        let left = rects[k].x0;
        reaching.retain(|&j| rects[j].x1 >= left);
        for &j in &reaching {
            visit(k, j);
        }
        reaching.push(k);
    }
}

/// The pairs of a rectangle of `first` and one of `second`, by their
/// indices in each, whose x ranges overlap or touch (`meeting`), each given
/// to `visit` in its order; the pairs of one side alone are passed over.
fn across(first: &[Rect], second: &[Rect], mut visit: impl FnMut(usize, usize)) {
    let both: Vec<Rect> = first.iter().chain(second).copied().collect();
    meeting(&both, |a, b| {
        let (i, j) = if a < b { (a, b) } else { (b, a) };
        if i < first.len() && first.len() <= j {
            visit(i, j - first.len());
        }
    });
}

/// The indices of `rects` grouped into the regions that KLayout's merge
/// makes of them, those joined (`joined`), transitively: each group in the
/// order of its first rectangle, the groups in the order of theirs.
pub fn groups(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    meeting(rects, |i, j| {
        if joined(&rects[i], &rects[j]) {
            let (a, b) = (find(&mut parent, i), find(&mut parent, j));
            parent[a] = b;
        }
    });
    let mut found: Vec<Vec<usize>> = Vec::new();
    let mut by_root: HashMap<usize, usize> = HashMap::new();
    for i in 0..rects.len() {
        let root = find(&mut parent, i);
        let k = *by_root.entry(root).or_insert_with(|| {
            found.push(Vec::new());
            found.len() - 1
        });
        found[k].push(i);
    }
    found
}

/// `rects` grouped into regions (`groups`).
pub fn merged(rects: &[Rect]) -> Vec<Vec<Rect>> {
    groups(rects)
        .into_iter()
        .map(|group| group.into_iter().map(|i| rects[i]).collect())
        .collect()
}

/// Whether the int `i` is less than the float `f`, exactly, as Python
/// compares them: `f` finite.
fn int_below(i: i64, f: f64) -> bool {
    let floor = f.floor();
    // An integral double within ±2^127 converts to i128 exactly.
    let whole = floor as i128;
    if floor == f {
        i128::from(i) < whole
    } else {
        i128::from(i) <= whole
    }
}

/// Whether the float `f` is less than the int `i`, exactly: `f` finite.
fn float_below(f: f64, i: i64) -> bool {
    let ceil = f.ceil();
    let whole = ceil as i128;
    if ceil == f {
        whole < i128::from(i)
    } else {
        whole <= i128::from(i)
    }
}

/// The sides of a boundary in the order that Python's `sorted` sorts their
/// words.
const SIDES: [&str; 4] = ["bottom", "left", "right", "top"];

/// The edges of the union of `rects`, a region, each with the side that
/// faces out of it, collinear stretches joined: by their sides' words, then
/// where they stand across, then along.
pub fn boundary(rects: &[Rect]) -> Vec<Edge<'static>> {
    let mut xs: Vec<i64> = rects.iter().flat_map(|r| [r.x0, r.x1]).collect();
    let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    // Python's midpoint, `(a + b) / 2`, a float correctly rounded, which a
    // rectangle's ints are compared with exactly.
    let middle = |values: &[i64], i: usize| {
        true_divide_wide(i128::from(values[i]) + i128::from(values[i + 1]), 2)
    };
    let (columns, rows) = (xs.len().saturating_sub(1), ys.len().saturating_sub(1));
    let mut cells: HashSet<(usize, usize)> = HashSet::new();
    for i in 0..columns {
        let x = middle(&xs, i);
        for j in 0..rows {
            let y = middle(&ys, j);
            if rects.iter().any(|r| {
                int_below(r.x0, x)
                    && float_below(x, r.x1)
                    && int_below(r.y0, y)
                    && float_below(y, r.y1)
            }) {
                cells.insert((i, j));
            }
        }
    }
    // Each side's stretches by where they stand across, gathered in no
    // order that matters: they are sorted below, as Python's were.
    let mut pieces: BTreeMap<(usize, i64), Vec<(i64, i64)>> = BTreeMap::new();
    let present = |i: isize, j: isize| -> bool {
        i >= 0 && j >= 0 && cells.contains(&(i as usize, j as usize))
    };
    for &(i, j) in &cells {
        for (side, di, dj) in [(1usize, -1isize, 0isize), (2, 1, 0), (0, 0, -1), (3, 0, 1)] {
            if present(i as isize + di, j as isize + dj) {
                continue;
            }
            let (at, span) = match side {
                1 => (xs[i], (ys[j], ys[j + 1])),
                2 => (xs[i + 1], (ys[j], ys[j + 1])),
                0 => (ys[j], (xs[i], xs[i + 1])),
                _ => (ys[j + 1], (xs[i], xs[i + 1])),
            };
            pieces.entry((side, at)).or_default().push(span);
        }
    }
    let mut found = Vec::new();
    for ((side, at), mut spans) in pieces {
        spans.sort_unstable();
        let (mut low, mut high) = spans[0];
        for &(start, end) in &spans[1..] {
            if start <= high {
                high = high.max(end);
            } else {
                found.push(Edge {
                    side: SIDES[side],
                    at,
                    low,
                    high,
                });
                (low, high) = (start, end);
            }
        }
        found.push(Edge {
            side: SIDES[side],
            at,
            low,
            high,
        });
    }
    found
}

/// The side that faces `side`, and whether its region lies above the
/// other's across: a marker's right edge faces a diffusion's left edge
/// further right. None of a word of no side.
fn facing(side: &str) -> Option<(&'static str, i128)> {
    match side {
        "right" => Some(("left", 1)),
        "left" => Some(("right", -1)),
        "top" => Some(("bottom", 1)),
        "bottom" => Some(("top", -1)),
        _ => None,
    }
}

/// The least distance between an edge of `marker` and one of `active` that
/// face each other, each on the other's outer side, by the Euclidean
/// distance between them, as KLayout's `separation` with the `euclidian`
/// metric measures two layers' regions, whose default ignores edges at 90
/// degrees: 0 where they abut, which it finds too, collinear edges counting
/// only where their spans touch or overlap (it pairs no collinear edges
/// further apart along), and None where no edges face each other, as of a
/// region wholly inside the other. A marker's edge of a side of no word is
/// refused, the first of them, as Python's lookup of its facing side raised.
pub fn separation(marker: &[Edge<'_>], active: &[Edge<'_>]) -> Result<Option<f64>, String> {
    if let Some(edge) = marker.iter().find(|e| facing(e.side).is_none()) {
        return Err(edge.side.to_owned());
    }
    let mut least: Option<f64> = None;
    for edge in marker {
        let (facing, sign) = facing(edge.side).expect("every side was checked");
        for other in active {
            let across = i128::from(other.at) - i128::from(edge.at);
            if other.side != facing || across * sign < 0 {
                continue;
            }
            let along = 0i128
                .max(i128::from(other.low) - i128::from(edge.high))
                .max(i128::from(edge.low) - i128::from(other.high));
            if across == 0 && along > 0 {
                continue;
            }
            // Python's `math.hypot` of two ints, each made a float as
            // Python's `float` makes one, correctly rounded.
            let distance = hypot(&[across as f64, along as f64]);
            if least.is_none_or(|least| distance < least) {
                least = Some(distance);
            }
        }
    }
    Ok(least)
}

/// A connected region of a marker layer: its rectangles, its bounding box,
/// its layer and the rule that asks for a row beside it.
struct Marker<'a> {
    rects: Vec<Rect>,
    bbox: Rect,
    layer: &'a str,
    rule: &'a str,
}

/// Each connected region of a marker layer of `figures` larger than its
/// side both ways, in the order of the figures' markers.
fn large_markers<'a>(shapes: &[Shape<'_>], figures: &Figures<'a>) -> Vec<Marker<'a>> {
    let mut found = Vec::new();
    for marker in &figures.markers {
        let rects: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == marker.layer)
            .map(|s| s.rect)
            .collect();
        for group in merged(&rects) {
            let bbox = Rect::bounding(group.iter().copied()).expect("a group has a rectangle");
            let side = i128::from(figures.marker_side_nm);
            if wide(bbox.x0, bbox.x1) > side && wide(bbox.y0, bbox.y1) > side {
                found.push(Marker {
                    rects: group,
                    bbox,
                    layer: marker.layer,
                    rule: marker.rule,
                });
            }
        }
    }
    found
}

/// `high - low`, as Python's ints subtract, past 64 bits too.
fn wide(low: i64, high: i64) -> i128 {
    i128::from(high) - i128::from(low)
}

/// A transistor's channel: the connected region of diffusion under poly
/// (`rects`), its box, and the diffusion that holds it (`active`).
struct Channel {
    bbox: Rect,
    active: Vec<Rect>,
}

/// Each channel of `shapes` that no resistor's marker or body touches, with
/// the connected diffusion that holds it.
fn channels(shapes: &[Shape<'_>]) -> Vec<Channel> {
    let of = |layers: &[&str]| -> Vec<Rect> {
        shapes
            .iter()
            .filter(|s| layers.contains(&s.layer))
            .map(|s| s.rect)
            .collect()
    };
    let (diffusion, poly, resistor) = (of(&DIFFUSION), of(&[POLY]), of(&RESISTOR));
    // Each gate's piece, with the index of the diffusion that it is of.
    let mut pieces: Vec<(Rect, usize)> = Vec::new();
    across(&diffusion, &poly, |d, p| {
        if let Some(piece) = intersection(&diffusion[d], &poly[p]) {
            pieces.push((piece, d));
        }
    });
    let gates: Vec<Rect> = pieces.iter().map(|(piece, _)| *piece).collect();
    let active = groups(&diffusion);
    let mut region = vec![0; diffusion.len()];
    for (k, group) in active.iter().enumerate() {
        for &d in group {
            region[d] = k;
        }
    }
    let mut touched: HashSet<usize> = HashSet::new();
    across(&gates, &resistor, |g, r| {
        if gates[g].touches(&resistor[r]) {
            touched.insert(g);
        }
    });
    let mut found = Vec::new();
    for group in groups(&gates) {
        if group.iter().any(|g| touched.contains(g)) {
            continue;
        }
        let holding = &active[region[pieces[group[0]].1]];
        found.push(Channel {
            bbox: Rect::bounding(group.iter().map(|&g| gates[g])).expect("a group has a gate"),
            active: holding.iter().map(|&d| diffusion[d]).collect(),
        });
    }
    found
}

/// The cell's contacted substrate ties, as rectangles: its diffusion under
/// the p implant, of a connected region that a contact touches, outside
/// every n-well.
fn ties(shapes: &[Shape<'_>]) -> Vec<Rect> {
    let of = |layers: &[&str]| -> Vec<Rect> {
        shapes
            .iter()
            .filter(|s| layers.contains(&s.layer))
            .map(|s| s.rect)
            .collect()
    };
    let (diffusion, implant) = (of(&DIFFUSION), of(&[P_IMPLANT]));
    let (contacts, wells) = (of(&[CONTACT]), of(&[NWELL]));
    let mut p_diffusion: Vec<Rect> = Vec::new();
    across(&diffusion, &implant, |d, i| {
        if let Some(piece) = intersection(&diffusion[d], &implant[i]) {
            p_diffusion.push(piece);
        }
    });
    let mut contacted: HashSet<usize> = HashSet::new();
    across(&p_diffusion, &contacts, |k, c| {
        if p_diffusion[k].overlaps(&contacts[c]) {
            contacted.insert(k);
        }
    });
    let mut found = Vec::new();
    for group in groups(&p_diffusion) {
        if !group.iter().any(|k| contacted.contains(k)) {
            continue;
        }
        let mut left: Vec<Rect> = group.iter().map(|&k| p_diffusion[k]).collect();
        for well in &wells {
            left = left.iter().flat_map(|rect| minus(rect, well)).collect();
        }
        found.extend(left);
    }
    found
}

/// Whether `rows` cross the space between `marker`'s box and `channel`'s,
/// as the package's deck reads it (`row_crosses_channel`): across the
/// larger of their gaps in x and in y, the corridor between them as wide as
/// the channel's side and `gap` past each end; within it, rows that cover
/// the side from its near end, which the first reaches, to its far end,
/// with gaps of at most `gap` between them. A corridor's edge past 64 bits,
/// the first of its x0, y0, x1 and y1 that is, is refused, as Python's
/// `Rect` refused it.
fn crosses(marker: &Rect, channel: &Rect, rows: &[Rect], gap: i64) -> Result<bool, i128> {
    let w = i128::from;
    let gap = w(gap);
    let x_gap = (w(channel.x0) - w(marker.x1))
        .max(w(marker.x0) - w(channel.x1))
        .max(0);
    let y_gap = (w(channel.y0) - w(marker.y1))
        .max(w(marker.y0) - w(channel.y1))
        .max(0);
    let horizontal = x_gap >= y_gap;
    let corridor = if horizontal {
        let (near, far) = if channel.x0 >= marker.x1 {
            (marker.x1, channel.x0)
        } else {
            (channel.x1, marker.x0)
        };
        (
            w(near) + 1,
            w(channel.y0) - gap,
            w(far) - 1,
            w(channel.y1) + gap,
        )
    } else {
        let (near, far) = if channel.y0 >= marker.y1 {
            (marker.y1, channel.y0)
        } else {
            (channel.y1, marker.y0)
        };
        (
            w(channel.x0) - gap,
            w(near) + 1,
            w(channel.x1) + gap,
            w(far) - 1,
        )
    };
    // RBA::Box sorts its corners, so that a channel inside the marker's box,
    // beside a concave marker, has its corridor between the two all the
    // same; a corridor of no width holds nothing.
    let (x0, x1) = (corridor.0.min(corridor.2), corridor.0.max(corridor.2));
    let (y0, y1) = (corridor.1.min(corridor.3), corridor.1.max(corridor.3));
    if x0 == x1 || y0 == y1 {
        return Ok(false);
    }
    let narrow = |value: i128| i64::try_from(value).map_err(|_| value);
    let bbox = Rect::new(narrow(x0)?, narrow(y0)?, narrow(x1)?, narrow(y1)?);
    let parts: Vec<Rect> = rows.iter().filter_map(|r| intersection(r, &bbox)).collect();
    let mut intervals: Vec<(i64, i64)> = merged(&parts)
        .into_iter()
        .map(|group| {
            let b = Rect::bounding(group).expect("a group has a rectangle");
            if horizontal {
                (b.y0, b.y1)
            } else {
                (b.x0, b.x1)
            }
        })
        .collect();
    intervals.sort_unstable();
    let (mut covered, finish) = if horizontal {
        (channel.y0, channel.y1)
    } else {
        (channel.x0, channel.x1)
    };
    let mut started = false;
    for (low, high) in intervals {
        if !started {
            // A row must reach the near end; spacing alone can't make one
            // wholly past the channel count.
            if !(low <= covered && covered < high) {
                continue;
            }
            started = true;
        } else {
            if high <= covered {
                continue;
            }
            if w(low) - w(covered) > gap {
                return Ok(false);
            }
        }
        covered = covered.max(high);
        if covered >= finish {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A length in nm as Python writes it in um, `f"{nm / 1000:g}"`, of an int.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// What breaks `figures`, a descriptor's intervening rows, in `shapes`, the
/// flat shapes of the cell `cell`: each channel whose diffusion is nearer a
/// large marker than the fill's reach, edge to facing edge (`separation`),
/// without a row crossing the space between them (`crosses`), naming the
/// marker, the channel, as `named` names where it is (a row's name, "" where
/// it is no row's), which it asks of each channel that it names, when it
/// names it, and the tap row that answers it, of the net of the cell's
/// substrate ties, where it has one, and of a channel beside the marker, as
/// the deck's corridor runs across x, a guard ring, whose column answers it.
/// None where the descriptor asks for no row.
pub fn unprotected<E>(
    cell: &str,
    shapes: &[Shape<'_>],
    figures: &Figures<'_>,
    mut named: impl FnMut(Rect) -> Result<String, E>,
) -> Result<Vec<String>, Refusal<E>> {
    if figures.markers.is_empty() {
        return Ok(Vec::new());
    }
    let markers = large_markers(shapes, figures);
    if markers.is_empty() {
        return Ok(Vec::new());
    }
    let rows = ties(shapes);
    let netted: Vec<&Shape<'_>> = shapes
        .iter()
        .filter(|s| DIFFUSION.contains(&s.layer) && !s.net.is_empty())
        .collect();
    let netted_rects: Vec<Rect> = netted.iter().map(|s| s.rect).collect();
    // Python's set of strs, which `sorted` reads by their code points, as
    // UTF-8's bytes order them: each net once as it's met, so that the set
    // holds the distinct nets alone however many overlaps name them.
    let mut nets: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    across(&netted_rects, &rows, |k, r| {
        if netted[k].rect.overlaps(&rows[r]) {
            nets.insert(netted[k].net);
        }
    });
    let only = if nets.len() == 1 { nets.first() } else { None };
    let tap = if let Some(net) = only {
        format!("tap(\"{net}\")")
    } else {
        "a tap of the substrate's net".to_owned()
    };
    let mut problems = Vec::new();
    let edges: Vec<Vec<Edge<'static>>> = markers.iter().map(|m| boundary(&m.rects)).collect();
    for found in channels(shapes) {
        let active = boundary(&found.active);
        for (marker, around) in markers.iter().zip(&edges) {
            let near = separation(around, &active).map_err(Refusal::UnknownSide)?;
            let Some(near) = near else {
                continue;
            };
            // Python's `near >= reach_nm`, a float against an int, exactly.
            if !float_below(near, figures.reach_nm) {
                continue;
            }
            if crosses(&marker.bbox, &found.bbox, &rows, figures.gap_nm).map_err(Refusal::Edge)? {
                continue;
            }
            let place = named(found.bbox).map_err(Refusal::Named)?;
            let (b, at) = (marker.bbox, found.bbox);
            let w = i128::from;
            let beside = (w(at.x0) - w(b.x1)).max(w(b.x0) - w(at.x1)).max(0)
                >= (w(at.y0) - w(b.y1)).max(w(b.y0) - w(at.y1)).max(0);
            let column = if beside {
                ", or a guard ring around the channel's rows, `ring(...)`, whose column \
                 stands between them"
            } else {
                ""
            };
            let row = if place.is_empty() {
                ",".to_owned()
            } else {
                format!(", in row {},", repr(&place))
            };
            problems.push(format!(
                "{cell}: the channel at {at}{row} is {near} um from the {layer} at {b}, \
                 {width} x {height} um, with no contacted substrate tie across the space \
                 between them, along the channel's side and {gap} um past each end, with \
                 gaps of {gap} um at most ({rule}): state {tap} between them{column}, or \
                 keep the channel's diffusion {reach} um from the marker",
                near = format_g(near / 1000.0),
                layer = marker.layer,
                width = format_g(true_divide_wide(wide(b.x0, b.x1), 1000)),
                height = format_g(true_divide_wide(wide(b.y0, b.y1), 1000)),
                gap = um(figures.gap_nm),
                rule = marker.rule,
                reach = um(figures.reach_nm),
            ));
        }
    }
    Ok(problems)
}

#[cfg(test)]
#[path = "intervening_rows_tests.rs"]
mod tests;
