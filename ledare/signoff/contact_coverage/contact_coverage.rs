// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The contact coverage's check of a finished cell: how far a source or a
//! drain, and a conductor that the PDK names, run without a contact, in the
//! sign-off report's findings (docs/proposals/done/signoff.md, "Guidelines with
//! a figure"). The sign-off program runs it on a cell's shapes (signoff/cells,
//! `Cells::contact_coverage`); its tests of cells read this package's fixtures
//! (contact_coverage_fixtures_test.rs; proposals/done/layout_in_rust.md, step 15j).
//!
//! SKY130's licon.12 bounds a source or drain's width without a licon, 5.7 um,
//! and li.2 a stretch of li without a licon or an mcon, 10 times its width,
//! guidelines that no deck checks (NC). The check reads the cell flat, its
//! children's shapes with its own, each net's shapes on a layer as runs
//! (`runs`): a stretch of a shape along its axis that no cut reaches, between
//! two cuts or from an end to the nearest, goes on into each shape of the net
//! that touches it where no cut reaches the touch, so that a chain of shapes,
//! an L of li, say, is measured from its nearest cut, through every shape of it
//! without one; a run's figure is its longest path:
//!
//! - a source or drain is a `diff` shape with a net, as a channel is one
//!   without (cell.proto), its axis along its gate, the axis of its side that a
//!   channel touches, or its longer side where none does, and its cuts those to
//!   diffusion (a cut whose `below` names `diff`); its run's length counts;
//! - a conductor's shape's axis is its longer side, and its cuts those to it
//!   from below or from above; its run's squares count, each piece's length
//!   over its shape's shorter side.
//!
//! So a shape that no cut reaches is wholly a run, with those that it touches.
//! An item is a net and a layer, the net as the cell names it, a placed block's
//! port by the net that its instance joins it to and its other nets by their
//! path (`cell.Nets`), as the electromigration check names its items ("vdd:
//! diff", "X1/mid: li"), each the worst of its shapes on the layer. Each item
//! that falls short is a finding, worst first, or, where none does, the one
//! that comes nearest, of each of the figures; or, where the figures are
//! Ledare's estimate, every item, so that a block's own figure in its place
//! holds each. The descriptor's answer says what it holds them to: its figures
//! (`limits`), the sources' and drains', and each conductor's that it names,
//! none in Ledare's estimate for a PDK without local interconnect; a hazard
//! that a deck answers is DRC's, and one that is unchecked the report lists
//! without a finding.
//!
//! GF180MCU's DMF.4, a guideline that no deck checks, ranks a column of
//! contacts across a source or drain region best and a contact at its corner
//! worst, and its DFM.10 warns that a corner contact raises a drain's
//! resistance, without a figure; Ledare estimates one in DMF.4's form, the
//! sources' and drains' alone (the PDK's estimates file), which the
//! sign-off checks' action fills the answer from
//! (ledare/pdk/check_estimates.py).
//!
//! The caller, the sign-off program's cells (`signoff_cells::Cells`,
//! signoff/cells/cells.rs), gives each layer that it holds (`Layer`), read of
//! the cells' message: its items, each a net and the layer as the cells' tree's
//! `Nets` name it, with its shapes, the layer's cuts, and, of the sources and
//! drains, the channels, whose sides say a shape's axis. The cuts over each
//! shape and the channels beside a source or drain are found by the crate
//! `meeting`'s sweep, once a layer, each shape's cuts merged as they come, and
//! the shapes that touch by a sweep of each item's alone, so that a layer of
//! many shapes, nets and cuts costs their counts and the pairs that meet within
//! a net, not their product (`each_shape_reads_the_cuts_over_it`,
//! `nets_apart_are_swept_apart`). A run's widest stretch is the longest of its
//! shortest paths, from each of its nodes, as the Python found it, each
//! search's storage its run's (`a_searchs_storage_is_its_runs`).
//!
//! The arithmetic is Python's, which mixed its ints and floats: a place along a
//! shape is a coordinate, an int, or a midpoint, a float, each a half-integer,
//! which `Num` holds as Python held it and compares exactly by its doubled
//! value; a difference of two ints is an int, and of any other a float, as
//! Python subtracted them. Names are the message's UTF-8 text.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, HashMap};

