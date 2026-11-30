// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of native rows' guard rings: each ring's tap and metal closed
//! around the rows of transistors that it surrounds, its tap of their region's
//! type (`unringed`), and the cell's shapes but for the rings' columns, which
//! the checks that find the rows by their bands read (`without_columns`).
//!
//! The words and orders are the Python's: a ring's and a row's names as
//! Python's `repr` writes them (`shown`, which the caller gives), corners
//! in um, the rings in their order, a
//! row that the native rows don't hold Python's KeyError (`Refusal::Key`)
//! and a ring of no rectangles to bound its ValueError. Where the Python
//! read every implant, well and other shape against every tap, each tap
//! reads those that meet it alone, found by the index's sweep
//! (`index::near`); the tap and m1 are bucketed by net in one pass, and the
//! rings on a net ask of its bucket in one sweep.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::index::{self, near};
use crate::stated_metal::Metal;
use crate::{Refusal, um};
use geometry::{Rect, covered, encloses};

/// A native row as `unringed` reads it: its declaration's name, its
/// diffusion's extent (`active`), and whether it is a row of transistors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub name: &'a str,
    pub active: Rect,
    pub transistors: bool,
}

/// A guard ring as `unringed` reads it (rows/native.py's `NativeRing`):
/// its name, its net, its kind ("ptap" a substrate's p+ tap, any other a
/// well's n+), the rows of taps that it closes, the rows that it
/// surrounds, and its columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring<'a> {
    pub name: &'a str,
    pub net: &'a str,
    pub kind: &'a str,
    pub taps: Vec<&'a str>,
    pub rows: Vec<&'a str>,
    pub columns: Vec<Rect>,
}

/// The rectangles of `shapes` of a layer, in their order.
#[derive(Default)]
struct Layer {
    rects: Vec<Rect>,
}

impl Layer {
    fn of(shapes: &[Metal<'_>], keep: impl Fn(&Metal<'_>) -> bool) -> Layer {
        Layer {
            rects: shapes.iter().filter(|s| keep(s)).map(|s| s.rect).collect(),
        }
    }

    /// For each of `queries`, those of the layer's rectangles that meet
    /// it, edges included, in their order, by the index's sweep.
    fn meets(&self, queries: &[Rect]) -> Vec<Vec<Rect>> {
        (near(queries, &self.rects, 0).into_iter())
            .map(|found| found.into_iter().map(|i| self.rects[i]).collect())
            .collect()
    }
}

/// Whether `found`, of those that meet `rect`, covers it.
fn covers(rect: &Rect, found: &[Rect]) -> bool {
    index::count(found.len());
    covered(rect, found.iter().copied().map(Ok::<_, ()>)).unwrap_or(false)
}

/// Whether one of `found` shares area with `rect`.
fn overlaps(rect: &Rect, found: &[Rect]) -> bool {
    index::count(found.len());
    found.iter().any(|r| rect.overlaps(r))
}

