// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched cuts' geometry (proposals/done/layout_in_rust.md, step 15e): the
//! cuts of a cell's matched transistors and resistors, from what their
//! contacts land on up their straps to their first vias, and how far each
//! conductor that the PDK names encloses a cut, which the sign-off program's
//! cells (`signoff_cells::Cells`, signoff/cells/matched.rs) ask and order,
//! name and word.
//!
//! The caller gives the cell's shapes, flat, by layer (`Layers`), each net as
//! the cells' tree's `Nets` name it, read of the cells' message, and, in their
//! order, the channels of the matched fingers and the heads of the matched
//! resistors' strips: of a placed cell whose record of the strips and plates
//! that it draws (cell.proto's `Geometry.passives`) is empty, those that
//! `strips` finds by each resistor's nets, size and markers; of one whose
//! record has any entry, a plate's alone too, those of the strips that
//! `drawn_strips` lists and the caller holds to the record, which must name
//! each of them. A finger's lands, the diffusion
//! and the poly of its gates, are found by the crate `meeting`'s sweep, and
//! the cuts and conductors on a shape by an index of each layer's shapes of a
//! net (the crate `cut_connections`' `Index`, the Python's `_Near`), so that a
//! cell of many devices and shapes costs their counts, not their product
//! (`each_finger_reads_the_shapes_beside_it`,
//! `each_strip_reads_its_own_heads`, `each_drawn_strip_is_found_once`,
//! `each_cut_reads_the_metal_near_it`).
//!
//! Names are UTF-8 text.

use std::collections::{BTreeSet, HashMap, HashSet};

use cut_connections::Index;
use geometry::Rect;

/// How far past a cut's side its enclosure is measured, in nm
/// (the Python's `REACH_NM`).
pub const REACH_NM: i64 = 1000;

/// The cell's shapes, flat, by layer, each with its net, empty for none,
/// in the order of `Cell.flat`.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub by_layer: HashMap<String, Vec<(Rect, String)>>,
}

impl Layers {
    fn of(&self, layer: &str) -> &[(Rect, String)] {
        self.by_layer.get(layer).map_or(&[], Vec::as_slice)
    }
}

/// A layer's shapes of one net, in their order, by the squares of a grid
/// that they touch (the Python's `_Near`), and by the conductor that they
/// make, touching, transitively (`_Joined`).
struct Net {
    rects: Vec<Rect>,
    holders: Vec<Option<usize>>,
    index: Index,
}

impl Net {
    fn new(rects: Vec<Rect>, holders: Vec<Option<usize>>) -> Net {
        let index = Index::new(&rects);
        Net {
            rects,
            holders,
            index,
        }
    }

    /// The shapes that touch or overlap `r`, by index, in order.
    fn touching(&self, r: &Rect) -> Vec<usize> {
        self.index
            .near(r)
            .into_iter()
            .filter(|&i| {
                count();
                self.rects[i].touches(r)
            })
            .collect()
    }
}

/// A layer's shapes by net, each net's in their order.
fn by_net(shapes: &[(Rect, String)]) -> HashMap<String, Vec<Rect>> {
    let mut found: HashMap<String, Vec<Rect>> = HashMap::new();
    for (r, net) in shapes {
        found.entry(net.clone()).or_default().push(*r);
    }
    found
}

/// A layer's shapes and optional parallel holders by net, in their order.
fn by_net_with_holders(
    shapes: &[(Rect, String)],
    holders: Option<&[Option<usize>]>,
) -> HashMap<String, (Vec<Rect>, Vec<Option<usize>>)> {
    let mut found: HashMap<String, (Vec<Rect>, Vec<Option<usize>>)> = HashMap::new();
    for (idx, (r, net)) in shapes.iter().enumerate() {
        let entry = found.entry(net.clone()).or_default();
        entry.0.push(*r);
        if let Some(h) = holders {
            entry.1.push(h.get(idx).copied().flatten());
        }
    }
    found
}

/// Each layer's shapes of each net: a layer grouped by net once, where it
/// is first asked for, and a net's shapes indexed where they are first
/// asked for, so that a query of one net builds no other's index
/// (`each_query_reads_its_own_net`).
type HeldRects = (Vec<Rect>, Vec<Option<usize>>);

#[derive(Default)]
struct Nets {
    grouped: HashMap<String, HashMap<String, HeldRects>>,
    indexed: HashMap<(String, String), Net>,
}

impl Nets {
    fn of(
        &mut self,
        layers: &Layers,
        layer_holders: Option<&HashMap<String, Vec<Option<usize>>>>,
        layer: &str,
        net: &str,
    ) -> &Net {
        let key = (layer.to_owned(), net.to_owned());
        if !self.indexed.contains_key(&key) {
            let grouped = self.grouped.entry(layer.to_owned()).or_insert_with(|| {
                let shapes = layers.of(layer);
                counted(shapes.len());
                let holders = layer_holders.and_then(|m| m.get(layer).map(Vec::as_slice));
                by_net_with_holders(shapes, holders)
            });
            let (rects, holders) = grouped.remove(net).unwrap_or_default();
            counted(rects.len());
            self.indexed.insert(key.clone(), Net::new(rects, holders));
        }
        &self.indexed[&key]
    }
}

/// A cut layer as the climb reads it: its name, the conductors below it,
/// and the one above.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutLayer {
    pub name: String,
    pub below: Vec<String>,
    pub above: String,
}

/// A cut of a matched device: its layer, place and net, the devices whose
/// metal it serves, by their places among the lands (the first the one that
/// its item names), and whether any serving device only reached this cut via
/// the zero-direct-cut diffusion fallback through non-holder diffusion shapes
/// (when holder slices were supplied to [`cuts_with_holders`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub owners: Vec<usize>,
    pub external_fallback: bool,
}

/// A net's shapes of the straps' top, each's conductor by its first shape,
/// and each conductor's shapes, in order (the Python's `_Joined`).
type Joined = (Net, Vec<usize>, HashMap<usize, Vec<usize>>);