use geometry::Rect;
use python_format::true_divide_wide;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "contact_coverage";

/// A number as Python held it: an int, or a float, alongside its exact
/// doubled integer value in half-nanometres (`2 * value`) when exact.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Num {
    Int(i128),
    Float(f64, i128),
}

impl Num {
    /// Twice the value, matching Python's float rounding for key comparisons.
    fn key(self) -> i128 {
        match self {
            Num::Int(n) => 2 * n,
            Num::Float(f, _) => (2.0 * f) as i128,
        }
    }

    /// Exact doubled value in half-nanometres (`2 * value`).
    fn half_nm(self) -> i128 {
        match self {
            Num::Int(n) => 2 * n,
            Num::Float(_, half) => half,
        }
    }

    /// Its float, as Python makes one of an int: the nearest, ties to even.
    fn float(self) -> f64 {
        match self {
            Num::Int(n) => n as f64,
            Num::Float(f, _) => f,
        }
    }

    fn minus(self, other: Num) -> Num {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => Num::Int(a - b),
            _ => Num::Float(
                self.float() - other.float(),
                self.half_nm() - other.half_nm(),
            ),
        }
    }

    fn plus(self, other: Num) -> Num {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => Num::Int(a + b),
            _ => Num::Float(
                self.float() + other.float(),
                self.half_nm() + other.half_nm(),
            ),
        }
    }

    /// Over `by`, a width, an int but 0, as Python divides.
    fn over(self, by: i128) -> f64 {
        match self {
            Num::Int(n) => true_divide_wide(n, by),
            Num::Float(f, _) => f / by as f64,
        }
    }
}

/// The widest stretch of a run of touching shapes of one net and layer
/// that no cut reaches, along their axes, in nm and in squares, and where
/// its middle is (the contact coverage's Python's `Run`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub length: f64,
    pub squares: f64,
    pub x: f64,
    pub y: f64,
}

/// A layer that the check holds, as the cells give it: its
/// items, each with its shapes, in their order; its cuts; the channels,
/// for the sources and drains, whose sides give a shape's axis, else None,
/// a shape's axis its longer side's; and whether a run counts squares,
/// else its length.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub items: Vec<(String, Vec<Rect>)>,
    pub cuts: Vec<Rect>,
    pub channels: Option<Vec<Rect>>,
    pub by_squares: bool,
}

/// What `channel` says of a source or drain's gate, beside `shape`: along
/// y where it is beside its left or right side, along x where beside its
/// bottom or top; None where it is beside neither.
fn gate_beside(shape: &Rect, c: &Rect) -> Option<bool> {
    let beside_y = c.y0 < shape.y1 && shape.y0 < c.y1;
    let beside_x = c.x0 < shape.x1 && shape.x0 < c.x1;
    if beside_y && (c.x1 == shape.x0 || c.x0 == shape.x1) {
        return Some(true);
    }
    if beside_x && (c.y1 == shape.y0 || c.y0 == shape.y1) {
        return Some(false);
    }
    None
}

/// One connected uncontacted run of an item, with its exact doubled span in
/// half-nanometres (`span_half_nm`), participating shape indices (into the
/// item's rectangle slice), its own uncontacted axis-clipped sub-rectangles
/// (`segments`), its delimiting cut rectangles (`cuts`), its beside channel
/// rectangles (`channels`), and its single holder across all participating
/// shapes, overlapping cuts, and beside channels, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailedRun {
    pub run: Run,
    pub span_half_nm: i64,
    pub shapes: Vec<usize>,
    pub segments: Vec<Rect>,
    pub cuts: Vec<Rect>,
    pub channels: Vec<Rect>,
    pub holder: Option<usize>,
}