/// How the guard rings `rings`, about the rows `rows`, differ, in the cell's
/// `shapes`, from what their statements state (`declarations.ring`): each
/// ring's tap on its net is closed around the diffusion of every row of
/// transistors that it surrounds, no gap in it even at a corner; is of their
/// region's type, a substrate's p+ tap outside n-wells around NMOS rows, a
/// well's n+ tap in their n-well around PMOS rows, or, for a ring around a
/// ring, the other region's (`NativeRing.kind`); and its metal, `m1` on its
/// net, is closed around them too, on its own, as a ring whose metal is broken
/// where its tap isn't may still be connected around the rest of it. Read from
/// the drawn tap and metal, so that a ring that something broke, or drew over
/// with the other implant or a well, falls short.
///
/// A shape's layer and net are compared with names alone, as the Python
/// compared them, so that one that isn't read is of none. `shown(name)` gives a
/// ring's or a row's name as Python's `repr` writes it; what it raises is the
/// check's.
pub fn unringed<E>(
    shapes: &[Metal<'_>],
    rows: &[Row<'_>],
    rings: &[Ring<'_>],
    shown: &mut dyn FnMut(&str) -> Result<String, E>,
) -> Result<Vec<String>, Refusal<E>> {
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    // By name, the last of a name, as the Python's dict held them.
    let by_name: HashMap<&str, &Row<'_>> = rows.iter().map(|r| (r.name, r)).collect();
    let row = |name: &str| {
        by_name
            .get(name)
            .copied()
            .ok_or_else(|| Refusal::Key(name.to_owned()))
    };
    // Each net's taps and m1, in one pass, and every shape of the implants
    // and wells.
    let mut nets: HashMap<(&str, &str), Layer> = HashMap::new();
    for s in shapes {
        if s.layer_read && s.net_read && (s.layer == "tap" || s.layer == "m1") {
            nets.entry((s.layer, s.net)).or_default().rects.push(s.rect);
        }
    }
    let on = |layer: &'static str| move |s: &Metal<'_>| s.layer_read && s.layer == layer;
    let wells = Layer::of(shapes, on("nwell"));
    let (pplus, nplus) = (
        Layer::of(shapes, on("pplus")),
        Layer::of(shapes, on("nplus")),
    );
    // Each ring's bounds, or what reading them raised, which its turn
    // raises, in the rings' order.
    let bounds: Vec<Result<Rect, Refusal<E>>> = (rings.iter())
        .map(|ring| {
            let mut extent: Vec<Rect> = ring.columns.clone();
            for name in &ring.taps {
                extent.push(row(name)?.active);
            }
            Rect::bounding(extent)
                .ok_or_else(|| Refusal::Value("no rectangles to bound".to_owned()))
        })
        .collect();
    // Each ring's outcome, by net, the rings on a net asking of its tap and
    // m1 by one sweep of a batch of their bounds, each batch's hits held to
    // about the input's size and let go before the next: rings whose
    // bounds all meet all of a net's shapes would else hold every pair at
    // once.
    let mut on_net: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, ring) in rings.iter().enumerate() {
        if bounds[k].is_ok() {
            on_net.entry(ring.net).or_default().push(k);
        }
    }
    let limit = shapes.len() + rings.len();
    let mut outcomes: Vec<Option<Outcome<'_, E>>> = (0..rings.len()).map(|_| None).collect();
    for (net, held) in &on_net {
        let buckets = ["tap", "m1"].map(|layer| nets.get(&(layer, *net)));
        let size: usize = buckets.iter().flatten().map(|b| b.rects.len()).sum();
        for batch in held.chunks((limit / size.max(1)).max(1)) {
            let queries: Vec<Rect> = (batch.iter())
                .filter_map(|&k| bounds[k].as_ref().ok().copied())
                .collect();
            let [taps, metal] = buckets.map(|bucket| match bucket {
                Some(found) => found.meets(&queries),
                None => vec![Vec::new(); queries.len()],
            });
            #[cfg(test)]
            HELD.with(|h| {
                let now: usize = taps.iter().chain(&metal).map(Vec::len).sum();
                h.set(h.get().max(now));
            });
            for ((&k, bound), (taps, metal)) in
                batch.iter().zip(&queries).zip(taps.into_iter().zip(metal))
            {
                index::count(taps.len() + metal.len());
                let over = |hits: Vec<Rect>| -> Vec<Rect> {
                    hits.into_iter().filter(|r| r.overlaps(bound)).collect()
                };
                let ring = &rings[k];
                outcomes[k] = Some(ringed(
                    ring,
                    over(taps),
                    &over(metal),
                    &row,
                    [&pplus, &nplus, &wells],
                ));
            }
        }
    }
    // Each ring's problems in the rings' order, each name written as the
    // Python wrote it, when it did, and the first refusal, where it did.
    let mut problems = Vec::new();
    for ((ring, bound), outcome) in rings.iter().zip(bounds).zip(outcomes) {
        bound?;
        let outcome = outcome.expect("each ring of a net is read");
        if outcome.wrong > 0 {
            let region = if ring.kind == "ntap" {
                "a well's n+ tap in their n-well"
            } else {
                "a substrate's p+ tap outside n-wells"
            };
            problems.push(format!(
                "guard ring {} on {}: {} of its {} taps aren't {region}, the type of its \
                 rows' region",
                shown(ring.name).map_err(Refusal::Raised)?,
                ring.net,
                outcome.wrong,
                outcome.taps
            ));
        }
        for (what, name, a) in outcome.open {
            problems.push(format!(
                "guard ring {} on {}: its {what} isn't closed around row {}, whose diffusion \
                 from ({}, {}) to ({}, {}) um reaches outside it",
                shown(ring.name).map_err(Refusal::Raised)?,
                ring.net,
                shown(name).map_err(Refusal::Raised)?,
                um(a.x0),
                um(a.y0),
                um(a.x1),
                um(a.y1)
            ));
        }
        if let Some(refusal) = outcome.refused {
            return Err(refusal);
        }
    }
    Ok(problems)
}

#[cfg(test)]
thread_local! {
    /// The most hits of rings' bounds held at once, which the tests hold
    /// to the input's size.
    pub(crate) static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What a ring's check found, which `unringed` writes in the rings' order:
/// how many of its taps are of the wrong type, of how many, each row of
/// transistors that its tap or m1 isn't closed around, what and the row's
/// name and diffusion, and where a row it names is none, the refusal after
/// them.
struct Outcome<'r, E> {
    wrong: usize,
    taps: usize,
    open: Vec<(&'static str, &'r str, Rect)>,
    refused: Option<Refusal<E>>,
}

/// The check of `ring`, its tap `taps` and its m1 `metal` over its bounds,
/// of the native rows by `row`, and the cell's p+ and n+ implants and
/// n-wells (`layers`).
fn ringed<'r, 'w, E>(
    ring: &Ring<'r>,
    taps: Vec<Rect>,
    metal: &[Rect],
    row: &dyn Fn(&str) -> Result<&'w Row<'w>, Refusal<E>>,
    layers: [&Layer; 3],
) -> Outcome<'r, E> {
    let [pplus, nplus, wells] = layers;
    let (implant, other) = if ring.kind != "ptap" {
        (nplus, pplus)
    } else {
        (pplus, nplus)
    };
    // Each tap with the implants and wells that meet it, by the index's
    // sweep, read as the Python read them, in its order.
    let (implants, others, under) = (implant.meets(&taps), other.meets(&taps), wells.meets(&taps));
    let right: Vec<Rect> = (taps.iter().enumerate())
        .filter(|(k, t)| {
            covers(t, &implants[*k])
                && !overlaps(t, &others[*k])
                && if ring.kind == "ntap" {
                    covers(t, &under[*k])
                } else {
                    !overlaps(t, &under[*k])
                }
        })
        .map(|(_, t)| *t)
        .collect();
    let mut outcome = Outcome {
        wrong: taps.len() - right.len(),
        taps: taps.len(),
        open: Vec::new(),
        refused: None,
    };
    for name in &ring.rows {
        let held = match row(name) {
            Ok(held) => held,
            Err(refusal) => {
                outcome.refused = Some(refusal);
                break;
            }
        };
        if !held.transistors {
            continue;
        }
        for (what, found) in [("tap", right.as_slice()), ("m1", metal)] {
            if !encloses(found, &held.active) {
                outcome.open.push((what, *name, held.active));
            }
        }
    }
    outcome
}

/// The places of the shapes at `rects` but for the rings' columns, each a
/// layer and a rectangle (`columns`), in their order (`without_columns`): a
/// shape is one where its layer and rectangle are, as Python's set of
/// tuples held them. `layer(i)` gives shape `i`'s layer's key, which
/// compares as Python's str does, asked only of a shape whose rectangle is
/// a column's; what it raises is the check's.
pub fn without_columns<K: Eq + Hash, E>(
    rects: &[Rect],
    columns: &[(K, Rect)],
    mut layer: impl FnMut(usize) -> Result<K, E>,
) -> Result<Vec<usize>, E> {
    let mut at: HashMap<Rect, HashSet<&K>> = HashMap::new();
    for (k, r) in columns {
        at.entry(*r).or_default().insert(k);
    }
    let mut kept = Vec::with_capacity(rects.len());
    for (i, r) in rects.iter().enumerate() {
        if let Some(layers) = at.get(r) {
            let key = layer(i)?;
            if layers.contains(&key) {
                continue;
            }
        }
        kept.push(i);
    }
    Ok(kept)
}

#[cfg(test)]
#[path = "rings_tests.rs"]
mod tests;