/// A cut found by the climb: its net, its devices in the order that they
/// reach it, and for each device whether every path reaching this cut needed
/// an external (non-same-holder) diffusion fallback.
type Found = (String, Vec<usize>, HashMap<usize, bool>);

/// A shape that a device's cuts land on: its layer, place and net.
pub type Land = (String, Rect, String);

/// Each finger's lands, of its channel: the diffusion with a net that
/// touches it and doesn't overlap it (carrying its index in `layers.of("diff")`
/// for zero-direct-cut same-net expansion in `cuts`), then the poly of its
/// gates, every shape with a net of a piece of poly over it, each in its
/// layer's order.
fn finger_lands_indexed(channels: &[Rect], layers: &Layers) -> Vec<Vec<(Land, Option<usize>)>> {
    let diff = layers.of("diff");
    let poly = layers.of("poly");
    let poly_rects: Vec<Rect> = poly.iter().map(|(r, _)| *r).collect();
    let poly_nets: Vec<&str> = poly.iter().map(|(_, net)| net.as_str()).collect();
    let pieces = cut_connections::pieces(&poly_rects, &poly_nets);
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &piece) in pieces.iter().enumerate() {
        if !poly[i].1.is_empty() {
            members.entry(piece).or_default().push(i);
        }
    }
    let diff_rects: Vec<Rect> = diff.iter().map(|(r, _)| *r).collect();
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); channels.len()];
    counted(meeting::each(channels, &diff_rects, 0, |f, k| {
        counted(1);
        let (r, net) = &diff[k];
        let c = &channels[f];
        if !net.is_empty() && r.touches(c) && !r.overlaps(c) {
            beside[f].push(k);
        }
    }));
    let mut over: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); channels.len()];
    counted(meeting::each(channels, &poly_rects, 0, |f, k| {
        counted(1);
        if !poly[k].1.is_empty() && poly[k].0.overlaps(&channels[f]) {
            over[f].insert(pieces[k]);
        }
    }));
    beside
        .into_iter()
        .zip(over)
        .map(|(mut beside, gates)| {
            beside.sort_unstable();
            let mut own: Vec<(Land, Option<usize>)> = beside
                .into_iter()
                .map(|k| (("diff".to_owned(), diff[k].0, diff[k].1.clone()), Some(k)))
                .collect();
            let mut gate_shapes: Vec<usize> = gates
                .iter()
                .flat_map(|piece| members[piece].iter().copied())
                .collect();
            gate_shapes.sort_unstable();
            own.extend(
                gate_shapes
                    .into_iter()
                    .map(|k| (("poly".to_owned(), poly[k].0, poly[k].1.clone()), None)),
            );
            own
        })
        .collect()
}

/// Each finger's lands, of its channel: the diffusion with a net that
/// touches it and doesn't overlap it, then the poly of its gates, every
/// shape with a net of a piece of poly over it, each in its layer's order.
#[cfg(test)]
fn finger_lands(channels: &[Rect], layers: &Layers) -> Vec<Vec<Land>> {
    finger_lands_indexed(channels, layers)
        .into_iter()
        .map(|lands| lands.into_iter().map(|(land, _)| land).collect())
        .collect()
}

/// `(holder, component_id)` for a held `diff` shape within its `(net, holder)`
/// connected components.
type DiffComp = (usize, usize);

/// Precomputes same-holder connected components of non-empty-net `diff` shapes
/// grouped by `(net, holder)` once using `geometry::regions`, returning a
/// vector parallel to `diff`.
fn diff_holder_components(
    diff: &[(Rect, String)],
    diff_holders: &[Option<usize>],
) -> Vec<Option<DiffComp>> {
    let mut by_net_holder: HashMap<(&str, usize), Vec<usize>> = HashMap::new();
    for (i, (_, net)) in diff.iter().enumerate() {
        if !net.is_empty()
            && let Some(h) = diff_holders.get(i).copied().flatten()
        {
            by_net_holder.entry((net.as_str(), h)).or_default().push(i);
        }
    }
    let mut comp_of: Vec<Option<DiffComp>> = vec![None; diff.len()];
    let mut next_comp = 0usize;
    for ((_, holder), indices) in by_net_holder {
        let rects: Vec<Rect> = indices.iter().map(|&i| diff[i].0).collect();
        for group in geometry::regions(&rects) {
            let comp = next_comp;
            next_comp += 1;
            for local_idx in group {
                comp_of[indices[local_idx]] = Some((holder, comp));
            }
        }
    }
    comp_of
}

/// The cuts of the matched devices, of `channels`, the matched fingers' in
/// their order, then `resistors`, each matched resistor's heads in theirs:
/// each cut once, by its layer and place, with its net and every device
/// whose metal it serves, in the order of the lands; from what a device's
/// contacts land on, through the cuts of `cut_layers` and the conductors
/// over them up to `straps`, to the first vias on `top`'s shapes that its
/// net's `top` there joins (the Python's `_cuts`).
pub fn cuts(
    channels: &[Rect],
    resistors: &[Vec<Land>],
    devices: &[usize],
    layers: &Layers,
    cut_layers: &[CutLayer],
    straps: &[String],
    top: &str,
) -> Vec<Cut> {
    cuts_with_holders(
        channels, resistors, devices, layers, None, None, cut_layers, straps, top,
    )
}

