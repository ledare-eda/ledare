// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The connections that cuts make, each between a piece of the conductor
//! below and one above, as cut_connections.py found them (proposals/done/
//! lowering_in_rust.md, "Helpers outside the package"): the redundant cuts'
//! check reads them (signoff/redundant_cuts/redundant_cuts.rs), and the
//! lowering makes room for a second cut at a via that makes one alone
//! (`connections`); and the pieces that a layer's shapes make (`pieces`),
//! which the matched cuts' check reads too. Canonical Rust, which those
//! checks call through `_core` and the lowering links; apart from where the
//! lowering draws cuts (the crate `cut_room`), so that the checks read the
//! connections as the lowering does without depending on it.
//!
//! Each gives its answers in a stated order: the pieces by the index of
//! their first rectangle, the connections in the order that their first
//! cuts come, and the conductors below in the order given. The index's
//! squares divide coordinates that may be negative by a positive side, by
//! `div_euclid`, which rounds down, so that a square holds the same span
//! of coordinates on either side of 0.

use std::collections::{HashMap, HashSet};

use geometry::{Rect, regions};

/// The side of the squares of the index that finds shapes near a place, in
/// nm: about a cut's pitch and a wire's width, so that a query reads few
/// (`_BUCKET_NM`).
pub const BUCKET_NM: i64 = 2000;

/// The rectangles of a layer by the squares of a grid that they touch, to
/// find those near a place (`Index`).
#[derive(Clone, Debug)]
pub struct Index {
    rects: Vec<Rect>,
    buckets: HashMap<(i64, i64), Vec<usize>>,
}

impl Index {
    pub fn new(rects: &[Rect]) -> Index {
        let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, r) in rects.iter().enumerate() {
            for key in keys(r) {
                buckets.entry(key).or_default().push(i);
            }
        }
        Index {
            rects: rects.to_vec(),
            buckets,
        }
    }

    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// The rectangles that touch or overlap `r`, or come near it, by index,
    /// each once, in order: each square's hits made unique by a set, and
    /// only the unique ones sorted, as the old indexing.py's set and `sorted` did,
    /// so that shapes that share many squares with `r` cost a hit a square,
    /// not an ordered set's insertion.
    pub fn near(&self, r: &Rect) -> Vec<usize> {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut found: Vec<usize> = keys(r)
            .filter_map(|key| self.buckets.get(&key))
            .flatten()
            .copied()
            .filter(|&i| seen.insert(i))
            .collect();
        #[cfg(test)]
        SORTED.with(|sorted| sorted.set(sorted.get() + found.len()));
        found.sort_unstable();
        found
    }
}

#[cfg(test)]
thread_local! {
    /// The indices that `Index::near` sorted on this thread, which a test
    /// counts to hold the sort to the unique ones.
    static SORTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The squares of the index that `r` touches, by x and then y.
fn keys(r: &Rect) -> impl Iterator<Item = (i64, i64)> + use<> {
    let square = |v: i64| v.div_euclid(BUCKET_NM);
    let (x0, x1, y0, y1) = (square(r.x0), square(r.x1), square(r.y0), square(r.y1));
    (x0..=x1).flat_map(move |ix| (y0..=y1).map(move |iy| (ix, iy)))
}

/// Which piece of `rects`, one layer's, each is in: the rectangles of one
/// net, `nets`' each, that touch or overlap, joined; a piece by the index of
/// its first. A shape without a net, "", a channel's, joins none, as a
/// source and a drain on either side of a gate are no conductor.
pub fn pieces(rects: &[Rect], nets: &[&str]) -> Vec<usize> {
    assert_eq!(rects.len(), nets.len(), "a net for each rectangle");
    // geometry.py's `regions_by`: each net's rectangles grouped as
    // `regions` groups them. The nets' order reaches nothing, as each
    // rectangle is one net's.
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, &net) in nets.iter().enumerate() {
        if !net.is_empty() {
            by.entry(net).or_default().push(i);
        }
    }
    let mut first: Vec<usize> = (0..rects.len()).collect();
    for members in by.values() {
        let rects: Vec<Rect> = members.iter().map(|&i| rects[i]).collect();
        for group in regions(&rects) {
            for &k in &group {
                first[members[k]] = members[group[0]];
            }
        }
    }
    first
}

