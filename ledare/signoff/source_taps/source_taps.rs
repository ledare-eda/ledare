//! The source's distance to its taps' geometry, as source_taps.py holds it
//! (proposals/layout_in_rust.md, step 15f), which source_taps.py calls
//! through the sign-off report's extension, `ledare.signoff._report`: the
//! cell's taps under their implants and wells (`taps_of`), each source's
//! nearest tap (`nearest`), the fingers of each recorded row
//! (`partitioned`) and each source's region (`source_edges`), and whether
//! a row or a tap drawn again is what the cell drew (`Drawing::held`).
//!
//! source_taps.py keeps the rest: the rows and the taps drawn again as the
//! rows draw them, through the rows' crate as its Python calls it
//! (`redrawing`, `mos.tap_row`), so that each is drawn, and refused, as
//! the Python drew it; the regions of the taps (`taps.Distances`); and the
//! findings' words. Each kernel finds what meets what by the crate
//! `meeting`'s sweep, or, where many queries come one at a time, a row's
//! runs and the holdings of a part's drawing, of rectangles packed once
//! (`Boxes`), so that a cell of many fingers, taps and shapes costs their
//! counts and the pairs that meet, not their product
//! (`each_tap_reads_the_implants_over_it`,
//! `each_source_finds_its_nearest_tap`, `each_row_reads_its_own_fingers`,
//! `each_shape_reads_the_drawing_near_it`).

use std::collections::HashMap;

use geometry::Rect;
use num_bigint::BigUint;

/// A name, a layer's, as Python's text as "surrogatepass" writes it.
pub type Text = Vec<u8>;

/// Whether each of `rects` overlaps one of `over`, each read until it
/// does, as the Python's `any` stopped there.
fn overlapped(rects: &[Rect], over: &[Rect]) -> Vec<bool> {
    let mut found = vec![false; rects.len()];
    counted(meeting::each_taking(rects, over, 0, |i, k| {
        counted(1);
        found[i] = rects[i].overlaps(&over[k]);
        found[i]
    }));
    found
}

/// The taps of `taps`, by their places, as the tap distance reads them
/// (layout/taps/taps.py): under `pplus` and in no `nwell`, or under
/// `nplus` and in an `nwell` (source_taps.py's `_taps`).
pub fn taps_of(taps: &[Rect], pplus: &[Rect], nplus: &[Rect], nwell: &[Rect]) -> Vec<usize> {
    let (p, n, well) = (
        overlapped(taps, pplus),
        overlapped(taps, nplus),
        overlapped(taps, nwell),
    );
    (0..taps.len())
        .filter(|&i| (p[i] && !well[i]) || (n[i] && well[i]))
        .collect()
}

/// The float of Python's `Rect.distance`: the square root of its square's
/// float, as `_core` gives it, of a square past 128 bits its exact int's.
fn distance(a: &Rect, b: &Rect) -> f64 {
    a.distance(b).unwrap_or_else(|| {
        let (dx, dy) = a.gaps(b);
        let square = BigUint::from(dx).pow(2) + BigUint::from(dy).pow(2);
        signoff_exact::to_f64(&square).sqrt()
    })
}

/// Of each query, a source's region and the group of taps that its
/// region holds, the nearest of the group, by its place in it: Python's
/// `min` of `Rect.distance`, its float, the first of the nearest in the
/// group's order. A query's taps are those within a reach of it, the reach
/// widened until the nearest found stands well within it, short of what a
/// float's rounding may take off a farther tap's distance. A query of an
/// empty group has none, `usize::MAX`.
pub fn nearest(queries: &[(Rect, usize)], groups: &[Vec<Rect>]) -> Vec<usize> {
    let mut found: Vec<Option<(f64, usize)>> = vec![None; queries.len()];
    let mut open: Vec<usize> = (0..queries.len())
        .filter(|&q| !groups[queries[q].1].is_empty())
        .collect();
    let mut reach: i128 = 1024;
    while !open.is_empty() {
        // Past every coordinate's reach, every tap is read.
        let everywhere = reach > (1i128 << 66);
        let mut by_group: HashMap<usize, Vec<usize>> = HashMap::new();
        for &q in &open {
            by_group.entry(queries[q].1).or_default().push(q);
        }
        for (group, asked) in by_group {
            let taps = &groups[group];
            let regions: Vec<Rect> = asked.iter().map(|&q| queries[q].0).collect();
            counted(meeting::each(&regions, taps, reach, |i, k| {
                counted(1);
                let q = asked[i];
                let d = distance(&queries[q].0, &taps[k]);
                if found[q].is_none_or(|(best, at)| d < best || (d == best && k < at)) {
                    found[q] = Some((d, k));
                }
            }));
        }
        let safe = reach as f64 * (1.0 - 1.0 / (1u64 << 40) as f64) - 8.0;
        open.retain(|&q| !everywhere && found[q].is_none_or(|(best, _)| best >= safe));
        for &q in &open {
            found[q] = None;
        }
        reach *= 4;
    }
    found
        .into_iter()
        .map(|f| f.map_or(usize::MAX, |(_, k)| k))
        .collect()
}