/// As [`cuts`], optionally taking parallel per-finger direct-instance holders
/// (`channel_holders`) and per-layer direct-instance holders (`layer_holders`)
/// so each returned [`Cut::external_fallback`] records whether any owner
/// needed non-finger-holder diffusion (in a channel-adjacent `diff` land or in
/// the zero-direct-cut diffusion fallback) to reach that cut or any higher cut
/// climbed from it.
#[allow(clippy::too_many_arguments)]
pub fn cuts_with_holders(
    channels: &[Rect],
    resistors: &[Vec<Land>],
    devices: &[usize],
    layers: &Layers,
    channel_holders: Option<&[Option<usize>]>,
    layer_holders: Option<&HashMap<String, Vec<Option<usize>>>>,
    cut_layers: &[CutLayer],
    straps: &[String],
    top: &str,
) -> Vec<Cut> {
    let mut lands = finger_lands_indexed(channels, layers);
    lands.extend(
        resistors
            .iter()
            .map(|r| r.iter().cloned().map(|land| (land, None)).collect()),
    );
    type DiffPieces = (
        Vec<usize>,
        HashMap<usize, Vec<usize>>,
        Option<Vec<Option<DiffComp>>>,
    );
    let mut nets = Nets::default();
    let mut diff_pieces: Option<DiffPieces> = None;
    let diff_holders = layer_holders.and_then(|m| m.get("diff").map(Vec::as_slice));
    // The top's shapes of each net by the conductor that they make.
    let mut joined: HashMap<String, Joined> = HashMap::new();
    for (net, rects) in by_net(layers.of(top)) {
        if !net.is_empty() {
            let mut group = vec![0; rects.len()];
            let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
            for g in geometry::regions(&rects) {
                for &i in &g {
                    group[i] = g[0];
                }
                members.insert(g[0], g);
            }
            joined.insert(net, (Net::new(rects, Vec::new()), group, members));
        }
    }
    let mut order: Vec<(String, Rect)> = Vec::new();
    let mut found: HashMap<(String, Rect), Found> = HashMap::new();
    for (land, start) in lands.iter().enumerate() {
        // The land's device, as each of a device's fingers is a land.
        let device = devices[land];
        let finger_holder = channel_holders.and_then(|ch| ch.get(land).copied().flatten());
        let mut landing: Vec<(String, Rect, String, bool, Option<usize>, bool)> = start
            .iter()
            .map(|((layer, rect, net), diff_index)| {
                (layer.clone(), *rect, net.clone(), false, *diff_index, false)
            })
            .collect();
        let mut seen: HashMap<(String, Rect), bool> = HashMap::new();
        let mut taken: HashMap<(String, usize), bool> = HashMap::new();
        while !landing.is_empty() {
            let mut climbing = Vec::new();
            for (layer, rect, net, last, diff_index, landed_external) in &landing {
                let mut hits: Vec<(&CutLayer, Vec<Rect>, bool)> = Vec::new();
                let direct_external = *landed_external
                    || (layer == "diff"
                        && diff_index.is_some_and(|k| {
                            diff_holders.is_some_and(|dh| {
                                finger_holder.is_none()
                                    || dh.get(k).copied().flatten() != finger_holder
                            })
                        }));
                for cut_layer in cut_layers {
                    if !cut_layer.below.contains(layer) {
                        continue;
                    }
                    let on: Vec<Rect> = {
                        let held = nets.of(layers, None, &cut_layer.name, net);
                        held.touching(rect)
                            .into_iter()
                            .map(|i| held.rects[i])
                            .filter(|c| c.overlaps(rect))
                            .collect()
                    };
                    if !on.is_empty() {
                        hits.push((cut_layer, on, direct_external));
                    }
                }
                // Only when a channel-adjacent "diff" rectangle directly
                // overlaps zero same-net cuts, expand it to its connected
                // same-net "diff" piece (e.g., narrow side of a Case A step
                // whose cut lies on `wide`).
                if hits.is_empty()
                    && layer == "diff"
                    && let Some(k) = *diff_index
                {
                    let (pieces, members, held_piece) = diff_pieces.get_or_insert_with(|| {
                        let diff = layers.of("diff");
                        let diff_rects: Vec<Rect> = diff.iter().map(|(r, _)| *r).collect();
                        let diff_nets: Vec<&str> = diff.iter().map(|(_, n)| n.as_str()).collect();
                        let pieces = cut_connections::pieces(&diff_rects, &diff_nets);
                        let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
                        for (i, &piece) in pieces.iter().enumerate() {
                            if !diff[i].1.is_empty() {
                                members.entry(piece).or_default().push(i);
                            }
                        }
                        let held_piece = diff_holders.map(|dh| diff_holder_components(diff, dh));
                        (pieces, members, held_piece)
                    });
                    let diff = layers.of("diff");
                    if let Some(siblings) = members.get(&pieces[k]) {
                        // A fallback sibling is local to the matched finger iff
                        // both `k` and `m` belong to the finger's own holder and
                        // lie in the same precomputed `(net, holder)` component.
                        let start_comp = finger_holder.and_then(|fh| {
                            held_piece
                                .as_ref()?
                                .get(k)
                                .copied()
                                .flatten()
                                .filter(|&(h, _)| h == fh)
                        });
                        for &m in siblings {
                            if m == k {
                                continue;
                            }
                            let sibling = &diff[m].0;
                            let same_holder_path = start_comp.is_some()
                                && held_piece
                                    .as_ref()
                                    .and_then(|hp| hp.get(m).copied().flatten())
                                    == start_comp;
                            let external =
                                *landed_external || (diff_holders.is_some() && !same_holder_path);
                            for cut_layer in cut_layers {
                                if !cut_layer.below.contains(layer) {
                                    continue;
                                }
                                let on: Vec<Rect> = {
                                    let held = nets.of(layers, None, &cut_layer.name, net);
                                    held.touching(sibling)
                                        .into_iter()
                                        .map(|i| held.rects[i])
                                        .filter(|c| c.overlaps(sibling))
                                        .collect()
                                };
                                if !on.is_empty() {
                                    hits.push((cut_layer, on, external));
                                }
                            }
                        }
                    }
                }
                for (cut_layer, on, external) in hits {
                    for cut in on {
                        let key = (cut_layer.name.clone(), cut);
                        match seen.get_mut(&key) {
                            Some(prev_ext) if !(*prev_ext && !external) => continue,
                            Some(prev_ext) => *prev_ext = false,
                            None => {
                                seen.insert(key.clone(), external);
                            }
                        }
                        let (_, owners, owner_external) =
                            found.entry(key.clone()).or_insert_with(|| {
                                order.push(key.clone());
                                (net.clone(), Vec::new(), HashMap::new())
                            });
                        match owner_external.get_mut(&device) {
                            Some(prev_ext) => {
                                if !external {
                                    *prev_ext = false;
                                }
                            }
                            None => {
                                owners.push(device);
                                owner_external.insert(device, external);
                            }
                        }
                        if *last {
                            continue;
                        }
                        let above = &cut_layer.above;
                        if straps.contains(above) {
                            let held = nets.of(layers, None, above, net);
                            climbing.extend(
                                held.touching(&cut)
                                    .into_iter()
                                    .map(|i| held.rects[i])
                                    .filter(|r| r.overlaps(&cut))
                                    .map(|r| {
                                        (above.clone(), r, net.clone(), false, None, external)
                                    }),
                            );
                        } else if above == top
                            && let Some((held, group, members)) = joined.get(net)
                        {
                            let new: BTreeSet<usize> = held
                                .touching(&cut)
                                .into_iter()
                                .filter(|&i| held.rects[i].overlaps(&cut))
                                .map(|i| group[i])
                                .filter(|g| {
                                    taken
                                        .get(&(net.clone(), *g))
                                        .is_none_or(|&prev_ext| prev_ext && !external)
                                })
                                .collect();
                            let mut shapes: Vec<usize> = Vec::new();
                            for g in &new {
                                taken.insert((net.clone(), *g), external);
                                shapes.extend(&members[g]);
                            }
                            shapes.sort_unstable();
                            climbing.extend(shapes.into_iter().map(|i| {
                                (
                                    above.clone(),
                                    held.rects[i],
                                    net.clone(),
                                    true,
                                    None,
                                    external,
                                )
                            }));
                        }
                    }
                }
            }
            landing = climbing;
        }
    }
    order
        .into_iter()
        .map(|key| {
            let (net, owners, owner_external) = found.remove(&key).expect("each found once");
            let external_fallback = owner_external.values().any(|&ext| ext);
            Cut {
                layer: key.0,
                rect: key.1,
                net,
                owners,
                external_fallback,
            }
        })
        .collect()
}