/// One merged contacted interval along a shape's axis, plus the cut rectangles
/// that achieve its lower (`start_cuts`) and upper (`end_cuts`) endpoints.
#[derive(Clone, Debug)]
struct Span {
    start: i128,
    end: i128,
    start_cuts: Vec<Rect>,
    end_cuts: Vec<Rect>,
}

/// One measured item with its widest run (for top-level `SignoffFinding`) and
/// all its connected runs (for `SignoffFinding.parts`).
#[derive(Clone, Debug, PartialEq)]
pub struct MeasuredItem {
    pub item: String,
    pub widest: Run,
    pub value: f64,
    pub runs: Vec<DetailedRun>,
}

/// Optional parallel holder indices for [`measured_runs`].
#[derive(Clone, Debug, Default)]
pub struct Holders {
    /// Parallel to `Layer.items`: each inner slice parallel to that item's shapes.
    pub items: Vec<Vec<Option<usize>>>,
    /// Parallel to `Layer.cuts`.
    pub cuts: Vec<Option<usize>>,
    /// Parallel to `Layer.channels` when present.
    pub channels: Option<Vec<Option<usize>>>,
}

/// Whether each source or drain's gate runs along y: of `channels`, the
/// first in their order beside one of its sides says so (`gate_beside`),
/// as the Python's loop stopped at it; else its longer side's axis. Each
/// shape keeps the first that the sweep has found so far, not every pair.
/// When `holders` is given, also marks `crossed[i] = true` whenever any beside
/// channel belongs to a different holder than shape `i`.
#[cfg(test)]
fn gates_along_y(shapes: &[Rect], channels: &[Rect]) -> Vec<bool> {
    gates_along_y_with_holders(shapes, channels, None, None, None, None)
}

fn gates_along_y_with_holders(
    shapes: &[Rect],
    channels: &[Rect],
    shape_holders: Option<&[Option<usize>]>,
    channel_holders: Option<&[Option<usize>]>,
    crossed: Option<&mut [bool]>,
    mut beside_out: Option<&mut [Vec<Rect>]>,
) -> Vec<bool> {
    let mut first: Vec<Option<(usize, bool)>> = vec![None; shapes.len()];
    let mut crossed = crossed;
    let collect_beside = beside_out.is_some();
    counted(meeting::each(shapes, channels, 0, |i, k| {
        counted(1);
        let already_earlier = first[i].is_some_and(|(held, _)| held < k);
        let check_holder = match (shape_holders, channel_holders) {
            (Some(sh), Some(ch)) => sh[i].is_some() && ch.get(k).copied().flatten() != sh[i],
            _ => false,
        };
        if already_earlier && !check_holder && !collect_beside {
            return;
        }
        if let Some(along_y) = gate_beside(&shapes[i], &channels[k]) {
            if let Some(out) = beside_out.as_deref_mut() {
                out[i].push(channels[k]);
            }
            if check_holder && let Some(flags) = crossed.as_deref_mut() {
                flags[i] = true;
            }
            if !already_earlier {
                kept();
                first[i] = Some((k, along_y));
            }
        }
    }));
    shapes
        .iter()
        .zip(first)
        .map(|(shape, first)| match first {
            Some((_, along_y)) => along_y,
            None => {
                let (width, height) = shape.spans();
                height >= width
            }
        })
        .collect()
}