/// Of `fingers`' channels, those that each of `actives`, the recorded
/// rows' diffusion where it stands, holds, in their order, each finger the
/// first's that holds it, as the Python took each row's from those left;
/// and those that none holds, in their order (source_taps.py's
/// `partitioned`).
pub fn partitioned(actives: &[Rect], channels: &[Rect]) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut first: Vec<usize> = vec![usize::MAX; channels.len()];
    counted(meeting::each(channels, actives, 0, |f, a| {
        counted(1);
        if a < first[f] && actives[a].contains(&channels[f]) {
            first[f] = a;
        }
    }));
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); actives.len()];
    let mut left = Vec::new();
    for (f, &a) in first.iter().enumerate() {
        if a == usize::MAX {
            left.push(f);
        } else {
            rows[a].push(f);
        }
    }
    (rows, left)
}

/// A finger as its source's region reads it: its channel, its run of
/// diffusion, whether its gate runs along y, and whether its source is on
/// its low side, left of a gate along y, below one along x.
pub type Finger = (Rect, Rect, bool, bool);

/// How many boxes a node of `Boxes` holds, a leaf's rectangles or a
/// node's children.
const FAN: usize = 16;

/// Rectangles packed once into a tree of boxes, sorted into slices by
/// their centres' x and each slice by their centres' y, sixteen to a box
/// (a sort-tile-recursive R-tree), so that each of many queries reads the
/// boxes that meet it and their rectangles, however large the rectangles
/// are, and none is built again for a query. Built and read by loops
/// alone, no recursion.
struct Boxes {
    rects: Vec<Rect>,
    /// The rectangles' places, in the leaves' order.
    order: Vec<usize>,
    /// The boxes, the leaves first, each its bound and the range of the
    /// level below that it holds, of `order` for a leaf.
    levels: Vec<Vec<(Rect, usize, usize)>>,
}