/// A matched resistor's strip query in one placed cell: the cell's index in
/// `drawn`, its body and head layers, its two ends' local net names, its
/// `(width_nm, length_nm)`, and any distinguishing `BODY`/`STRIP` marker
/// layers, each paired with whether that marker must cover the strip's body
/// (`true`) or must not (`false`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripQuery {
    pub cell: usize,
    pub body: String,
    pub head: String,
    pub nets: [String; 2],
    pub size: (i128, i128),
    pub markers: Vec<(String, bool)>,
}

impl StripQuery {
    /// Its distinguishing marker layers, and those of them that must cover
    /// its strip's body, its class's.
    pub fn class_markers(&self) -> (BTreeSet<&str>, BTreeSet<&str>) {
        let distinguishing = self
            .markers
            .iter()
            .map(|(layer, _)| layer.as_str())
            .collect();
        let own = (self.markers.iter())
            .filter(|(_, covers)| *covers)
            .map(|(layer, _)| layer.as_str())
            .collect();
        (distinguishing, own)
    }

    /// Whether a body that the marker layers `present` cover is under its
    /// class's distinguishing markers and none of the others, as the
    /// electromigration inlets and the passives' units hold a unit to its
    /// class (`passive_shapes::markers_match`).
    pub fn marked(&self, present: &BTreeSet<&str>) -> bool {
        let (distinguishing, own) = self.class_markers();
        passive_shapes::markers_match(&own, &distinguishing, present)
    }
}

/// A matched resistor's strips as `strips` finds them: how many matching
/// strips were found, how many of those strips have a body overlapping
/// another unlabeled body rectangle on the same layer, and the deduplicated
/// heads of the matching strips, by their places among the cell's shapes, in
/// strip order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strips {
    pub count: usize,
    pub overlapping: usize,
    pub heads: Vec<usize>,
}

/// The strips of one placed cell on one pair of layers that `drawn_strips`
/// lists: the cell's index in `drawn`, its body and head layers, and the
/// marker layers whose cover of each strip's body it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripLayers {
    pub cell: usize,
    pub body: String,
    pub head: String,
    pub markers: Vec<String>,
}

/// A strip as `drawn_strips` lists it, an unlabeled body whose heads touch
/// it on exactly two opposite ends, each end's of one net: its body's
/// rectangle; its ends' local nets, its left or bottom end's first; its
/// `(width_nm, length_nm)` across and along the way from one end to the
/// other; whether its body has positive-area overlap with another unlabeled
/// body on its layer; its heads, by their places among the cell's shapes,
/// sorted, each once; and the asked marker layers whose unlabeled shapes
/// cover its body together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    pub body: Rect,
    pub nets: [String; 2],
    pub size: (i128, i128),
    pub overlapping: bool,
    pub heads: Vec<usize>,
    pub markers: BTreeSet<String>,
}

/// Which way a strip's current runs: along x, from a head on its left to one
/// on its right, or along y, from below to above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    X,
    Y,
}

impl Direction {
    fn ends(self) -> (Side, Side) {
        match self {
            Direction::X => (Side::Left, Side::Right),
            Direction::Y => (Side::Bottom, Side::Top),
        }
    }
}

/// A side of a resistor body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left = 0,
    Right = 1,
    Bottom = 2,
    Top = 3,
}

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Bottom, Side::Top];