/// The stretches along each of `shapes` that `cuts` reach, each shape's
/// merged, in order, clamped to it, along its axis, `along_y`: of the cuts
/// that overlap it, found by the sweep, merged as they come, so that a
/// shape under many cuts holds their union, not each. When holder slices are
/// given, also marks `crossed[i] = true` if any cut overlapping shape `i`
/// belongs to a different holder.
fn spans_of(
    shapes: &[Rect],
    cuts: &[Rect],
    along_y: &[bool],
    shape_holders: Option<&[Option<usize>]>,
    cut_holders: Option<&[Option<usize>]>,
    crossed: Option<&mut [bool]>,
) -> Vec<Vec<Span>> {
    let axis = |i: usize, r: &Rect| -> (i128, i128) {
        if along_y[i] {
            (i128::from(r.y0), i128::from(r.y1))
        } else {
            (i128::from(r.x0), i128::from(r.x1))
        }
    };
    let mut spans: Vec<Vec<Span>> = vec![Vec::new(); shapes.len()];
    let mut merged: Vec<usize> = vec![0; shapes.len()];
    let mut crossed = crossed;
    counted(meeting::each(shapes, cuts, 0, |i, k| {
        counted(1);
        if !cuts[k].overlaps(&shapes[i]) {
            return;
        }
        if let (Some(sh), Some(ch), Some(flags)) =
            (shape_holders, cut_holders, crossed.as_deref_mut())
            && sh[i].is_some()
            && ch.get(k).copied().flatten() != sh[i]
        {
            flags[i] = true;
        }
        let (low, high) = axis(i, &shapes[i]);
        let (c0, c1) = axis(i, &cuts[k]);
        let start = c0.max(low);
        let end = c1.min(high);
        spans[i].push(Span {
            start,
            end,
            start_cuts: vec![cuts[k]],
            end_cuts: vec![cuts[k]],
        });
        if spans[i].len() > 2 * merged[i] + 16 {
            merge(&mut spans[i]);
            merged[i] = spans[i].len();
        }
    }));
    for held in &mut spans {
        merge(held);
    }
    spans
}

fn push_unique_rect(into: &mut Vec<Rect>, r: Rect) {
    if !into.contains(&r) {
        into.push(r);
    }
}

/// `spans`, sorted and merged where they overlap or touch, as the Python
/// merged its cuts' stretches: their union, the same in any order, keeping
/// only the cut rectangles achieving each merged span's start and end.
fn merge(spans: &mut Vec<Span>) {
    spans.sort_unstable_by_key(|s| (s.start, s.end));
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans.drain(..) {
        match out.last_mut() {
            Some(last) if span.start <= last.end => {
                if span.start == last.start {
                    for r in span.start_cuts {
                        push_unique_rect(&mut last.start_cuts, r);
                    }
                }
                if span.end > last.end {
                    last.end = span.end;
                    last.end_cuts = span.end_cuts;
                } else if span.end == last.end {
                    for r in span.end_cuts {
                        push_unique_rect(&mut last.end_cuts, r);
                    }
                }
            }
            _ => out.push(span),
        }
    }
    *spans = out;
}