/// Whether `a` and `b` meet, edges included.
fn meet(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

/// `items`, boxes, in the order that packs them, each slice of them by
/// their centres' x sorted by their centres' y.
fn packed<T>(items: &mut [T], bound: impl Fn(&T) -> Rect) {
    let centre = |r: Rect, x: bool| {
        if x {
            i128::from(r.x0) + i128::from(r.x1)
        } else {
            i128::from(r.y0) + i128::from(r.y1)
        }
    };
    items.sort_by_key(|item| centre(bound(item), true));
    let leaves = items.len().div_ceil(FAN);
    let slices = (leaves as f64).sqrt().ceil().max(1.0) as usize;
    for slice in items.chunks_mut(slices * FAN) {
        slice.sort_by_key(|item| centre(bound(item), false));
    }
}

impl Boxes {
    fn new(rects: Vec<Rect>) -> Boxes {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        packed(&mut order, |&k| rects[k]);
        let bound = |range: &[Rect]| Rect::bounding(range.iter().copied());
        let mut level: Vec<(Rect, usize, usize)> = Vec::new();
        for start in (0..order.len()).step_by(FAN) {
            let end = (start + FAN).min(order.len());
            let held: Vec<Rect> = order[start..end].iter().map(|&k| rects[k]).collect();
            if let Some(b) = bound(&held) {
                level.push((b, start, end));
            }
        }
        let mut levels = Vec::new();
        while level.len() > FAN {
            packed(&mut level, |node| node.0);
            let mut above = Vec::new();
            for start in (0..level.len()).step_by(FAN) {
                let end = (start + FAN).min(level.len());
                let held: Vec<Rect> = level[start..end].iter().map(|node| node.0).collect();
                if let Some(b) = bound(&held) {
                    above.push((b, start, end));
                }
            }
            levels.push(level);
            level = above;
        }
        levels.push(level);
        Boxes {
            rects,
            order,
            levels,
        }
    }

    /// The places of the rectangles that meet `around`, edges included, in
    /// their order.
    fn meeting(&self, around: &Rect) -> Vec<usize> {
        let mut found = Vec::new();
        let top = self.levels.len() - 1;
        let mut open: Vec<(usize, usize)> = (0..self.levels[top].len()).map(|k| (top, k)).collect();
        while let Some((level, k)) = open.pop() {
            count();
            let (b, start, end) = self.levels[level][k];
            if !meet(&b, around) {
                continue;
            }
            if level > 0 {
                open.extend((start..end).map(|child| (level - 1, child)));
                continue;
            }
            for &item in &self.order[start..end] {
                count();
                if meet(&self.rects[item], around) {
                    found.push(item);
                }
            }
        }
        found.sort_unstable();
        found
    }
}

/// Each finger's source's region, of the fingers of one row, `fingers`,
/// as its edges, for the Python's `Rect` to make: across its channel,
/// from its gate to the nearest gate of the row in its run on its
/// source's side, or to the run's end (source_taps.py's
/// `_source_region`). A run at a time, the gates that overlap it, read of
/// the channels packed once (`Boxes`), their edges along its axis sorted,
/// each source's nearest found by a search of them, so that a run costs
/// its gates and their logarithm, and only a run's edges are held at once
/// (`a_long_row_reads_its_gates_once`, `runs_apart_hold_their_own_edges`,
/// `runs_apart_read_their_own_gates`).
pub fn source_edges(fingers: &[Finger]) -> Vec<[i64; 4]> {
    let mut out = vec![[0; 4]; fingers.len()];
    let channels = Boxes::new(fingers.iter().map(|finger| finger.0).collect());
    let mut by_run: HashMap<(Rect, bool), Vec<usize>> = HashMap::new();
    let mut order: Vec<(Rect, bool)> = Vec::new();
    for (f, finger) in fingers.iter().enumerate() {
        by_run
            .entry((finger.1, finger.2))
            .or_insert_with(|| {
                order.push((finger.1, finger.2));
                Vec::new()
            })
            .push(f);
    }
    for key in order {
        let (run, along_y) = key;
        let mut ends: Vec<i64> = Vec::new();
        let mut starts: Vec<i64> = Vec::new();
        for k in channels.meeting(&run) {
            let channel = &fingers[k].0;
            if channel.overlaps(&run) {
                let (low, high) = if along_y {
                    (channel.x0, channel.x1)
                } else {
                    (channel.y0, channel.y1)
                };
                ends.push(high);
                starts.push(low);
            }
        }
        allocated(ends.len() + starts.len());
        ends.sort_unstable();
        starts.sort_unstable();
        for &f in &by_run[&key] {
            let (channel, _, _, low_side) = fingers[f];
            let (c0, c1) = if along_y {
                (channel.x0, channel.x1)
            } else {
                (channel.y0, channel.y1)
            };
            let (r0, r1) = if along_y {
                (run.x0, run.x1)
            } else {
                (run.y0, run.y1)
            };
            // Another gate's: its own ends past its start and starts before
            // its end, so that no finger's edge is its own.
            let edge = if low_side {
                let k = ends.partition_point(|&e| e <= c0);
                if k > 0 { ends[k - 1] } else { r0 }
            } else {
                let k = starts.partition_point(|&s| s < c1);
                starts.get(k).copied().unwrap_or(r1)
            };
            out[f] = match (along_y, low_side) {
                (true, true) => [edge, channel.y0, channel.x0, channel.y1],
                (true, false) => [channel.x1, channel.y0, edge, channel.y1],
                (false, true) => [channel.x0, edge, channel.x1, channel.y0],
                (false, false) => [channel.x0, channel.y1, channel.x1, edge],
            };
        }
    }
    out
}

/// What a part of the drawing drew, its own shapes by layer, to hold a row
/// or a tap drawn again to it (source_taps.py's `_Part.drawn` and
/// `_held`). Each layer's shapes are packed once, as the part is made
/// (`Boxes`), and each holding reads of its layers' the shapes that meet
/// the shapes drawn again, so that it costs those and their boxes, never
/// the layer's every shape, and a large shape no more than a small one
/// (`a_huge_shape_costs_its_count`, `many_holdings_read_their_own_shapes`).
pub struct Drawing {
    layers: HashMap<Text, Boxes>,
}

/// Why a row or a tap drawn again isn't the cell's: a layer held exactly
/// that isn't, or a shape of another layer that isn't all drawn, by its
/// layer and its rectangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    Exact(Text),
    Undrawn(Text, Rect),
}