/// Whether `head` touches `body` on `side`: reaches its edge there from
/// outside, along a stretch of it (matching `passive_shapes::touching`).
fn touching(body: &Rect, side: Side, head: &Rect) -> bool {
    let (c, r) = (body, head);
    let overlap =
        |a0: i64, a1: i64, b0: i64, b1: i64| i128::from(a1.min(b1)) - i128::from(a0.max(b0)) > 0;
    match side {
        Side::Left => overlap(r.y0, r.y1, c.y0, c.y1) && r.x0 < c.x0 && c.x0 <= r.x1,
        Side::Right => overlap(r.y0, r.y1, c.y0, c.y1) && r.x0 <= c.x1 && c.x1 < r.x1,
        Side::Bottom => overlap(r.x0, r.x1, c.x0, c.x1) && r.y0 < c.y0 && c.y0 <= r.y1,
        Side::Top => overlap(r.x0, r.x1, c.x0, c.x1) && r.y0 <= c.y1 && c.y1 < r.y1,
    }
}

/// The unordered pair of a strip's two end nets, canonicalized.
fn either_way<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// The single net shared by every head in `heads`, or None if empty or more
/// than one net appears.
fn single_net<'a>(heads: &[usize], shapes: &'a [Land]) -> Option<&'a str> {
    let first = shapes[*heads.first()?].2.as_str();
    heads.iter().all(|&k| shapes[k].2 == first).then_some(first)
}

/// A strip's lookup key within one `(cell, body, head)`: canonicalized local
/// end nets and `(width_nm, length_nm)`.
type StripKey = ((String, String), (i128, i128));

/// One valid opposite-end strip indexed in `CellStrips`: its body's index in
/// `CellStrips::body_rects`, its ends' local nets, its left or bottom end's
/// first, its `(width_nm, length_nm)`, its sorted, deduplicated head shape
/// indices in `drawn[cell]`, and whether its body has positive-area overlap
/// with another unlabeled body rectangle on the same layer.
struct StripEntry {
    body: usize,
    nets: [String; 2],
    size: (i128, i128),
    heads: Vec<usize>,
    overlapping: bool,
}

/// A node of `CoverageTree`: how many active clipped rectangles fully cover
/// this node's Y range, and the total covered Y length within that range.
#[derive(Clone, Copy, Default)]
struct CoverageNode {
    cover_count: u32,
    covered_len: i128,
}

/// Segment tree over elementary Y intervals `[ys[i], ys[i + 1])`, storing
/// `(cover_count, covered_len)` per node in `i128` so 64-bit coordinates
/// cannot overflow.
struct CoverageTree<'a> {
    ys: &'a [i64],
    nodes: Vec<CoverageNode>,
}

impl<'a> CoverageTree<'a> {
    fn new(ys: &'a [i64]) -> CoverageTree<'a> {
        let intervals = ys.len().saturating_sub(1);
        CoverageTree {
            ys,
            nodes: vec![CoverageNode::default(); 4 * intervals.max(1)],
        }
    }

    fn update(
        &mut self,
        node: usize,
        (l, r): (usize, usize),
        (ql, qr): (usize, usize),
        delta: i32,
    ) {
        counted(1);
        if ql <= l && r <= qr {
            if delta > 0 {
                self.nodes[node].cover_count += 1;
            } else {
                self.nodes[node].cover_count -= 1;
            }
        } else {
            let mid = l + (r - l) / 2;
            if ql < mid {
                self.update(2 * node, (l, mid), (ql, qr), delta);
            }
            if qr > mid {
                self.update(2 * node + 1, (mid, r), (ql, qr), delta);
            }
        }
        self.nodes[node].covered_len = if self.nodes[node].cover_count > 0 {
            i128::from(self.ys[r]) - i128::from(self.ys[l])
        } else if r - l == 1 {
            0
        } else {
            self.nodes[2 * node].covered_len + self.nodes[2 * node + 1].covered_len
        };
    }

    fn covered_len(&self) -> i128 {
        self.nodes[1].covered_len
    }
}

/// Whether the union of `covering` covers `body` completely, in `O(K log K)`
/// time for `K = covering.len()` via an X-sweep line with a
/// coordinate-compressed segment tree over Y.
fn rect_covered_by(body: &Rect, covering: &[Rect]) -> bool {
    if covering.is_empty() || body.x0 >= body.x1 || body.y0 >= body.y1 {
        return false;
    }
    let mut clipped: Vec<Rect> = Vec::with_capacity(covering.len());
    for r in covering {
        let x0 = r.x0.max(body.x0);
        let x1 = r.x1.min(body.x1);
        let y0 = r.y0.max(body.y0);
        let y1 = r.y1.min(body.y1);
        if x0 < x1 && y0 < y1 {
            let c = Rect::new(x0, y0, x1, y1);
            if c == *body {
                counted(1);
                return true;
            }
            clipped.push(c);
        }
    }
    if clipped.is_empty() {
        return false;
    }
    let mut ys: Vec<i64> = Vec::with_capacity(2 * clipped.len());
    for r in &clipped {
        ys.push(r.y0);
        ys.push(r.y1);
    }
    ys.sort_unstable();
    ys.dedup();
    if ys.first() != Some(&body.y0) || ys.last() != Some(&body.y1) {
        return false;
    }
    let intervals = ys.len() - 1;
    let body_height = i128::from(body.y1) - i128::from(body.y0);
    let mut events: Vec<(i64, i32, usize, usize)> = Vec::with_capacity(2 * clipped.len());
    for r in &clipped {
        let y0_idx = ys.partition_point(|&y| y < r.y0);
        let y1_idx = ys.partition_point(|&y| y < r.y1);
        events.push((r.x0, 1, y0_idx, y1_idx));
        events.push((r.x1, -1, y0_idx, y1_idx));
    }
    events.sort_unstable_by_key(|e| e.0);
    if events[0].0 > body.x0 {
        return false;
    }
    let mut tree = CoverageTree::new(&ys);
    let mut i = 0;
    while i < events.len() && events[i].0 < body.x1 {
        let x = events[i].0;
        while i < events.len() && events[i].0 == x {
            let (_, delta, y0_idx, y1_idx) = events[i];
            tree.update(1, (0, intervals), (y0_idx, y1_idx), delta);
            i += 1;
        }
        if tree.covered_len() != body_height {
            return false;
        }
    }
    events.last().is_some_and(|e| e.0 >= body.x1)
}

/// Indexed opposite-end strips for one `(cell, body, head)` layer pair, which
/// both `strips`, by their nets and size, and `drawn_strips`, each, read.
struct CellStrips {
    /// All unlabeled body rectangles in cell shape order, indexed by `b` in
    /// `0..body_rects.len()`.
    body_rects: Vec<Rect>,
    /// Valid opposite-end strips in body-index order.
    strips: Vec<StripEntry>,
    /// `strips` by `(either_way(a, b), (width, length))`, by their places in
    /// `strips`, in body-index order.
    by_nets_and_size: HashMap<StripKey, Vec<usize>>,
    /// Lazily computed per-marker-layer coverage flags aligned with `body_rects`:
    /// `markers[marker_layer][b]` is true iff unlabeled shapes on `marker_layer`
    /// cover `body_rects[b]`.
    markers: HashMap<String, Vec<bool>>,
}

impl CellStrips {
    /// The strips of `shapes` on `body` and `head`, with their bodies'
    /// coverage by each of `markers`, indexed once of each placed cell
    /// `cell` and pair of layers in `by_cell`, each marker layer's coverage
    /// where it is first asked for.
    fn indexed<'c, 'm>(
        by_cell: &'c mut HashMap<(usize, String, String), CellStrips>,
        shapes: &[Land],
        (cell, body, head): (usize, &str, &str),
        markers: impl IntoIterator<Item = &'m str>,
    ) -> &'c CellStrips {
        let cell_strips = by_cell
            .entry((cell, body.to_owned(), head.to_owned()))
            .or_insert_with(|| CellStrips::build(shapes, body, head));
        for layer in markers {
            cell_strips.ensure_marker(layer, shapes);
        }
        cell_strips
    }