/// Each run of `shapes`, one net's on one layer, that no cut reaches, as
/// the contact coverage's Python's `runs` holds them: `spans` the stretches that the
/// cuts reach, `along_y` each shape's axis. The shapes that touch are found
/// by the sweep, of these shapes alone, and each join kept as it is found,
/// where no cut reaches it, then taken in the Python's order.
fn runs_of(
    shapes: &[Rect],
    spans: &[Vec<Span>],
    along_y: &[bool],
    by_squares: bool,
    effective_holders: Option<&[Option<usize>]>,
    beside_channels: Option<&[Vec<Rect>]>,
) -> Vec<DetailedRun> {
    let axis = |i: usize| -> (i128, i128) {
        let r = &shapes[i];
        if along_y[i] {
            (i128::from(r.y0), i128::from(r.y1))
        } else {
            (i128::from(r.x0), i128::from(r.x1))
        }
    };
    let position = |i: usize, x: f64, x2: i128, y: f64, y2: i128| -> Num {
        let r = &shapes[i];
        let (v, low, high) = if along_y[i] {
            (Num::Float(y, y2), r.y0, r.y1)
        } else {
            (Num::Float(x, x2), r.x0, r.x1)
        };
        let v = if v.key() < 2 * i128::from(low) {
            Num::Int(low.into())
        } else {
            v
        };
        if 2 * i128::from(high) < v.key() {
            Num::Int(high.into())
        } else {
            v
        }
    };
    // Whether a cut's stretch holds `p` within it: the last that starts
    // before it, by a search.
    let reached = |i: usize, p: Num| -> bool {
        counted(1);
        let key = p.key();
        let held = &spans[i];
        let k = held.partition_point(|s| 2 * s.start < key);
        k > 0 && key < 2 * held[k - 1].end
    };
    let mut kept: Vec<((usize, usize), Num, Num)> = Vec::new();
    counted(meeting::each(shapes, shapes, 0, |i, j| {
        counted(1);
        if j >= i || !shapes[i].touches(&shapes[j]) {
            return;
        }
        let (a, b) = (&shapes[i], &shapes[j]);
        let x2 = i128::from(a.x0.max(b.x0)) + i128::from(a.x1.min(b.x1));
        let y2 = i128::from(a.y0.max(b.y0)) + i128::from(a.y1.min(b.y1));
        let x = true_divide_wide(x2, 2);
        let y = true_divide_wide(y2, 2);
        let (pi, pj) = (position(i, x, x2, y, y2), position(j, x, x2, y, y2));
        if !reached(i, pi) && !reached(j, pj) {
            kept.push(((i, j), pi, pj));
        }
    }));
    // In the Python's order, each shape after those before it, so that a
    // place's first made, an int or a float, is kept, as its set kept it.
    kept.sort_unstable_by_key(|&(pair, ..)| pair);
    let mut points: Vec<BTreeMap<i128, Num>> = vec![BTreeMap::new(); shapes.len()];
    let mut joins: Vec<((usize, Num), (usize, Num))> = Vec::with_capacity(kept.len());
    for ((i, j), pi, pj) in kept {
        points[i].entry(pi.key()).or_insert(pi);
        points[j].entry(pj.key()).or_insert(pj);
        joins.push(((i, pi), (j, pj)));
    }
    let mut ids: HashMap<(usize, i128), usize> = HashMap::new();
    let mut place: Vec<(Num, Num)> = Vec::new();
    let mut node_shape: Vec<usize> = Vec::new();
    let mut node_segments: Vec<Vec<Rect>> = Vec::new();
    let mut node_cuts: Vec<Vec<Rect>> = Vec::new();
    let mut edges: Vec<Vec<(usize, Num, f64)>> = Vec::new();
    let mut node = |i: usize,
                    p: Num,
                    place: &mut Vec<(Num, Num)>,
                    node_shape: &mut Vec<usize>,
                    node_segments: &mut Vec<Vec<Rect>>,
                    node_cuts: &mut Vec<Vec<Rect>>,
                    edges: &mut Vec<Vec<_>>| {
        *ids.entry((i, p.key())).or_insert_with(|| {
            let r = &shapes[i];
            let middle = if along_y[i] {
                let m2 = i128::from(r.x0) + i128::from(r.x1);
                Num::Float(true_divide_wide(m2, 2), m2)
            } else {
                let m2 = i128::from(r.y0) + i128::from(r.y1);
                Num::Float(true_divide_wide(m2, 2), m2)
            };
            place.push(if along_y[i] { (middle, p) } else { (p, middle) });
            node_shape.push(i);
            node_segments.push(Vec::new());
            node_cuts.push(Vec::new());
            edges.push(Vec::new());
            place.len() - 1
        })
    };
    let link = |u: usize, v: usize, length: Num, squares: f64, edges: &mut Vec<Vec<_>>| {
        edges[u].push((v, length, squares));
        edges[v].push((u, length, squares));
    };
    for i in 0..shapes.len() {
        let (low, high) = axis(i);
        let r = &shapes[i];
        let (w, h) = r.spans();
        let width = if along_y[i] { w } else { h };
        let mut start = low;
        let mut prev_end_cuts: &[Rect] = &[];
        let shape_spans = &spans[i];
        for idx in 0..=shape_spans.len() {
            let (a, b, next_start_cuts, next_end_cuts) = match shape_spans.get(idx) {
                Some(s) => (
                    s.start,
                    s.end,
                    s.start_cuts.as_slice(),
                    s.end_cuts.as_slice(),
                ),
                None => (high, high, &[][..], &[][..]),
            };
            if a > start {
                let seg = if along_y[i] {
                    Rect {
                        x0: r.x0,
                        y0: i64::try_from(start).expect("within shape"),
                        x1: r.x1,
                        y1: i64::try_from(a).expect("within shape"),
                    }
                } else {
                    Rect {
                        x0: i64::try_from(start).expect("within shape"),
                        y0: r.y0,
                        x1: i64::try_from(a).expect("within shape"),
                        y1: r.y1,
                    }
                };
                let mut stops: BTreeMap<i128, Num> = BTreeMap::new();
                stops.insert(2 * start, Num::Int(start));
                stops.insert(2 * a, Num::Int(a));
                for (&k, &p) in points[i].range(2 * start + 1..2 * a) {
                    stops.entry(k).or_insert(p);
                }
                let stops: Vec<Num> = stops.into_values().collect();
                let mut first_u = None;
                for pair in stops.windows(2) {
                    let (p, q) = (pair[0], pair[1]);
                    let u = node(
                        i,
                        p,
                        &mut place,
                        &mut node_shape,
                        &mut node_segments,
                        &mut node_cuts,
                        &mut edges,
                    );
                    let v = node(
                        i,
                        q,
                        &mut place,
                        &mut node_shape,
                        &mut node_segments,
                        &mut node_cuts,
                        &mut edges,
                    );
                    if first_u.is_none() {
                        first_u = Some(u);
                    }
                    let length = q.minus(p);
                    link(u, v, length, length.over(width), &mut edges);
                }
                if let Some(u) = first_u {
                    node_segments[u].push(seg);
                    for &c in prev_end_cuts {
                        push_unique_rect(&mut node_cuts[u], c);
                    }
                    for &c in next_start_cuts {
                        push_unique_rect(&mut node_cuts[u], c);
                    }
                }
            }
            if b > start {
                start = b;
                prev_end_cuts = next_end_cuts;
            }
        }
    }
    for ((i, pi), (j, pj)) in joins {
        let u = node(
            i,
            pi,
            &mut place,
            &mut node_shape,
            &mut node_segments,
            &mut node_cuts,
            &mut edges,
        );
        let v = node(
            j,
            pj,
            &mut place,
            &mut node_shape,
            &mut node_segments,
            &mut node_cuts,
            &mut edges,
        );
        link(u, v, Num::Float(0.0, 0), 0.0, &mut edges);
    }
    let mut found = Vec::new();
    let mut seen = vec![false; place.len()];
    // Each node's place in its run's part, for a search's storage of the
    // part alone.
    let mut local = vec![usize::MAX; place.len()];
    for first in 0..place.len() {
        if seen[first] {
            continue;
        }
        let mut part = vec![first];
        seen[first] = true;
        let mut queue = vec![first];
        while let Some(u) = queue.pop() {
            for &(v, ..) in &edges[u] {
                if !seen[v] {
                    seen[v] = true;
                    part.push(v);
                    queue.push(v);
                }
            }
        }
        part.sort_unstable();
        for (k, &u) in part.iter().enumerate() {
            local[u] = k;
        }
        let mut best = (-1.0, 0.0, 0i128, 0.0, first, first);
        for &u in &part {
            for (v, length, length_half, squares) in
                farthest(u, &edges, &local, part.len(), by_squares)
            {
                let key = if by_squares { squares } else { length };
                if key > best.0 {
                    best = (key, length, length_half, squares, u, v);
                }
            }
        }
        let (_, length, length_half, squares, u, v) = best;
        let ((xu, yu), (xv, yv)) = (place[u], place[v]);
        let half = |n: Num| match n {
            Num::Int(n) => true_divide_wide(n, 2),
            Num::Float(f, _) => f / 2.0,
        };
        let mut participating: Vec<usize> = part.iter().map(|&n| node_shape[n]).collect();
        participating.sort_unstable();
        participating.dedup();
        let mut segments: Vec<Rect> = Vec::new();
        let mut cuts: Vec<Rect> = Vec::new();
        for &n in &part {
            segments.extend_from_slice(&node_segments[n]);
            cuts.extend_from_slice(&node_cuts[n]);
        }
        let mut channels: Vec<Rect> = Vec::new();
        if let Some(beside) = beside_channels {
            for &s in &participating {
                channels.extend_from_slice(&beside[s]);
            }
        }
        let holder = effective_holders.and_then(|eh| {
            let first_h = eh.get(*participating.first()?).copied().flatten()?;
            participating
                .iter()
                .all(|&s| eh.get(s).copied().flatten() == Some(first_h))
                .then_some(first_h)
        });
        found.push(DetailedRun {
            run: Run {
                length,
                squares,
                x: half(xu.plus(xv)),
                y: half(yu.plus(yv)),
            },
            span_half_nm: i64::try_from(length_half).unwrap_or(i64::MAX),
            shapes: participating,
            segments,
            cuts,
            channels,
            holder,
        });
    }
    found
}