/// One connection between a piece of a conductor below (`low_layer`,
/// `low_piece`) and a piece of the conductor above (`high_piece`), with the
/// indices into `cuts` of every cut joining them, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection<'a> {
    pub low_layer: &'a str,
    pub low_piece: usize,
    pub high_piece: usize,
    pub members: Vec<usize>,
}

/// The connections of a cut layer together with the piece ID of every
/// conductor rectangle below and above (parallel to each input slice).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connections<'a> {
    pub connections: Vec<Connection<'a>>,
    pub low_pieces: Vec<(&'a str, Vec<usize>)>,
    pub high_pieces: Vec<usize>,
}

/// As [`connections`], also returning each connection's selected low and high
/// piece IDs and the per-shape piece vectors for every conductor layer.
pub fn connections_with_pieces<'a>(
    cuts: &[Rect],
    lows: &[(&'a str, &[(Rect, &str)])],
    highs: &[(Rect, &str)],
) -> Connections<'a> {
    let above = Pieces::new(highs);
    let below: Vec<(&'a str, Pieces)> = lows
        .iter()
        .map(|&(layer, shapes)| (layer, Pieces::new(shapes)))
        .collect();
    let mut found: Vec<Connection<'a>> = Vec::new();
    let mut at: HashMap<(&'a str, usize, usize), usize> = HashMap::new();
    for (i, cut) in cuts.iter().enumerate() {
        let Some(high) = above.piece_of(cut) else {
            continue;
        };
        for (layer, conductor) in &below {
            if let Some(low) = conductor.piece_of(cut) {
                let k = *at.entry((*layer, low, high)).or_insert_with(|| {
                    found.push(Connection {
                        low_layer: layer,
                        low_piece: low,
                        high_piece: high,
                        members: Vec::new(),
                    });
                    found.len() - 1
                });
                found[k].members.push(i);
                break;
            }
        }
    }
    Connections {
        connections: found,
        low_pieces: below.into_iter().map(|(l, p)| (l, p.of)).collect(),
        high_pieces: above.of,
    }
}

/// The connections that `cuts`, of one layer, make: each a piece of a
/// conductor below, of `lows`' layers, the first in their order that holds
/// the cut, and one of the conductor above, `highs`, each the shapes of
/// one net, with its net, that touch ([`pieces`]), with the cuts between
/// them, by index into `cuts`, in order, as the redundant cuts' check reads
/// them and the lowering finds the vias that make one alone; each with the
/// layer below, in the order that their first cuts come. A cut that lands
/// on no conductor below or above is in none.
pub fn connections<'a>(
    cuts: &[Rect],
    lows: &[(&'a str, &[(Rect, &str)])],
    highs: &[(Rect, &str)],
) -> Vec<(&'a str, Vec<usize>)> {
    connections_with_pieces(cuts, lows, highs)
        .connections
        .into_iter()
        .map(|c| (c.low_layer, c.members))
        .collect()
}

/// A conductor's shapes, with their nets, and the pieces that they make
/// (`_Pieces`).
struct Pieces {
    of: Vec<usize>,
    index: Index,
}

impl Pieces {
    fn new(shapes: &[(Rect, &str)]) -> Pieces {
        let rects: Vec<Rect> = shapes.iter().map(|&(r, _)| r).collect();
        let nets: Vec<&str> = shapes.iter().map(|&(_, net)| net).collect();
        Pieces {
            of: pieces(&rects, &nets),
            index: Index::new(&rects),
        }
    }

    /// The piece that holds `cut`: of the first shape, by index, that
    /// overlaps it.
    fn piece_of(&self, cut: &Rect) -> Option<usize> {
        self.index
            .near(cut)
            .into_iter()
            .find(|&i| self.index.rects[i].overlaps(cut))
            .map(|i| self.of[i])
    }
}

#[cfg(test)]
#[path = "cut_connections_tests.rs"]
mod tests;