    fn build(shapes: &[Land], body: &str, head: &str) -> CellStrips {
        let bodies: Vec<usize> = (0..shapes.len())
            .filter(|&k| shapes[k].0 == body && shapes[k].2.is_empty())
            .collect();
        let body_rects: Vec<Rect> = bodies.iter().map(|&k| shapes[k].1).collect();
        let mut overlapping = vec![false; body_rects.len()];
        if body_rects.len() > 1 {
            counted(meeting::each(&body_rects, &body_rects, 0, |i, j| {
                counted(1);
                if i < j && body_rects[i].overlaps(&body_rects[j]) {
                    overlapping[i] = true;
                    overlapping[j] = true;
                }
            }));
        }
        let heads: Vec<usize> = (0..shapes.len())
            .filter(|&k| shapes[k].0 == head && !shapes[k].2.is_empty())
            .collect();
        let head_rects: Vec<Rect> = heads.iter().map(|&k| shapes[k].1).collect();
        let mut by_side: Vec<[Vec<usize>; 4]> =
            vec![std::array::from_fn(|_| Vec::new()); body_rects.len()];
        counted(meeting::each(&body_rects, &head_rects, 0, |b, h| {
            counted(1);
            for side in SIDES {
                if touching(&body_rects[b], side, &head_rects[h]) {
                    by_side[b][side as usize].push(heads[h]);
                }
            }
        }));
        let mut strips: Vec<StripEntry> = Vec::new();
        let mut by_nets_and_size: HashMap<StripKey, Vec<usize>> = HashMap::new();
        for (b, sides) in by_side.into_iter().enumerate() {
            let non_empty = sides.iter().filter(|s| !s.is_empty()).count();
            let has_x =
                !sides[Side::Left as usize].is_empty() && !sides[Side::Right as usize].is_empty();
            let has_y =
                !sides[Side::Bottom as usize].is_empty() && !sides[Side::Top as usize].is_empty();
            if non_empty != 2 || has_x == has_y {
                continue;
            }
            let direction = if has_x { Direction::X } else { Direction::Y };
            let (first_side, second_side) = direction.ends();
            let (Some(a), Some(b_net)) = (
                single_net(&sides[first_side as usize], shapes),
                single_net(&sides[second_side as usize], shapes),
            ) else {
                continue;
            };
            let (w, h) = body_rects[b].spans();
            let size = match direction {
                Direction::X => (h, w),
                Direction::Y => (w, h),
            };
            let mut on: Vec<usize> = sides[first_side as usize]
                .iter()
                .chain(&sides[second_side as usize])
                .copied()
                .collect();
            on.sort_unstable();
            on.dedup();
            let (n0, n1) = either_way(a, b_net);
            by_nets_and_size
                .entry(((n0.to_owned(), n1.to_owned()), size))
                .or_default()
                .push(strips.len());
            strips.push(StripEntry {
                body: b,
                nets: [a.to_owned(), b_net.to_owned()],
                size,
                heads: on,
                overlapping: overlapping[b],
            });
        }
        CellStrips {
            body_rects,
            strips,
            by_nets_and_size,
            markers: HashMap::new(),
        }
    }

    fn ensure_marker(&mut self, marker_layer: &str, shapes: &[Land]) {
        if self.markers.contains_key(marker_layer) {
            return;
        }
        let marker_rects: Vec<Rect> = shapes
            .iter()
            .filter(|(layer, _, net)| layer == marker_layer && net.is_empty())
            .map(|(_, rect, _)| *rect)
            .collect();
        let mut over: Vec<Vec<Rect>> = vec![Vec::new(); self.body_rects.len()];
        counted(meeting::each(&self.body_rects, &marker_rects, 0, |b, m| {
            counted(1);
            if marker_rects[m].overlaps(&self.body_rects[b]) {
                over[b].push(marker_rects[m]);
            }
        }));
        let covered: Vec<bool> = self
            .body_rects
            .iter()
            .zip(over)
            .map(|(body, rects)| rect_covered_by(body, &rects))
            .collect();
        self.markers.insert(marker_layer.to_owned(), covered);
    }
}