/// A float that orders as Python's do, of which none here is NaN.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ordered(f64);

impl Eq for Ordered {}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.partial_cmp(&other.0).unwrap_or(Ordering::Equal)
    }
}

/// Each node's length and squares from `start` along its shortest path,
/// in squares where `by_squares`, else in length, in its run of `edges`,
/// in the order that Python's heap settled them; `local` each node's place
/// among its run's `nodes`, which its storage holds alone.
fn farthest(
    start: usize,
    edges: &[Vec<(usize, Num, f64)>],
    local: &[usize],
    nodes: usize,
    by_squares: bool,
) -> Vec<(usize, f64, i128, f64)> {
    let mut done: Vec<(usize, f64, i128, f64)> = Vec::new();
    allocated(nodes);
    let mut settled = vec![false; nodes];
    let mut queue = BinaryHeap::new();
    queue.push(Reverse((
        Ordered(0.0),
        Ordered(0.0),
        Ordered(0.0),
        start,
        0i128,
    )));
    while let Some(Reverse((_, Ordered(length), Ordered(squares), u, length_half))) = queue.pop() {
        if std::mem::replace(&mut settled[local[u]], true) {
            continue;
        }
        done.push((u, length, length_half, squares));
        for &(v, dl, ds) in &edges[u] {
            counted(1);
            if !settled[local[v]] {
                let (l, s) = (length + dl.float(), squares + ds);
                let l_half = length_half + dl.half_nm();
                let key = if by_squares { s } else { l };
                queue.push(Reverse((Ordered(key), Ordered(l), Ordered(s), v, l_half)));
            }
        }
    }
    done
}