impl Drawing {
    pub fn new(drawn: Vec<(Text, Vec<Rect>)>) -> Drawing {
        Drawing {
            layers: drawn
                .into_iter()
                .map(|(layer, rects)| (layer, Boxes::new(rects)))
                .collect(),
        }
    }

    fn of(&self, layer: &[u8]) -> &[Rect] {
        self.layers
            .get(layer)
            .map_or(&[], |boxes| boxes.rects.as_slice())
    }

    /// Of each of `rects`, the drawing's shapes of `layer` that meet it,
    /// edges included, by their places, in the drawing's order.
    fn meeting(&self, layer: &[u8], rects: &[Rect]) -> Vec<Vec<usize>> {
        let Some(boxes) = self.layers.get(layer) else {
            return vec![Vec::new(); rects.len()];
        };
        rects.iter().map(|r| boxes.meeting(r)).collect()
    }

    /// Whether `shapes`, a row's or a tap's drawn again, are the drawing's:
    /// on each layer of `exact`, its shapes there the drawing's, no more and
    /// no fewer, of diffusion each that the drawing draws joined to them, of
    /// another layer each within their bound; and every other shape within
    /// what the drawing drew on its layer. Each way that they aren't, in the
    /// Python's order.
    pub fn held(&self, shapes: &[(Text, Rect)], exact: &[Text]) -> Vec<Wrong> {
        let covered = |r: &Rect, by: &[Rect]| {
            geometry::covered::<()>(r, by.iter().map(|b| Ok(*b))).unwrap_or(false)
        };
        let mut wrong = Vec::new();
        for layer in exact {
            let ours: Vec<Rect> = shapes
                .iter()
                .filter(|(l, _)| l == layer)
                .map(|(_, r)| *r)
                .collect();
            let Some(bound) = Rect::bounding(ours.iter().copied()) else {
                continue;
            };
            let drawn = self.of(layer);
            // Each once, in the drawing's order, as the Python's filter
            // read them.
            let mut theirs: Vec<usize> = if layer.as_slice() == b"diff" {
                let near = self.meeting(layer, &ours);
                near.into_iter()
                    .zip(&ours)
                    .flat_map(|(ks, o)| ks.into_iter().filter(move |&k| drawn[k].touches(o)))
                    .collect()
            } else {
                self.meeting(layer, &[bound])
                    .remove(0)
                    .into_iter()
                    .filter(|&k| bound.contains(&drawn[k]))
                    .collect()
            };
            theirs.sort_unstable();
            theirs.dedup();
            let theirs: Vec<Rect> = theirs.into_iter().map(|k| drawn[k]).collect();
            if !(ours.iter().all(|r| covered(r, &theirs))
                && theirs.iter().all(|r| covered(r, &ours)))
            {
                wrong.push(Wrong::Exact(layer.clone()));
            }
        }
        // The other shapes, each layer's at once, in their order.
        let mut by_layer: HashMap<&[u8], Vec<usize>> = HashMap::new();
        for (k, (layer, _)) in shapes.iter().enumerate() {
            if !exact.contains(layer) {
                by_layer.entry(layer.as_slice()).or_default().push(k);
            }
        }
        let mut undrawn = vec![false; shapes.len()];
        for (layer, held) in by_layer {
            let rects: Vec<Rect> = held.iter().map(|&k| shapes[k].1).collect();
            let drawn = self.of(layer);
            for (i, near) in self.meeting(layer, &rects).into_iter().enumerate() {
                let theirs: Vec<Rect> = near
                    .into_iter()
                    .map(|k| drawn[k])
                    .filter(|r| r.overlaps(&rects[i]))
                    .collect();
                undrawn[held[i]] = !covered(&rects[i], &theirs);
            }
        }
        for (k, (layer, rect)) in shapes.iter().enumerate() {
            if undrawn[k] {
                wrong.push(Wrong::Undrawn(layer.clone(), *rect));
            }
        }
        wrong
    }
}

#[cfg(test)]
thread_local! {
    /// How many pairs the sweeps handed over, their steps, and the shapes
    /// of the drawing read near a shape, for the count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The most edges of a run held at once, for
    /// `runs_apart_hold_their_own_edges`.
    static ALLOCATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg_attr(not(test), allow(unused_variables))]
fn allocated(edges: usize) {
    #[cfg(test)]
    ALLOCATED.with(|c| c.set(c.get().max(edges)));
}

fn count() {
    counted(1);
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

#[cfg(test)]
#[path = "source_taps_tests.rs"]
mod tests;