/// Of each query, a matched resistor of a placed cell, its strips among
/// that cell's `drawn` shapes, each its layer, place and net: an unlabeled
/// body of its `body` layer whose heads, the shapes of its `head` layer with
/// a net that touch it from outside along positive-length stretches of
/// exactly two opposite ends (each end of one net), lie on the query's
/// `nets`, whose `(width_nm, length_nm)` from those opposite ends matches
/// `size`, and whose body coverage by each distinguishing marker layer
/// matches `markers`. Any matched strip whose body has positive-area overlap
/// with another unlabeled body rectangle on `body` is counted in
/// `Strips::overlapping` so callers can refuse uncountable overlapping
/// bodies instead of deduplicating or miscounting them.
///
/// Complexity per `(cell, body, head)` with `S` total shapes in `drawn[cell]`,
/// `B` unlabeled bodies on `body`, and `H` net-labeled heads on `head` (after
/// scanning `S` shapes once to collect bodies and heads):
/// - Body–body overlap sweep: `O(B log B + P_b)` where `P_b` is the number of
///   edge-touching or overlapping body–body pairs visited by `meeting::each`.
/// - Head sweep + per-body head sorting:
///   `O((B + H) log(B + H) + P_h + sum_b d_b log d_b)` where `P_h` is the
///   number of edge-touching or overlapping body–head pairs visited by
///   `meeting::each` (including zero-area edge contacts) and `d_b` is the
///   number of touching heads of body `b` (`sum_b d_b log d_b <= P_h log H`).
/// - Per queried distinguishing marker layer with `M` unlabeled marker shapes:
///   `O(S + (B + M) log(B + M) + P_m + P_m^+ log P_m^+)` where `S` is the
///   cell's total shape count scanned once to collect unlabeled shapes on
///   that marker layer, `P_m <= B * M` is the number of edge-touching or
///   overlapping body–marker pairs visited by `meeting::each` (including
///   zero-area edge contacts before positive-area overlap filtering), and
///   `P_m^+ <= P_m` is the number of positive-area overlapping body–marker
///   pairs passed to the `O(K log K)` segment-tree coverage sweep
///   (`rect_covered_by`).
pub fn strips(drawn: &[Vec<Land>], queries: &[StripQuery]) -> Vec<Strips> {
    let mut by_cell: HashMap<(usize, String, String), CellStrips> = HashMap::new();
    let mut out = Vec::with_capacity(queries.len());
    for query in queries {
        let cell_strips = CellStrips::indexed(
            &mut by_cell,
            &drawn[query.cell],
            (query.cell, &query.body, &query.head),
            query.markers.iter().map(|(layer, _)| layer.as_str()),
        );
        let (n0, n1) = either_way(&query.nets[0], &query.nets[1]);
        let lookup = ((n0.to_owned(), n1.to_owned()), query.size);
        looked();
        let candidates = cell_strips
            .by_nets_and_size
            .get(&lookup)
            .map_or(&[][..], Vec::as_slice);
        let mut count = 0usize;
        let mut overlapping = 0usize;
        let mut heads = Vec::new();
        let mut seen_heads: HashSet<usize> = HashSet::new();
        for strip in candidates.iter().map(|&k| &cell_strips.strips[k]) {
            let present: BTreeSet<&str> = (query.markers.iter())
                .map(|(layer, _)| layer.as_str())
                .filter(|layer| cell_strips.markers[*layer][strip.body])
                .collect();
            if !query.marked(&present) {
                continue;
            }
            count += 1;
            if strip.overlapping {
                overlapping += 1;
            }
            if count == 1 {
                heads.extend(strip.heads.iter().copied());
            } else {
                if seen_heads.is_empty() {
                    seen_heads.extend(heads.iter().copied());
                }
                for &k in &strip.heads {
                    if seen_heads.insert(k) {
                        heads.push(k);
                    }
                }
            }
        }
        out.push(Strips {
            count,
            overlapping,
            heads,
        });
    }
    out
}

/// Of each of `asked`, a placed cell and a pair of its layers, every strip
/// among that cell's
/// `drawn` shapes, in the order of their bodies there, as `strips` finds
/// them, of any nets and size, with the asked markers over each, for the
/// caller to hold each to the resistor that the record names at its body.
/// Each cell's strips on each pair of layers are found once, as `strips`
/// finds them, so that the cell costs its shapes, not its strips times its
/// resistors (`each_drawn_strip_is_found_once`).
pub fn drawn_strips(drawn: &[Vec<Land>], asked: &[StripLayers]) -> Vec<Vec<Strip>> {
    let mut by_cell: HashMap<(usize, String, String), CellStrips> = HashMap::new();
    asked
        .iter()
        .map(|layers| {
            let cell_strips = CellStrips::indexed(
                &mut by_cell,
                &drawn[layers.cell],
                (layers.cell, &layers.body, &layers.head),
                layers.markers.iter().map(String::as_str),
            );
            (cell_strips.strips.iter())
                .map(|strip| Strip {
                    body: cell_strips.body_rects[strip.body],
                    nets: strip.nets.clone(),
                    size: strip.size,
                    overlapping: strip.overlapping,
                    heads: strip.heads.clone(),
                    markers: (layers.markers.iter())
                        .filter(|layer| cell_strips.markers[layer.as_str()][strip.body])
                        .cloned()
                        .collect(),
                })
                .collect()
        })
        .collect()
}

/// How far `shapes`, one conductor's of the cut's net, enclose `cut` on
/// every side, in nm: the least, over its four sides, of how far they reach
/// past the side along its whole length; -1 where they don't cover the cut
/// (the Python's `enclosure`).
pub fn enclosure(cut: &Rect, shapes: &[Rect]) -> i64 {
    enclosure_and_strips(cut, shapes).0
}