/// Each run of `shapes`, one net's on one layer, that no cut of `cuts`
/// reaches, along each shape's axis, `along_y`: the contact coverage's Python's
/// `runs`.
pub fn runs(shapes: &[Rect], cuts: &[Rect], along_y: &[bool], by_squares: bool) -> Vec<Run> {
    let spans = spans_of(shapes, cuts, along_y, None, None, None);
    runs_of(shapes, &spans, along_y, by_squares, None, None)
        .into_iter()
        .map(|d| d.run)
        .collect()
}

/// Each item of `layer`, in their order, that has a run, with its widest,
/// the first of the widest, and its value, the run's length in um or its
/// squares, as the contact coverage's Python's `_measure` measured them, which its
/// `_ranked` ranks. The cuts over the layer's shapes and the channels
/// beside them are found in one sweep each; the shapes that touch, an
/// item's alone.
pub fn measured(layer: &Layer) -> Vec<(String, Run, f64)> {
    measured_runs(layer, None)
        .into_iter()
        .map(|m| (m.item, m.widest, m.value))
        .collect()
}

/// As [`measured`], returning every connected run of each measured item with
/// its participating shape indices and single holder attribution.
pub fn measured_runs(layer: &Layer, holders: Option<&Holders>) -> Vec<MeasuredItem> {
    let shapes: Vec<Rect> = layer
        .items
        .iter()
        .flat_map(|(_, rects)| rects.iter().copied())
        .collect();
    let flat_holders: Option<Vec<Option<usize>>> = holders.map(|h| {
        h.items
            .iter()
            .flat_map(|item_h| item_h.iter().copied())
            .collect()
    });
    let mut crossed: Option<Vec<bool>> = flat_holders.as_ref().map(|h| vec![false; h.len()]);
    let mut beside_channels: Option<Vec<Vec<Rect>>> =
        (holders.is_some() && layer.channels.is_some()).then(|| vec![Vec::new(); shapes.len()]);
    let along_y: Vec<bool> = match &layer.channels {
        Some(channels) => gates_along_y_with_holders(
            &shapes,
            channels,
            flat_holders.as_deref(),
            holders.and_then(|h| h.channels.as_deref()),
            crossed.as_deref_mut(),
            beside_channels.as_deref_mut(),
        ),
        None => shapes
            .iter()
            .map(|r| {
                let (width, height) = r.spans();
                height >= width
            })
            .collect(),
    };
    let spans = spans_of(
        &shapes,
        &layer.cuts,
        &along_y,
        flat_holders.as_deref(),
        holders.map(|h| h.cuts.as_slice()),
        crossed.as_deref_mut(),
    );
    let effective_holders: Option<Vec<Option<usize>>> = match (flat_holders, crossed) {
        (Some(sh), Some(cr)) => Some(
            sh.into_iter()
                .zip(cr)
                .map(|(h, c)| if c { None } else { h })
                .collect(),
        ),
        _ => None,
    };
    let mut measured = Vec::new();
    let mut first = 0;
    for (item, rects) in &layer.items {
        let range = first..first + rects.len();
        first = range.end;
        let found = runs_of(
            rects,
            &spans[range.clone()],
            &along_y[range.clone()],
            layer.by_squares,
            effective_holders.as_deref().map(|eh| &eh[range.clone()]),
            beside_channels.as_deref().map(|bc| &bc[range]),
        );
        // The first of the widest, as Python's `max` keeps it.
        let key = |run: &Run| {
            if layer.by_squares {
                run.squares
            } else {
                run.length
            }
        };
        let mut widest: Option<Run> = None;
        for dr in &found {
            if widest.is_none_or(|w| key(&dr.run) > key(&w)) {
                widest = Some(dr.run);
            }
        }
        if let Some(run) = widest {
            let value = if layer.by_squares {
                run.squares
            } else {
                run.length / 1000.0
            };
            measured.push(MeasuredItem {
                item: item.clone(),
                widest: run,
                value,
                runs: found,
            });
        }
    }
    measured
}

#[cfg(test)]
thread_local! {
    /// How many pairs the sweeps handed over, their steps, and the edges
    /// that a run's paths read, for the count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The most nodes that a search's storage has held, for
    /// `a_searchs_storage_is_its_runs`.
    static ALLOCATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many channels shapes have kept as their gates', for
    /// `a_shape_keeps_its_first_channel`.
    static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn kept() {
    #[cfg(test)]
    KEPT.with(|c| c.set(c.get() + 1));
}

#[cfg_attr(not(test), allow(unused_variables))]
fn allocated(nodes: usize) {
    #[cfg(test)]
    ALLOCATED.with(|c| c.set(c.get().max(nodes)));
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

#[cfg(test)]
#[path = "contact_coverage_tests.rs"]
mod tests;