/// Computes [`enclosure`] together with each side's maximal achieved strip
/// (`Some(strip)` when `reach > 0`, `None` when `reach == 0` or uncovered).
fn enclosure_and_strips(cut: &Rect, shapes: &[Rect]) -> (i64, [Option<Rect>; 4]) {
    let covered =
        |r: &Rect| geometry::covered::<()>(r, shapes.iter().map(|s| Ok(*s))).unwrap_or(false);
    if !covered(cut) {
        return (-1, [None; 4]);
    }
    let [x0, y0, x1, y1] = [cut.x0, cut.y0, cut.x1, cut.y1].map(i128::from);
    let mut least: Option<i128> = None;
    let mut achieved: [Option<Rect>; 4] = [None; 4];
    for (side, slot) in achieved.iter_mut().enumerate() {
        let mut ends: Vec<i128> = shapes
            .iter()
            .map(|r| match side {
                0 => x0 - i128::from(r.x0),
                1 => i128::from(r.x1) - x1,
                2 => y0 - i128::from(r.y0),
                _ => i128::from(r.y1) - y1,
            })
            .filter(|&e| e > 0)
            .collect();
        ends.sort_unstable();
        ends.dedup();
        let mut reach = 0i128;
        let mut last_strip = None;
        for d in ends {
            let strip = match side {
                0 => (x0 - d, y0, x0, y1),
                1 => (x1, y0, x1 + d, y1),
                2 => (x0, y0 - d, x1, y0),
                _ => (x0, y1, x1, y1 + d),
            };
            // A strip within the shapes' reach holds 64 bits, as they do.
            let narrow = |v: i128| i64::try_from(v).expect("within a shape's reach");
            let strip = Rect {
                x0: narrow(strip.0),
                y0: narrow(strip.1),
                x1: narrow(strip.2),
                y1: narrow(strip.3),
            };
            if !covered(&strip) {
                break;
            }
            reach = d;
            last_strip = Some(strip);
        }
        *slot = last_strip;
        least = Some(least.map_or(reach, |l: i128| l.min(reach)));
    }
    (
        i64::try_from(least.unwrap_or(0)).unwrap_or(i64::MAX),
        achieved,
    )
}

/// The cell's shapes by layer, to ask how a conductor encloses a cut,
/// each net's shapes indexed where they are first asked for.
pub struct Enclosures {
    layers: Layers,
    holders: Option<HashMap<String, Vec<Option<usize>>>>,
    nets: Nets,
}

impl Enclosures {
    pub fn new(layers: Layers) -> Enclosures {
        Enclosures {
            layers,
            holders: None,
            nets: Nets::default(),
        }
    }

    /// As [`Enclosures::new`], carrying parallel direct-instance holder
    /// indices per layer so [`Enclosures::enclosure_with_holder`] can verify
    /// that every enclosing conductor shape belongs to the same holder.
    pub fn with_holders(
        layers: Layers,
        holders: HashMap<String, Vec<Option<usize>>>,
    ) -> Enclosures {
        Enclosures {
            layers,
            holders: Some(holders),
            nets: Nets::default(),
        }
    }

    /// How `layer`'s shapes of `net` near `cut`, by `REACH_NM` past it,
    /// enclose it: those that touch its reach where `touching`, as the
    /// findings read them, else those that overlap it, as the judgements do;
    /// None where the reach passes 64 bits, which the Python's `grown`
    /// refused, of the judgements only where a shape of the net was held to
    /// it.
    pub fn enclosure(&mut self, cut: &Rect, net: &str, layer: &str, touching: bool) -> Option<i64> {
        let held = self
            .nets
            .of(&self.layers, self.holders.as_ref(), layer, net);
        // The judgements' Python grew the cut only to hold a shape of its
        // net to it.
        if !touching && held.rects.is_empty() {
            return Some(enclosure(cut, &[]));
        }
        let reach = cut.checked_grown(REACH_NM, REACH_NM)?.ok()?;
        let near: Vec<Rect> = held
            .touching(&reach)
            .into_iter()
            .map(|i| held.rects[i])
            .filter(|r| touching || r.overlaps(&reach))
            .collect();
        Some(enclosure(cut, &near))
    }

    /// As [`Enclosures::enclosure`], returning `Some((enclosure_nm, holder))`
    /// where `holder` equals `expected` iff `expected` is `Some(inst)` and
    /// every near shape on `layer` overlapping `cut` or any of the four
    /// maximal achieved side strips belongs to `Some(inst)`.
    pub fn enclosure_with_holder(
        &mut self,
        cut: &Rect,
        net: &str,
        layer: &str,
        touching: bool,
        expected: Option<usize>,
    ) -> Option<(i64, Option<usize>)> {
        let held = self
            .nets
            .of(&self.layers, self.holders.as_ref(), layer, net);
        if !touching && held.rects.is_empty() {
            return Some((enclosure(cut, &[]), expected));
        }
        let reach = cut.checked_grown(REACH_NM, REACH_NM)?.ok()?;
        let near_indices: Vec<usize> = held
            .touching(&reach)
            .into_iter()
            .filter(|&i| touching || held.rects[i].overlaps(&reach))
            .collect();
        let near: Vec<Rect> = near_indices.iter().map(|&i| held.rects[i]).collect();
        let (value, strips) = enclosure_and_strips(cut, &near);
        let holder = expected.filter(|&inst| {
            if self.holders.is_none() {
                return false;
            }
            for &i in &near_indices {
                let r = &held.rects[i];
                let contributes =
                    r.overlaps(cut) || strips.iter().flatten().any(|strip| r.overlaps(strip));
                if contributes && held.holders.get(i).copied().flatten() != Some(inst) {
                    return false;
                }
            }
            true
        });
        Some((value, holder))
    }
}

#[cfg(test)]
thread_local! {
    /// How many shapes the check has held to a device, a cut or a body, and
    /// the sweeps' steps, for the count tests; and how many strips' lookups
    /// it made, for `each_strip_reads_its_own_heads`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    counted(1);
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

fn looked() {
    #[cfg(test)]
    LOOKED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "matched_cuts_tests.rs"]
mod tests;
