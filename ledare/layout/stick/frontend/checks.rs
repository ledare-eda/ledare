// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a variant that read the [`Variant`] that `resolve` builds
//! (stick_format.md, "Each variant checks"): the order of joins, the nets,
//! which rows a wire names, the pins, the gaps, the orders, and each
//! statement's checks, as stick_format.md's "Intents, and where each
//! statement is checked" assigns them to `resolve`. The symmetry
//! statements' are [`crate::symmetry`]'s.
//!
//! None of them knows a distance, a shape or a gate: they read the written
//! order. A column's place left to right is its place in its frame's
//! `columns`, frames left to right, and a band's left and right ends the
//! places of its `left_end` and `right_end`; a line's height is its place in
//! its frame's `rows`, a row's own tracks around it, and a column's height
//! runs from the highest line that joins it to the lowest, and on to an
//! edge that it reaches.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::document::Span;
use crate::facts::{DeviceKind, Facts};
use crate::order::{self, Extent, Kind, Order, Place, Spot};
use crate::variant::*;

/// A place left to right: a frame's index, then an index in its `columns`.
pub(crate) type X = (usize, usize);

/// Why the written order forces two columns of one frame apart across x,
/// so that a `mirror_y` cannot pair them at one x.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ForcedApart {
    /// Metal on these layers overlaps in height, so `columns` orders the
    /// first left of the second directly.
    Overlap(Vec<String>),
    /// A `left_of` statement orders the first left of the second directly.
    LeftOf,
    /// A chain of bound orders (through an intervening column, a shared band
    /// or `left_of`) forces the first left of the second.
    BoundChain,
}

/// What the checks read of the variant's written order.
pub(crate) struct Index<'v> {
    pub variant: &'v Variant,
    /// Each frame's lines, top to bottom: its bands and tracks, a row's own
    /// tracks around it.
    pub lines: Vec<Vec<Id>>,
    /// Each line's frame and its place in that frame's lines.
    pub line: BTreeMap<Id, (usize, usize)>,
    /// Each frame's bands, top to bottom.
    pub bands: Vec<Vec<Id>>,
    /// Each column's place.
    pub column: BTreeMap<Id, X>,
    /// Each band's ends: the places of its `left_end` and its `right_end`.
    pub ends: BTreeMap<Id, (X, X)>,
    /// What joins each column: the line where, the via, and the layer of
    /// what it joins there (a wire's, m1 for a rail, a strap's).
    pub landings: BTreeMap<Id, Vec<(Id, Id, String)>>,
    /// Column vias bracketed with contacts of a `Def::Cells` row on the
    /// column's own layer: in expansion such a landing can become a flush
    /// cell-pin node (with no orderable metal of its own) or continue an
    /// upright rail pin (splitting the column into separate runs).
    pub flush_cell_vias: BTreeSet<Id>,
    /// Column vias bracketed with contacts of a `Def::Cells` row on any layer:
    /// in expansion such a landing stands at the placed pin's y-range within
    /// the row of cells (flush `Pin`, `Via.at(Pin)`, or `Via.on` between pins).
    pub cells_pin_vias: BTreeSet<Id>,
    /// Each column's height in its frame's lines, top and bottom, an edge
    /// that it reaches past every line; the full frame span `(-1, len)` for
    /// one whose landings are all in other frames, whose heights the text
    /// doesn't relate to this frame's lines; `None` for one with no landings
    /// and no `to` edges.
    pub span: BTreeMap<Id, (isize, isize)>,
    /// The layers that each net has metal on, as written: its wires',
    /// columns' and straps', m1 for its rails, at each of its columns'
    /// landings every layer from the one that it lands on to its own, and
    /// at a row's or a passive row's contacts every layer from m1 to the
    /// wire's or the strap's. Of a landing on a row of cells' pins, only
    /// the wire's or the strap's own layer: the pins are the children's,
    /// on layers that the front end doesn't know, so the via stack from a
    /// pin is in [`Index::maybe`] and not here.
    pub layers: BTreeMap<String, BTreeSet<String>>,
    /// The layers that each net may have metal on: its `layers`, and of
    /// each landing on a row of cells' pins every layer from m1 to the
    /// wire's or the strap's, as the via from a pin, on a layer that the
    /// front end doesn't know, rises to the route and never falls to it
    /// (the expansion refuses a pin above its route's layer: `pinned`). A verdict
    /// that these and `layers` settle alike is the front end's; one that
    /// they don't, a pin's layer decides.
    pub maybe: BTreeMap<String, BTreeSet<String>>,
    /// The PDK's metals, bottom up.
    pub metals: Vec<String>,
    /// The pairs that the written order binds of a column and a band whose
    /// height it reaches, but one that it is unordered against, and where
    /// `columns` puts it: [`Bound::End`]'s, which [`bound`] gives the
    /// `Variant`.
    pub end_pairs: Vec<(Id, Id, Against)>,
    /// The pairs of columns that the written order binds, frame by frame
    /// in the order of `columns`: two columns of one frame whose metal on
    /// one layer overlaps in height, the first written left of the second,
    /// and those layers, [`Bound::Columns`]'s.
    pub column_pairs: Vec<(Id, Id, Vec<String>)>,
    /// The order of the variant's places, from its bound relations
    /// ([`order`]).
    pub order: Order,
    /// Columns with at least one landing in a frame other than their declaring
    /// frame (either foreign-only or mixed own-and-foreign).
    has_foreign: BTreeSet<Id>,
    /// Foreign-only columns (no landings in their declaring frame and at least
    /// one landing in another frame): `Some(lf)` if every landing lies in one
    /// single foreign frame `lf`, or `None` if landings span two or more
    /// foreign frames. Absent when the column has an own-frame landing or no
    /// landings at all.
    foreign_only: BTreeMap<Id, Option<usize>>,
    /// The authored vertical partial order across frames (`above`, run
    /// membership, frame lines, and cell edges), built lazily on the first
    /// cross-frame height query so single-frame diagrams pay nothing for it.
    vertical: OnceCell<VerticalOrder>,
    /// Groups of rails in different frames held at one height by `align_axes`
    /// or inter-frame rail straps (`Variant::aligned_rail_groups`).
    pub aligned_groups: Vec<AlignedRails>,
    /// Map from each aligned rail `Id` to its index in `aligned_groups`.
    pub aligned_rails: BTreeMap<Id, usize>,
}

/// A node of the authored vertical relation graph ([`VerticalOrder`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum VNode {
    /// Cell's top edge (`Edge::Top`), strictly above every interior point.
    Top,
    /// Cell's bottom edge (`Edge::Bottom`), strictly below every interior point.
    Bottom,
    /// Upper boundary of a physical band (`Row`, `Resistors`, `Capacitors`,
    /// `CapacitorUnits`, `Diodes`, `Cells`, or standalone `Rail`).
    BandTop(Id),
    /// Lower boundary of a physical band.
    BandBot(Id),
    /// Center height of a `Def::Rail` (including a passive row's body rail),
    /// lying within its physical band's `[BandTop, BandBot]`.
    RailY(Id),
    /// A landing via (`Def::Via`).
    Via(Id),
    /// A straight horizontal run segment of a wire (`wire_id`, `segment_index`).
    WireRun(Id, usize),
    /// Entry hub for a track's wires on one layer (`track_id`, `layer_id`),
    /// receiving strict edges from higher tracks of the same frame and layer
    /// and feeding this track's wire runs weakly.
    TrackLayerIn(Id, usize),
    /// Exit hub for a track's wires on one layer (`track_id`, `layer_id`),
    /// receiving weak edges from this track's wire runs and feeding lower
    /// tracks of the same frame and layer strictly.
    TrackLayerOut(Id, usize),
    /// An empty track (`Def::Track` with no wires), bounded by surrounding bands.
    EmptyTrack(Id),
    /// A straight horizontal run segment of a side-by-side strap (`strap_index`, `segment_index`).
    StrapRun(usize, usize),
}

/// Forward and reverse reachability bitsets cached for one anchor node `u`.
///
/// - `fwd_weak`: nodes `x` with `u ≽ x` (including `u` itself).
/// - `fwd_strict`: nodes `x` with `u ≻ x` (path with at least one strict edge).
/// - `rev_weak`: nodes `x` with `x ≽ u` (including `u` itself).
/// - `rev_strict`: nodes `x` with `x ≻ u` (path with at least one strict edge).
struct Reach {
    fwd_weak: Vec<u64>,
    fwd_strict: Vec<u64>,
    rev_weak: Vec<u64>,
    rev_strict: Vec<u64>,
}

/// Authored vertical relations across frames (`above`, horizontal and vertical
/// run membership, within-frame band/track orders, and cell edges).
///
/// Built lazily only when a cross-frame height query requires it, with linear
/// same-frame track-layer chains and lazy anchor-memoized forward/reverse BFS
/// reachability so querying a foreign column against `T` local lines or
/// columns takes `O(V + E)` once per foreign station rather than `O(T^2)` or
/// `O(V * (V + E))`.
struct VerticalOrder {
    /// Mapping from passive-row body rails to their parent row band.
    body_parent: BTreeMap<Id, Id>,
    /// Straight horizontal run nodes of each wire.
    wire_runs: BTreeMap<Id, Vec<VNode>>,
    /// Compact node index table.
    ids: BTreeMap<VNode, usize>,
    top_idx: usize,
    bot_idx: usize,
    weak_adj: Vec<Vec<usize>>,
    strict_adj: Vec<Vec<usize>>,
    rev_weak_adj: Vec<Vec<usize>>,
    rev_strict_adj: Vec<Vec<usize>>,
    /// Lazily memoized forward/reverse reachability per queried anchor index.
    reach_cache: RefCell<BTreeMap<usize, Reach>>,
}

struct VGraph {
    ids: BTreeMap<VNode, usize>,
    nodes: Vec<VNode>,
    weak_adj: Vec<Vec<usize>>,
    strict_adj: Vec<Vec<usize>>,
    rev_weak_adj: Vec<Vec<usize>>,
    rev_strict_adj: Vec<Vec<usize>>,
    top_idx: usize,
    bot_idx: usize,
}

impl VGraph {
    fn new() -> VGraph {
        let mut g = VGraph {
            ids: BTreeMap::new(),
            nodes: Vec::new(),
            weak_adj: Vec::new(),
            strict_adj: Vec::new(),
            rev_weak_adj: Vec::new(),
            rev_strict_adj: Vec::new(),
            top_idx: 0,
            bot_idx: 1,
        };
        g.top_idx = g.intern(VNode::Top);
        g.bot_idx = g.intern(VNode::Bottom);
        g
    }

    fn intern(&mut self, n: VNode) -> usize {
        if let Some(&i) = self.ids.get(&n) {
            return i;
        }
        let i = self.nodes.len();
        self.ids.insert(n, i);
        self.nodes.push(n);
        self.weak_adj.push(Vec::new());
        self.strict_adj.push(Vec::new());
        self.rev_weak_adj.push(Vec::new());
        self.rev_strict_adj.push(Vec::new());
        i
    }

    fn add_weak(&mut self, u: VNode, w: VNode) {
        let (ui, wi) = (self.intern(u), self.intern(w));
        if ui != wi && ui != self.bot_idx && wi != self.top_idx {
            self.weak_adj[ui].push(wi);
            self.rev_weak_adj[wi].push(ui);
        }
    }

    fn add_strict(&mut self, u: VNode, w: VNode) {
        let (ui, wi) = (self.intern(u), self.intern(w));
        if ui != wi && ui != self.bot_idx && wi != self.top_idx {
            self.strict_adj[ui].push(wi);
            self.rev_strict_adj[wi].push(ui);
        }
    }

    fn add_equal(&mut self, u: VNode, w: VNode) {
        self.add_weak(u, w);
        self.add_weak(w, u);
    }
}

impl VerticalOrder {
    fn build(ix: &Index<'_>) -> VerticalOrder {
        let v = ix.variant;
        let mut body_parent: BTreeMap<Id, Id> = BTreeMap::new();
        for (idx, thing) in v.things.iter().enumerate() {
            let id = Id(idx as u32);
            match &thing.def {
                Def::Resistors(r) => {
                    body_parent.insert(r.body, id);
                }
                Def::Diodes(d) => {
                    body_parent.insert(d.body, id);
                }
                _ => {}
            }
        }
        let phys = |band: Id| body_parent.get(&band).copied().unwrap_or(band);
        let mut g = VGraph::new();

        // 1. Frame bands and rails.
        let mut wire_runs: BTreeMap<Id, Vec<VNode>> = BTreeMap::new();
        for &frame_id in &v.frames {
            let frame = v.frame(frame_id);
            let mut phys_bands: Vec<(usize, Id)> = Vec::new();
            for (row_pos, &id) in frame.rows.iter().enumerate() {
                if matches!(v.thing(id).def, Def::Track(_)) || body_parent.contains_key(&id) {
                    continue;
                }
                g.add_weak(VNode::BandTop(id), VNode::BandBot(id));
                phys_bands.push((row_pos, id));
            }
            for pair in phys_bands.windows(2) {
                g.add_strict(VNode::BandBot(pair[0].1), VNode::BandTop(pair[1].1));
            }
            // Rails (standalone and passive-row body rails).
            for &id in &frame.rows {
                if let Def::Rail(rail) = &v.thing(id).def {
                    let p = phys(id);
                    g.add_weak(VNode::BandTop(p), VNode::RailY(id));
                    g.add_weak(VNode::RailY(id), VNode::BandBot(p));
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            g.add_equal(VNode::Via(*via), VNode::RailY(id));
                        }
                    }
                }
            }
            let nearest_before = |row_pos: usize| -> Option<Id> {
                let idx = phys_bands.partition_point(|&(p, _)| p < row_pos);
                idx.checked_sub(1).map(|i| phys_bands[i].1)
            };
            let nearest_after = |row_pos: usize| -> Option<Id> {
                let idx = phys_bands.partition_point(|&(p, _)| p <= row_pos);
                phys_bands.get(idx).map(|&(_, id)| id)
            };

            // 2. Tracks and wires within `frame`.
            let mut bind_track =
                |track_id: Id, row_pos: usize, own_row: Option<Id>, g: &mut VGraph| {
                    let Def::Track(track) = &v.thing(track_id).def else {
                        return;
                    };
                    let prev_band = nearest_before(row_pos);
                    let next_band = nearest_after(row_pos);
                    if track.wires.is_empty() {
                        let et = VNode::EmptyTrack(track_id);
                        g.intern(et);
                        if let Some(pb) = prev_band {
                            g.add_strict(VNode::BandBot(pb), et);
                        }
                        if let Some(nb) = next_band {
                            g.add_strict(et, VNode::BandTop(nb));
                        }
                        return;
                    }
                    for &wire_id in &track.wires {
                        let wire = v.wire(wire_id);
                        let mut segs: Vec<VNode> = Vec::new();
                        let mut cur_seg: Option<usize> = None;
                        let mut next_seg: usize = 0;
                        for item in &wire.joins {
                            let has_cells = item.joins().iter().any(|j| match j {
                                Join::Contacts(c) => ix.cells(c.of),
                                Join::Gate(g) => ix.cells(g.of),
                                _ => false,
                            });
                            if has_cells {
                                cur_seg = None;
                                for join in item.joins() {
                                    if let Join::Via(via) = join {
                                        let run = VNode::WireRun(wire_id, next_seg);
                                        next_seg += 1;
                                        segs.push(run);
                                        g.add_equal(VNode::Via(*via), run);
                                    }
                                }
                            } else {
                                let s = *cur_seg.get_or_insert_with(|| {
                                    let s = next_seg;
                                    next_seg += 1;
                                    segs.push(VNode::WireRun(wire_id, s));
                                    s
                                });
                                let run = VNode::WireRun(wire_id, s);
                                g.intern(run);
                                for join in item.joins() {
                                    if let Join::Via(via) = join {
                                        g.add_equal(VNode::Via(*via), run);
                                    }
                                }
                            }
                        }
                        if segs.is_empty() {
                            let run = VNode::WireRun(wire_id, 0);
                            segs.push(run);
                            g.intern(run);
                        }
                        let own_is_cells =
                            own_row.is_some_and(|r| matches!(v.thing(r).def, Def::Cells(_)));
                        let wire_lands_on_cells =
                            |band: Id| -> bool {
                                own_is_cells
                                    && matches!(v.thing(band).def, Def::Cells(_))
                                    && wire.joins.iter().flat_map(Item::joins).any(
                                        |j| matches!(j, Join::Contacts(c) if c.of.band == band),
                                    )
                            };
                        for &run in &segs {
                            if let Some(pb) = prev_band {
                                if wire_lands_on_cells(pb) {
                                    g.add_weak(VNode::BandTop(pb), run);
                                } else {
                                    g.add_strict(VNode::BandBot(pb), run);
                                }
                            }
                            if let Some(nb) = next_band {
                                if wire_lands_on_cells(nb) {
                                    g.add_weak(run, VNode::BandBot(nb));
                                } else {
                                    g.add_strict(run, VNode::BandTop(nb));
                                }
                            }
                        }
                        wire_runs.insert(wire_id, segs);
                    }
                };

            for (row_pos, &id) in frame.rows.iter().enumerate() {
                match &v.thing(id).def {
                    Def::Track(_) => bind_track(id, row_pos, None, &mut g),
                    Def::Row(Row { above, below, .. }) | Def::Cells(Cells { above, below, .. }) => {
                        for &t in above.iter().chain(below) {
                            bind_track(t, row_pos, Some(id), &mut g);
                        }
                    }
                    _ => {}
                }
            }
        }

        // Same-frame `Bound::Tracks`: two tracks of a frame on each layer where
        // both have wires strictly order every run of the upper wire above
        // every run of the lower wire. Encode this in `O(T * |layers| + W)`
        // edges via per-(track, layer) entry/exit hubs rather than `O(T^2)`
        // pairwise edges: `run -> Out(t_i, L) ≻ In(t_{i+1}, L) -> run`, with
        // `In(t_i, L) ≽ Out(t_i, L)` for transitive chaining across gaps while
        // keeping runs on the same track unrelated to each other.
        let mut layer_ids: BTreeMap<String, usize> = BTreeMap::new();
        for f_lines in &ix.lines {
            let mut prev_out: BTreeMap<usize, VNode> = BTreeMap::new();
            for &line_id in f_lines {
                let Def::Track(track) = &v.thing(line_id).def else {
                    continue;
                };
                let mut by_layer: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
                for &w in &track.wires {
                    let layer = &v.wire(w).layer;
                    let next_id = layer_ids.len();
                    let lid = *layer_ids.entry(layer.clone()).or_insert(next_id);
                    by_layer.entry(lid).or_default().push(w);
                }
                for (lid, wires) in by_layer {
                    let in_node = VNode::TrackLayerIn(line_id, lid);
                    let out_node = VNode::TrackLayerOut(line_id, lid);
                    g.add_weak(in_node, out_node);
                    if let Some(prev) = prev_out.insert(lid, out_node) {
                        g.add_strict(prev, in_node);
                    }
                    for w in wires {
                        if let Some(runs) = wire_runs.get(&w) {
                            for &run in runs {
                                g.add_weak(run, out_node);
                                g.add_weak(in_node, run);
                            }
                        }
                    }
                }
            }
        }

        // 3. Side-by-side straps (frame straps and layout straps).
        for (si, strap) in all_straps(v).enumerate() {
            if Index::vertical(strap) {
                continue;
            }
            let band_line = ix.strap_line(strap).map(&phys);
            let mut segs: Vec<VNode> = Vec::new();
            let mut cur_seg: Option<usize> = None;
            let mut next_seg: usize = 0;
            for item in &strap.joins {
                let has_cells = item.joins().iter().any(|j| match j {
                    StrapJoin::Contacts(c) => ix.cells(c.of),
                    StrapJoin::Gate(g) => ix.cells(g.of),
                    _ => false,
                });
                if has_cells {
                    cur_seg = None;
                    for join in item.joins() {
                        match join {
                            StrapJoin::Via(via) => {
                                let run = VNode::StrapRun(si, next_seg);
                                next_seg += 1;
                                segs.push(run);
                                g.add_equal(VNode::Via(*via), run);
                                for j2 in item.joins() {
                                    if let StrapJoin::Contacts(c) = j2 {
                                        let p = phys(c.of.band);
                                        g.add_weak(VNode::BandTop(p), run);
                                        g.add_weak(run, VNode::BandBot(p));
                                    }
                                }
                            }
                            StrapJoin::Rail(Landing { rail, .. }) => {
                                let run = VNode::StrapRun(si, next_seg);
                                next_seg += 1;
                                segs.push(run);
                                g.add_equal(VNode::RailY(*rail), run);
                            }
                            _ => {}
                        }
                    }
                } else {
                    let s = *cur_seg.get_or_insert_with(|| {
                        let s = next_seg;
                        next_seg += 1;
                        segs.push(VNode::StrapRun(si, s));
                        s
                    });
                    let run = VNode::StrapRun(si, s);
                    g.intern(run);
                    for join in item.joins() {
                        match join {
                            StrapJoin::Via(via) => {
                                g.add_equal(VNode::Via(*via), run);
                            }
                            StrapJoin::Rail(Landing { rail, .. }) => {
                                g.add_equal(VNode::RailY(*rail), run);
                            }
                            StrapJoin::Contacts(c) => {
                                let p = phys(c.of.band);
                                g.add_weak(VNode::BandTop(p), run);
                                g.add_weak(run, VNode::BandBot(p));
                            }
                            StrapJoin::Gate(gate) => {
                                let p = phys(gate.of.band);
                                g.add_weak(VNode::BandTop(p), run);
                                g.add_weak(run, VNode::BandBot(p));
                            }
                        }
                    }
                }
            }
            if let Some(p) = band_line {
                for run in segs {
                    g.add_weak(VNode::BandTop(p), run);
                    g.add_weak(run, VNode::BandBot(p));
                }
            }
        }

        // 3b. Cross-frame rail alignment (`align_axes` and inter-frame rail
        //     straps without `layout(align = ...)`).
        for group in &ix.aligned_groups {
            for pair in group.rails.windows(2) {
                g.add_equal(VNode::RailY(pair[0]), VNode::RailY(pair[1]));
            }
        }

        // 4. Same-column stations and within-frame vertical chains, in `O(K log K)`
        //    with `O(K)` edges per column by chaining adjacent sorted landings.
        for landings in ix.landings.values() {
            let mut by_frame: BTreeMap<usize, Vec<(usize, Id)>> = BTreeMap::new();
            for &(line, via, _) in landings {
                g.intern(VNode::Via(via));
                if let Some(&(f, at)) = ix.line.get(&line) {
                    by_frame.entry(f).or_default().push((at, via));
                }
            }
            for mut stations in by_frame.into_values() {
                stations.sort_by_key(|&(at, via)| (at, via));
                for pair in stations.windows(2) {
                    let ((at1, v1), (at2, v2)) = (pair[0], pair[1]);
                    if at1 == at2 {
                        g.add_equal(VNode::Via(v1), VNode::Via(v2));
                    } else {
                        g.add_strict(VNode::Via(v1), VNode::Via(v2));
                    }
                }
            }
        }

        // 5. Explicit `above(a, b, layers)` statements.
        let via_line_frame = |via: Id| -> Option<usize> {
            let col = v.via(via).column;
            ix.landings.get(&col)?.iter().find_map(|(line, landed, _)| {
                (*landed == via).then(|| ix.line.get(line).map(|&(f, _)| f))?
            })
        };
        let via_has_layer = |via: Id, layer: &str| -> bool {
            if ix.flush_cell_vias.contains(&via) {
                return false;
            }
            let col = v.via(via).column;
            let Some(line) = ix.landings.get(&col).and_then(|ls| {
                ls.iter()
                    .find_map(|&(l, landed, _)| (landed == via).then_some(l))
            }) else {
                return false;
            };
            ix.station_spans_layer(col, line, layer)
        };
        let above_nodes = |id: Id, layer: &str, as_upper: bool| -> Vec<VNode> {
            match &v.thing(id).def {
                Def::Via(_) => via_has_layer(id, layer)
                    .then_some(VNode::Via(id))
                    .into_iter()
                    .collect(),
                Def::Wire(wire) => {
                    if wire.layer == layer {
                        wire_runs.get(&id).cloned().unwrap_or_default()
                    } else {
                        wire.joins
                            .iter()
                            .flat_map(Item::joins)
                            .filter_map(|j| match j {
                                Join::Via(via) if via_has_layer(*via, layer) => {
                                    Some(VNode::Via(*via))
                                }
                                _ => None,
                            })
                            .collect()
                    }
                }
                Def::Track(track) => {
                    let mut out = Vec::new();
                    for &w in &track.wires {
                        let wire = v.wire(w);
                        if wire.layer == layer {
                            out.extend(wire_runs.get(&w).into_iter().flatten().copied());
                        } else {
                            for join in wire.joins.iter().flat_map(Item::joins) {
                                if let Join::Via(via) = join
                                    && via_has_layer(*via, layer)
                                {
                                    out.push(VNode::Via(*via));
                                }
                            }
                        }
                    }
                    out
                }
                Def::Column(c) => {
                    if c.layer == layer && ix.column_has_vertical_segment(id) {
                        if (as_upper && c.to.contains(&Edge::Bottom))
                            || (!as_upper && c.to.contains(&Edge::Top))
                        {
                            return Vec::new();
                        }
                        ix.landings
                            .get(&id)
                            .into_iter()
                            .flatten()
                            .map(|(_, via, _)| VNode::Via(*via))
                            .collect()
                    } else {
                        ix.landings
                            .get(&id)
                            .into_iter()
                            .flatten()
                            .filter(|(_, via, _)| via_has_layer(*via, layer))
                            .map(|(_, via, _)| VNode::Via(*via))
                            .collect()
                    }
                }
                _ => Vec::new(),
            }
        };

        for s in &v.statements {
            let StatementKind::Above { a, b, layers } = &s.kind else {
                continue;
            };
            // Two joins of one column in two frames order the column's vertical
            // run directly regardless of `layers` (`stations.rs::column_order`),
            // except when both land on aligned rails held at one height (which
            // `ordered` refuses as contradictory).
            if let (Def::Via(va), Def::Via(vb)) = (&v.thing(*a).def, &v.thing(*b).def)
                && va.column == vb.column
                && let (Some(fa), Some(fb)) = (via_line_frame(*a), via_line_frame(*b))
                && fa != fb
            {
                let via_line = |via: Id| {
                    ix.landings
                        .get(&va.column)?
                        .iter()
                        .find_map(|&(line, l, _)| (l == via).then_some(line))
                };
                if let (Some(la), Some(lb)) = (via_line(*a), via_line(*b))
                    && ix.same_station_height(la, lb)
                {
                    continue;
                }
                g.add_strict(VNode::Via(*a), VNode::Via(*b));
                continue;
            }
            let selected: &[String] = layers.as_deref().unwrap_or(&ix.metals);
            for layer in selected {
                let ups = above_nodes(*a, layer, true);
                if ups.is_empty() {
                    continue;
                }
                let dns = above_nodes(*b, layer, false);
                if dns.is_empty() {
                    continue;
                }
                for &u in &ups {
                    for &d in &dns {
                        g.add_strict(u, d);
                    }
                }
            }
        }

        VerticalOrder {
            body_parent,
            wire_runs,
            ids: g.ids,
            top_idx: g.top_idx,
            bot_idx: g.bot_idx,
            weak_adj: g.weak_adj,
            strict_adj: g.strict_adj,
            rev_weak_adj: g.rev_weak_adj,
            rev_strict_adj: g.rev_strict_adj,
            reach_cache: RefCell::new(BTreeMap::new()),
        }
    }

    fn has_bit(bits: &[u64], idx: usize) -> bool {
        (bits[idx / 64] & (1u64 << (idx % 64))) != 0
    }

    /// Computes weak and strict reachability bitsets from `src` over the given
    /// weak/strict adjacency lists in `O(V + E)`.
    fn bfs_direction(
        src: usize,
        weak_adj: &[Vec<usize>],
        strict_adj: &[Vec<usize>],
    ) -> (Vec<u64>, Vec<u64>) {
        let n = weak_adj.len();
        let words = n.div_ceil(64);
        let mut weak = vec![0u64; words];
        let mut strict = vec![0u64; words];
        weak[src / 64] |= 1u64 << (src % 64);
        let mut queue = Vec::new();
        queue.push(src);
        let mut head = 0;
        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            for &nxt in weak_adj[cur].iter().chain(&strict_adj[cur]) {
                if (weak[nxt / 64] & (1u64 << (nxt % 64))) == 0 {
                    weak[nxt / 64] |= 1u64 << (nxt % 64);
                    queue.push(nxt);
                }
            }
        }
        let mut s_queue = Vec::new();
        for &reached in &queue {
            for &nxt in &strict_adj[reached] {
                if (strict[nxt / 64] & (1u64 << (nxt % 64))) == 0 {
                    strict[nxt / 64] |= 1u64 << (nxt % 64);
                    s_queue.push(nxt);
                }
            }
        }
        let mut s_head = 0;
        while s_head < s_queue.len() {
            let cur = s_queue[s_head];
            s_head += 1;
            for &nxt in weak_adj[cur].iter().chain(&strict_adj[cur]) {
                if (strict[nxt / 64] & (1u64 << (nxt % 64))) == 0 {
                    strict[nxt / 64] |= 1u64 << (nxt % 64);
                    s_queue.push(nxt);
                }
            }
        }
        (weak, strict)
    }

    /// Ensures forward and reverse reachability from `anchor` are cached.
    fn ensure_reach(&self, anchor: usize) {
        if self.reach_cache.borrow().contains_key(&anchor) {
            return;
        }
        let (fwd_weak, fwd_strict) = Self::bfs_direction(anchor, &self.weak_adj, &self.strict_adj);
        let (rev_weak, rev_strict) =
            Self::bfs_direction(anchor, &self.rev_weak_adj, &self.rev_strict_adj);
        self.reach_cache.borrow_mut().insert(
            anchor,
            Reach {
                fwd_weak,
                fwd_strict,
                rev_weak,
                rev_strict,
            },
        );
    }

    /// Whether `a` is proven strictly above `b` with no contradictory cycle,
    /// computing/reusing reachability anchored at `a` when `anchor_is_a` is
    /// true (or at `b` otherwise, preferring an already-cached endpoint).
    fn strictly_above_anchored(&self, a: VNode, b: VNode, anchor_is_a: bool) -> bool {
        let (Some(&ia), Some(&ib)) = (self.ids.get(&a), self.ids.get(&b)) else {
            return false;
        };
        if ia == ib {
            return false;
        }
        // `Top` has in-degree 0 and `Bottom` has out-degree 0, so neither can
        // lie on any interior path or cycle.
        if ia == self.top_idx || ib == self.bot_idx {
            return true;
        }
        if ia == self.bot_idx || ib == self.top_idx {
            return false;
        }
        let use_a = {
            let cache = self.reach_cache.borrow();
            if cache.contains_key(&ia) {
                true
            } else if cache.contains_key(&ib) {
                false
            } else {
                anchor_is_a
            }
        };
        if use_a {
            self.ensure_reach(ia);
            let cache = self.reach_cache.borrow();
            let r = &cache[&ia];
            Self::has_bit(&r.fwd_strict, ib) && !Self::has_bit(&r.rev_weak, ib)
        } else {
            self.ensure_reach(ib);
            let cache = self.reach_cache.borrow();
            let r = &cache[&ib];
            Self::has_bit(&r.rev_strict, ia) && !Self::has_bit(&r.fwd_weak, ia)
        }
    }

    /// Whether two non-empty vertical extents `sa` and `sb` are proven
    /// vertically disjoint: every point of one strictly above every point of
    /// the other. Anchors reachability on `sa` when `anchor_a` is true (or
    /// `sb` otherwise) so repeated queries against one foreign column reuse
    /// its cached reachability.
    fn disjoint(&self, sa: &[VNode], sb: &[VNode], anchor_a: bool) -> bool {
        if sa.is_empty() || sb.is_empty() {
            return false;
        }
        let a_above_b = sa.iter().all(|&a| {
            sb.iter()
                .all(|&b| self.strictly_above_anchored(a, b, anchor_a))
        });
        if a_above_b {
            return true;
        }
        sb.iter().all(|&b| {
            sa.iter()
                .all(|&a| self.strictly_above_anchored(b, a, !anchor_a))
        })
    }

    /// Whether every node in `stations` is proven strictly above `line`.
    fn strictly_above_line(&self, v: &Variant, stations: &[VNode], line: Id) -> bool {
        if stations.is_empty() {
            return false;
        }
        match &v.thing(line).def {
            Def::Track(track) => {
                if track.wires.is_empty() {
                    let et = VNode::EmptyTrack(line);
                    return stations
                        .iter()
                        .all(|&s| self.strictly_above_anchored(s, et, true));
                }
                let runs: Vec<VNode> = track
                    .wires
                    .iter()
                    .flat_map(|w| self.wire_runs.get(w).into_iter().flatten().copied())
                    .collect();
                !runs.is_empty()
                    && stations.iter().all(|&s| {
                        runs.iter()
                            .all(|&r| self.strictly_above_anchored(s, r, true))
                    })
            }
            _ => {
                let p = self.body_parent.get(&line).copied().unwrap_or(line);
                let bt = VNode::BandTop(p);
                stations
                    .iter()
                    .all(|&s| self.strictly_above_anchored(s, bt, true))
            }
        }
    }

    /// Whether every node in `stations` is proven strictly below `line`.
    fn strictly_below_line(&self, v: &Variant, stations: &[VNode], line: Id) -> bool {
        if stations.is_empty() {
            return false;
        }
        match &v.thing(line).def {
            Def::Track(track) => {
                if track.wires.is_empty() {
                    let et = VNode::EmptyTrack(line);
                    return stations
                        .iter()
                        .all(|&s| self.strictly_above_anchored(et, s, false));
                }
                let runs: Vec<VNode> = track
                    .wires
                    .iter()
                    .flat_map(|w| self.wire_runs.get(w).into_iter().flatten().copied())
                    .collect();
                !runs.is_empty()
                    && stations.iter().all(|&s| {
                        runs.iter()
                            .all(|&r| self.strictly_above_anchored(r, s, false))
                    })
            }
            _ => {
                let p = self.body_parent.get(&line).copied().unwrap_or(line);
                let bb = VNode::BandBot(p);
                stations
                    .iter()
                    .all(|&s| self.strictly_above_anchored(bb, s, false))
            }
        }
    }

    /// Whether a vertical extent `stations` is proven vertically disjoint from
    /// `line` (a band or track).
    fn disjoint_from_line(&self, v: &Variant, stations: &[VNode], line: Id) -> bool {
        self.strictly_above_line(v, stations, line) || self.strictly_below_line(v, stations, line)
    }

    /// Whether a vertical extent `stations` is proven entirely above, or
    /// entirely below, the entire contiguous interval `lines` (never sitting
    /// between or straddling lines inside it).
    fn disjoint_from_interval(&self, v: &Variant, stations: &[VNode], lines: &[Id]) -> bool {
        if stations.is_empty() || lines.is_empty() {
            return false;
        }
        lines
            .iter()
            .all(|&line| self.strictly_above_line(v, stations, line))
            || lines
                .iter()
                .all(|&line| self.strictly_below_line(v, stations, line))
    }

    #[cfg(test)]
    fn edge_count(&self) -> usize {
        self.weak_adj.iter().map(Vec::len).sum::<usize>()
            + self.strict_adj.iter().map(Vec::len).sum::<usize>()
    }

    #[cfg(test)]
    fn cached_anchors(&self) -> usize {
        self.reach_cache.borrow().len()
    }
}

impl<'v> Index<'v> {
    pub(crate) fn new(variant: &'v Variant, facts: &Facts) -> Index<'v> {
        let aligned_groups = variant.aligned_rail_groups();
        let mut aligned_rails = BTreeMap::new();
        for (gi, g) in aligned_groups.iter().enumerate() {
            for &r in &g.rails {
                aligned_rails.insert(r, gi);
            }
        }
        let mut index = Index {
            variant,
            lines: Vec::new(),
            line: BTreeMap::new(),
            bands: Vec::new(),
            column: BTreeMap::new(),
            ends: BTreeMap::new(),
            landings: BTreeMap::new(),
            flush_cell_vias: BTreeSet::new(),
            cells_pin_vias: BTreeSet::new(),
            span: BTreeMap::new(),
            layers: BTreeMap::new(),
            maybe: BTreeMap::new(),
            metals: facts.pdk.metals.clone(),
            end_pairs: Vec::new(),
            column_pairs: Vec::new(),
            order: Order::new(&BTreeMap::new(), &[], &[], BTreeSet::new()),
            has_foreign: BTreeSet::new(),
            foreign_only: BTreeMap::new(),
            vertical: OnceCell::new(),
            aligned_groups,
            aligned_rails,
        };
        for (f, &frame) in variant.frames.iter().enumerate() {
            let frame = variant.frame(frame);
            let mut lines = Vec::new();
            let mut bands = Vec::new();
            for &id in &frame.rows {
                match &variant.thing(id).def {
                    Def::Row(Row { above, below, .. }) | Def::Cells(Cells { above, below, .. }) => {
                        lines.extend(above);
                        lines.push(id);
                        lines.extend(below);
                        bands.push(id);
                    }
                    Def::Track(_) => lines.push(id),
                    _ => {
                        lines.push(id);
                        bands.push(id);
                    }
                }
            }
            for (at, &id) in lines.iter().enumerate() {
                index.line.insert(id, (f, at));
            }
            index.lines.push(lines);
            index.bands.push(bands);
            let mut lefts = BTreeMap::new();
            for (at, entry) in frame.columns.iter().enumerate() {
                match entry {
                    ColumnsEntry::Column(id) => {
                        index.column.insert(*id, (f, at));
                    }
                    ColumnsEntry::LeftEnd(bands) => {
                        for band in bands {
                            lefts.insert(*band, (f, at));
                        }
                    }
                    ColumnsEntry::RightEnd(bands) => {
                        for band in bands {
                            if let Some(&left) = lefts.get(band) {
                                index.ends.insert(*band, (left, (f, at)));
                            }
                        }
                    }
                }
            }
        }
        // What joins each column, and the layers of each net.
        for (id, thing) in variant.things.iter().enumerate() {
            let id = Id(id as u32);
            match &thing.def {
                Def::Wire(wire) => {
                    index.metal(&wire.net, &wire.layer);
                    for item in &wire.joins {
                        if let Item::Group(joins) = item
                            && joins.iter().any(|j| match j {
                                Join::Contacts(c) => index.cells(c.of),
                                Join::Gate(g) => index.cells(g.of),
                                _ => false,
                            })
                        {
                            for join in joins {
                                if let Join::Via(via) = join
                                    && variant.column(variant.via(*via).column).layer == wire.layer
                                {
                                    index.flush_cell_vias.insert(*via);
                                }
                            }
                        }
                    }
                    for join in wire.joins.iter().flat_map(Item::joins) {
                        match join {
                            Join::Via(via) => {
                                index.land(variant.via(*via).column, wire.track, *via, &wire.layer);
                            }
                            // Contacts and gate straps land through every
                            // layer from m1 to the wire's; a cell's pin
                            // through layers that its child knows.
                            Join::Contacts(c) if index.cells(c.of) => {
                                index.pinned(&wire.net, &wire.layer);
                            }
                            Join::Contacts(_) | Join::Gate(_) => {
                                for layer in index.between("m1", &wire.layer) {
                                    index.metal(&wire.net, &layer);
                                }
                            }
                            Join::End(_) => {}
                        }
                    }
                }
                Def::Rail(rail) => {
                    index.metal(&rail.net, "m1");
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            index.land(variant.via(*via).column, id, *via, "m1");
                        }
                    }
                }
                Def::Column(column) => index.metal(&column.net, &column.layer),
                _ => {}
            }
        }
        for strap in all_straps(variant) {
            index.metal(&strap.net, &strap.layer);
            for item in &strap.joins {
                if let Item::Group(joins) = item
                    && joins.iter().any(|j| match j {
                        StrapJoin::Contacts(c) => index.cells(c.of),
                        StrapJoin::Gate(g) => index.cells(g.of),
                        _ => false,
                    })
                {
                    for join in joins {
                        if let StrapJoin::Via(via) = join {
                            index.cells_pin_vias.insert(*via);
                            if variant.column(variant.via(*via).column).layer == strap.layer {
                                index.flush_cell_vias.insert(*via);
                            }
                        }
                    }
                }
            }
            let joins = || strap.joins.iter().flat_map(Item::joins);
            if joins().any(|j| matches!(j, StrapJoin::Contacts(c) if index.cells(c.of))) {
                index.pinned(&strap.net, &strap.layer);
            }
            if joins().any(|j| match j {
                StrapJoin::Contacts(c) => !index.cells(c.of),
                StrapJoin::Gate(_) => true,
                _ => false,
            }) {
                for layer in index.between("m1", &strap.layer) {
                    index.metal(&strap.net, &layer);
                }
            }
            if let Some(line) = index.strap_line(strap) {
                for join in strap.joins.iter().flat_map(Item::joins) {
                    if let StrapJoin::Via(via) = join {
                        index.land(variant.via(*via).column, line, *via, &strap.layer);
                    }
                }
            }
        }
        let columns: Vec<Id> = index.column.keys().copied().collect();
        for &id in &columns {
            let (f, _) = index.column[&id];
            let mut foreign: Option<Option<usize>> = None;
            let mut has_own = false;
            for (line, ..) in index.landings.get(&id).into_iter().flatten() {
                let Some(&(lf, _)) = index.line.get(line) else {
                    continue;
                };
                if lf == f {
                    has_own = true;
                    continue;
                }
                foreign = match foreign {
                    None => Some(Some(lf)),
                    Some(Some(prev)) if prev == lf => Some(Some(lf)),
                    _ => Some(None),
                };
            }
            if let Some(kind) = foreign {
                index.has_foreign.insert(id);
                if !has_own {
                    index.foreign_only.insert(id, kind);
                }
            }
        }
        for id in columns {
            let (f, _) = index.column[&id];
            let span = if index.foreign_only_frame(id).is_some() {
                // Landings are all in other frames, whose heights the text
                // doesn't relate to frame `f`'s lines: the column may stand
                // at any height of frame `f`.
                Some((-1, index.lines[f].len() as isize))
            } else {
                index.span_in_frame(id, f)
            };
            if let Some(span) = span {
                index.span.insert(id, span);
            }
        }
        // Each column against each band of its frame whose height it
        // reaches, but one that it is unordered against: frame by frame,
        // in the order of `columns`, each column's bands top to bottom.
        let mut end_pairs = Vec::new();
        let mut released = BTreeSet::new();
        let written: Vec<Id> = variant
            .frames
            .iter()
            .flat_map(|&f| variant.frame(f).columns.iter())
            .filter_map(|entry| match entry {
                ColumnsEntry::Column(id) => Some(*id),
                _ => None,
            })
            .collect();
        for column in written {
            let Some(&at) = index.column.get(&column) else {
                continue;
            };
            let unordered = &variant.column(column).unordered;
            for &band in unordered {
                released.insert((column, band));
            }
            for &band in &index.bands[at.0] {
                if unordered.contains(&band) {
                    continue;
                }
                let Some(&(left, right)) = index.ends.get(&band) else {
                    continue;
                };
                if !index.reaches_line(column, band) {
                    continue;
                }
                let against = if at < left {
                    Against::Left
                } else if at > right {
                    Against::Right
                } else {
                    Against::Within
                };
                end_pairs.push((column, band, against));
            }
        }
        // Each two columns of a frame whose metal overlaps in height.
        let mut column_pairs = Vec::new();
        for &frame in &variant.frames {
            let columns: Vec<Id> = variant
                .frame(frame)
                .columns
                .iter()
                .filter_map(|entry| match entry {
                    ColumnsEntry::Column(id) => Some(*id),
                    _ => None,
                })
                .collect();
            for (i, &left) in columns.iter().enumerate() {
                for &right in &columns[i + 1..] {
                    let layers = index.columns_overlap(left, right, None);
                    if !layers.is_empty() {
                        column_pairs.push((left, right, layers));
                    }
                }
            }
        }
        let ordered: Vec<(Id, Id)> = column_pairs
            .iter()
            .filter(|(l, r, _)| !index.cells_pin_only_overlap(*l, *r))
            .map(|(l, r, _)| (*l, *r))
            .collect();
        index.order = Order::new(&index.ends, &ordered, &end_pairs, released);
        index.column_pairs = column_pairs;
        index.end_pairs = end_pairs;
        index
    }

    /// Whether `of` is a row of cells', or a half of one, whose contacts
    /// are its instances' pins.
    fn cells(&self, of: Of) -> bool {
        matches!(self.variant.thing(of.band).def, Def::Cells(_))
    }

    fn metal(&mut self, net: &str, layer: &str) {
        self.layers
            .entry(net.to_string())
            .or_default()
            .insert(layer.to_string());
        self.maybe
            .entry(net.to_string())
            .or_default()
            .insert(layer.to_string());
    }

    /// Records a landing of `net`'s route on `layer` on a row of cells'
    /// pins: the route's layer for certain, and every layer below it to m1
    /// maybe, as the via from a pin rises to the route: the expansion lands
    /// a wire or a strap on a pin by a via up from it, or on it on the
    /// route's own layer, and refuses a pin above its route's layer (its
    /// `run.rs`, and `joins.rs`'s `strap_end`), which this relies on. Were
    /// the expansion to land a route on a pin above it, by a via down, the
    /// layers above the route would be maybe too, the route's layers would
    /// no longer settle a `width`'s checks ([`Checker::routed`]), and that
    /// change would have to add a check of a net's and its partner's widths
    /// on the placed pins' layers, which no later stage makes.
    fn pinned(&mut self, net: &str, layer: &str) {
        self.metal(net, layer);
        for below in self.between("m1", layer) {
            self.maybe.entry(net.to_string()).or_default().insert(below);
        }
    }

    /// Records that `via` joins `column` to what stands on `line`, on
    /// `from`, and that the column's net has metal on each layer between.
    fn land(&mut self, column: Id, line: Id, via: Id, from: &str) {
        let c = self.variant.column(column);
        for layer in self.between(from, &c.layer) {
            self.metal(&c.net, &layer);
        }
        self.landings
            .entry(column)
            .or_default()
            .push((line, via, from.to_string()));
    }

    /// The layers that a via between `a` and `b` has metal on: the metals
    /// from the lower to the higher, both ends included; the two alone where
    /// either is no metal of the PDK's.
    pub(crate) fn between(&self, a: &str, b: &str) -> Vec<String> {
        let at = |l: &str| self.metals.iter().position(|m| m == l);
        match (at(a), at(b)) {
            (Some(x), Some(y)) => self.metals[x.min(y)..=x.max(y)].to_vec(),
            _ => {
                let mut both = vec![a.to_string(), b.to_string()];
                both.dedup();
                both
            }
        }
    }

    /// Lazily builds and returns the cross-frame [`VerticalOrder`].
    fn vertical_order(&self) -> &VerticalOrder {
        self.vertical.get_or_init(|| VerticalOrder::build(self))
    }

    #[cfg(test)]
    pub(crate) fn vertical_built(&self) -> bool {
        self.vertical.get().is_some()
    }

    #[cfg(test)]
    pub(crate) fn vertical_edge_count(&self) -> usize {
        self.vertical.get().map_or(0, VerticalOrder::edge_count)
    }

    #[cfg(test)]
    pub(crate) fn vertical_cached_anchors(&self) -> usize {
        self.vertical.get().map_or(0, VerticalOrder::cached_anchors)
    }

    /// Whether `column` has at least one landing in a frame other than its
    /// declaring frame (either foreign-only or mixed own-and-foreign).
    pub(crate) fn has_foreign_landing(&self, column: Id) -> bool {
        !self.has_foreign.is_empty() && self.has_foreign.contains(&column)
    }

    /// Where `column` has no landings in its own frame and at least one
    /// landing in another frame: `Some(Some(lf))` if all of its landings lie
    /// in the single foreign frame `lf`, or `Some(None)` if they span two or
    /// more foreign frames; `None` when it has an own-frame landing or no
    /// landings at all.
    pub(crate) fn foreign_only_frame(&self, column: Id) -> Option<Option<usize>> {
        if self.foreign_only.is_empty() {
            return None;
        }
        self.foreign_only.get(&column).copied()
    }

    /// `column`'s vertical span in `frame`'s lines, from its landings in
    /// `frame` and its `to` edges; `None` when it has neither.
    pub(crate) fn span_in_frame(&self, column: Id, frame: usize) -> Option<(isize, isize)> {
        let c = self.variant.column(column);
        let mut top: Option<isize> = None;
        let mut bottom: Option<isize> = None;
        for (line, ..) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == frame
            {
                let at = at as isize;
                top = Some(top.map_or(at, |t| t.min(at)));
                bottom = Some(bottom.map_or(at, |b| b.max(at)));
            }
        }
        if c.to.contains(&Edge::Top) {
            top = Some(-1);
            bottom = bottom.or(Some(-1));
        }
        if c.to.contains(&Edge::Bottom) {
            bottom = Some(self.lines[frame].len() as isize);
            top = top.or(bottom);
        }
        top.zip(bottom)
    }

    /// The metal of `column` in `frame`'s lines, by layer and height: its
    /// own layer along its span in `frame`, and at each landing in `frame`,
    /// every layer from what it lands on to its own.
    fn metal_in_frame(&self, column: Id, frame: usize) -> Vec<(String, isize, isize)> {
        let c = self.variant.column(column);
        let mut metal = Vec::new();
        if let Some((top, bottom)) = self.span_in_frame(column, frame) {
            metal.push((c.layer.clone(), top, bottom));
        }
        for (line, _, from) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == frame
            {
                for layer in self.between(from, &c.layer) {
                    metal.push((layer, at as isize, at as isize));
                }
            }
        }
        metal
    }

    /// All vertical station nodes of `column` across all frames (every landing
    /// via plus `Top` / `Bottom` for its `to` edges).
    fn column_vnodes(&self, column: Id) -> Vec<VNode> {
        let c = self.variant.column(column);
        let mut nodes = Vec::new();
        if c.to.contains(&Edge::Top) {
            nodes.push(VNode::Top);
        }
        for (_, via, _) in self.landings.get(&column).into_iter().flatten() {
            nodes.push(VNode::Via(*via));
        }
        if c.to.contains(&Edge::Bottom) {
            nodes.push(VNode::Bottom);
        }
        nodes
    }

    /// Effective vertical span of `column` in its declaring frame `f`'s line
    /// indices, mirroring expansion's per-end run bounds (`orders.rs`,
    /// `column_metal_in`):
    /// - For columns with no foreign landings, `self.span[column]`.
    /// - For foreign-only columns, full-frame `(-1, lines[f].len())`.
    /// - For mixed own-and-foreign columns, each end stays anchored at its
    ///   extreme own-frame landing (`own_top` / `own_bot`) when `VerticalOrder`
    ///   proves every foreign landing strictly on the interior side of that end
    ///   (and the column has no `to` edge on that side), and otherwise falls
    ///   back to `-1` / `lines[f].len()`.
    pub(crate) fn effective_span(&self, column: Id) -> Option<(isize, isize)> {
        if !self.has_foreign_landing(column) || self.foreign_only_frame(column).is_some() {
            return self.span.get(&column).copied();
        }
        let &(f, _) = self.column.get(&column)?;
        let c = self.variant.column(column);
        let own_aligned_groups: BTreeSet<usize> = self
            .landings
            .get(&column)
            .into_iter()
            .flatten()
            .filter_map(|&(line, ..)| {
                let &(lf, _) = self.line.get(&line)?;
                (lf == f).then(|| self.aligned_rail_group(line)).flatten()
            })
            .collect();
        let mut own_top: Option<usize> = None;
        let mut own_bot: Option<usize> = None;
        let mut own_top_vias: Vec<Id> = Vec::new();
        let mut own_bot_vias: Vec<Id> = Vec::new();
        let mut foreign_vias: Vec<Id> = Vec::new();
        for &(line, via, _) in self.landings.get(&column).into_iter().flatten() {
            let Some(&(lf, at)) = self.line.get(&line) else {
                continue;
            };
            if lf == f {
                match own_top {
                    None => {
                        own_top = Some(at);
                        own_top_vias.push(via);
                    }
                    Some(t) if at < t => {
                        own_top = Some(at);
                        own_top_vias.clear();
                        own_top_vias.push(via);
                    }
                    Some(t) if at == t => own_top_vias.push(via),
                    _ => {}
                }
                match own_bot {
                    None => {
                        own_bot = Some(at);
                        own_bot_vias.push(via);
                    }
                    Some(b) if at > b => {
                        own_bot = Some(at);
                        own_bot_vias.clear();
                        own_bot_vias.push(via);
                    }
                    Some(b) if at == b => own_bot_vias.push(via),
                    _ => {}
                }
            } else if !self
                .aligned_rail_group(line)
                .is_some_and(|g| own_aligned_groups.contains(&g))
            {
                foreign_vias.push(via);
            }
        }
        let full_top = -1isize;
        let full_bot = self.lines[f].len() as isize;
        let vertical = self.vertical_order();
        let top = if c.to.contains(&Edge::Top) {
            full_top
        } else if let Some(t) = own_top
            && foreign_vias.iter().all(|&vf| {
                own_top_vias.iter().any(|&vt| {
                    vertical.strictly_above_anchored(VNode::Via(vt), VNode::Via(vf), true)
                })
            })
        {
            t as isize
        } else {
            full_top
        };
        let bottom = if c.to.contains(&Edge::Bottom) {
            full_bot
        } else if let Some(b) = own_bot
            && foreign_vias.iter().all(|&vf| {
                own_bot_vias.iter().any(|&vb| {
                    vertical.strictly_above_anchored(VNode::Via(vf), VNode::Via(vb), false)
                })
            })
        {
            b as isize
        } else {
            full_bot
        };
        Some((top, bottom))
    }

    /// Metal extents of `column` for cross-frame overlap comparison: its own
    /// layer with both its effective line-index span in its declaring frame
    /// (`effective_span`, matching expansion's per-end run bounds) and all of
    /// its stations (`column_vnodes`), plus its own-frame landing via pads
    /// (including every metal layer merged into an aligned-rail station at a
    /// local landing, while keeping unmerged foreign landing via pads
    /// unprojected, as in [`Index::metal_of`]).
    fn foreign_metal_extents(&self, column: Id) -> Vec<(String, isize, isize, Vec<VNode>)> {
        let c = self.variant.column(column);
        let mut extents = Vec::new();
        if let Some((top, bottom)) = self.effective_span(column) {
            let stations = self.column_vnodes(column);
            if !stations.is_empty() {
                extents.push((c.layer.clone(), top, bottom, stations));
            }
        }
        let Some(&(f, _)) = self.column.get(&column) else {
            return extents;
        };
        let landings = self.landings.get(&column).map(Vec::as_slice).unwrap_or(&[]);
        let mut group_layers: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for (line, _, from) in landings {
            if let Some(gi) = self.aligned_rail_group(*line) {
                group_layers.entry(gi).or_default().push(from.as_str());
            }
        }
        let mut seen: BTreeSet<(String, isize)> = BTreeSet::new();
        for (line, via, from) in landings {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == f
            {
                let at = at as isize;
                let sources: Vec<&str> = match self.aligned_rail_group(*line) {
                    Some(gi) => group_layers
                        .get(&gi)
                        .cloned()
                        .unwrap_or_else(|| vec![from.as_str()]),
                    None => vec![from.as_str()],
                };
                for src in sources {
                    for layer in self.between(src, &c.layer) {
                        if seen.insert((layer.clone(), at)) {
                            extents.push((layer, at, at, vec![VNode::Via(*via)]));
                        }
                    }
                }
            }
        }
        extents
    }

    /// Overlap of columns `a` and `b` when at least one has a foreign-frame
    /// landing (foreign-only or mixed) and they do not share a single foreign
    /// frame: requires both line-index overlap under `effective_span` (matching
    /// expansion's per-end run bounds, including `Def::Cells` `above`/`below`
    /// tracks) and non-disjointness in [`VerticalOrder`].
    fn foreign_columns_overlap(&self, a: Id, b: Id, layers: Option<&[String]>) -> Vec<String> {
        let ea = self.foreign_metal_extents(a);
        let eb = self.foreign_metal_extents(b);
        let vertical = self.vertical_order();
        // Prefer anchoring reachability on the column with foreign landings
        // (usually fewer stations) so comparing one cross-frame column against
        // many local columns caches and reuses its reachability once.
        let anchor_a = match (self.has_foreign_landing(a), self.has_foreign_landing(b)) {
            (true, false) => true,
            (false, true) => false,
            _ => ea.len() <= eb.len(),
        };
        let mut found: Vec<String> = Vec::new();
        for (layer, ta, ba, sa) in &ea {
            let named = layers.is_none_or(|l| l.contains(layer));
            if named
                && !found.contains(layer)
                && eb.iter().any(|(lb, tb, bb, sb)| {
                    lb == layer && *ta <= *bb && *tb <= *ba && !vertical.disjoint(sa, sb, anchor_a)
                })
            {
                found.push(layer.clone());
            }
        }
        found
    }

    /// The layers on which columns `a` and `b` of one frame overlap in
    /// height, of `layers` where it names them: compared in their shared
    /// foreign frame when both land only in that one other frame, in their own
    /// frame when neither has a foreign landing, and via [`VerticalOrder`]
    /// (with conservative fallback for unresolved heights) otherwise.
    pub(crate) fn columns_overlap(&self, a: Id, b: Id, layers: Option<&[String]>) -> Vec<String> {
        if self.has_foreign.is_empty() {
            return self.overlap(&self.metal_of(a), &self.metal_of(b), layers);
        }
        if let (Some(Some(fa)), Some(Some(fb))) =
            (self.foreign_only_frame(a), self.foreign_only_frame(b))
            && fa == fb
        {
            return self.overlap(
                &self.metal_in_frame(a, fa),
                &self.metal_in_frame(b, fb),
                layers,
            );
        }
        if !self.has_foreign_landing(a) && !self.has_foreign_landing(b) {
            return self.overlap(&self.metal_of(a), &self.metal_of(b), layers);
        }
        self.foreign_columns_overlap(a, b, layers)
    }

    /// The metal of `column` in its frame, by layer and height (top and
    /// bottom in the frame's lines): its own layer along its height, and at
    /// each landing, every layer from what it lands on to its own.
    pub(crate) fn metal_of(&self, column: Id) -> Vec<(String, isize, isize)> {
        let c = self.variant.column(column);
        let mut metal = Vec::new();
        if let Some(&(top, bottom)) = self.span.get(&column) {
            metal.push((c.layer.clone(), top, bottom));
        }
        let Some(&(f, _)) = self.column.get(&column) else {
            return metal;
        };
        for (line, _, from) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == f
            {
                for layer in self.between(from, &c.layer) {
                    metal.push((layer, at as isize, at as isize));
                }
            }
        }
        metal
    }

    /// The line that a strap stands on, side by side: its first rail's, or
    /// the row of its first contacts or gate straps; `None` for a strap of
    /// columns alone.
    pub(crate) fn strap_line(&self, strap: &Strap) -> Option<Id> {
        let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
        joins
            .iter()
            .find_map(|j| match j {
                StrapJoin::Rail(Landing { rail, .. }) => Some(*rail),
                _ => None,
            })
            .or_else(|| {
                joins.iter().find_map(|j| match j {
                    StrapJoin::Contacts(c) => Some(c.of.band),
                    StrapJoin::Gate(g) => Some(g.of.band),
                    _ => None,
                })
            })
    }

    /// Whether a strap joins things one above the other: contacts and gate
    /// straps alone, of two bands or more.
    pub(crate) fn vertical(strap: &Strap) -> bool {
        let mut bands = BTreeSet::new();
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Contacts(c) => bands.insert(c.of.band),
                StrapJoin::Gate(g) => bands.insert(g.of.band),
                _ => return false,
            };
        }
        bands.len() > 1
    }

    /// The frame and place of a line.
    pub(crate) fn height(&self, line: Id) -> Option<(usize, usize)> {
        self.line.get(&line).copied()
    }

    /// Whether column `id`'s height reaches the place `at` of its frame's
    /// lines.
    pub(crate) fn reaches(&self, id: Id, at: isize) -> bool {
        self.span
            .get(&id)
            .is_some_and(|&(top, bottom)| top <= at && at <= bottom)
    }

    /// Whether column `id`'s height reaches `line` of its declaring frame: uses
    /// `self.span` for columns with no foreign-frame landings, and for columns
    /// with any foreign-frame landing (foreign-only or mixed) rules out heights
    /// that [`VerticalOrder`] proves strictly above or strictly below `line`
    /// while keeping the conservative fallback for unresolved heights.
    pub(crate) fn reaches_line(&self, id: Id, line: Id) -> bool {
        let Some(&(f, _)) = self.column.get(&id) else {
            return false;
        };
        let Some(&(lf, at)) = self.line.get(&line) else {
            return false;
        };
        if lf != f {
            return false;
        }
        if !self.has_foreign_landing(id) {
            return self.reaches(id, at as isize);
        }
        let Some((top, bottom)) = self.effective_span(id) else {
            return false;
        };
        if (at as isize) < top || (at as isize) > bottom {
            return false;
        }
        let stations = self.column_vnodes(id);
        !self
            .vertical_order()
            .disjoint_from_line(self.variant, &stations, line)
    }

    /// Whether column `id` may reach the continuous vertical interval spanned
    /// by `lines` (a non-empty slice of lines in `id`'s declaring frame): for
    /// own-frame columns, checks whether `self.span` overlaps any line in
    /// `lines`; for columns with any foreign-frame landing (foreign-only or
    /// mixed), requires `effective_span(id)` to overlap `lines`'s index range
    /// and returns `false` when [`VerticalOrder`] proves every station of `id`
    /// strictly above every line of `lines`, or strictly below every line of
    /// `lines` — never skipping metal that sits between two lines inside the
    /// interval.
    pub(crate) fn reaches_interval(&self, id: Id, lines: &[Id]) -> bool {
        if lines.is_empty() {
            return false;
        }
        if !self.has_foreign_landing(id) {
            return lines.iter().any(|&line| self.reaches_line(id, line));
        }
        let Some(&(f, _)) = self.column.get(&id) else {
            return false;
        };
        let mut min_at = usize::MAX;
        let mut max_at = 0usize;
        for line in lines {
            let Some(&(lf, at)) = self.line.get(line) else {
                return false;
            };
            if lf != f {
                return false;
            }
            min_at = min_at.min(at);
            max_at = max_at.max(at);
        }
        let Some((top, bottom)) = self.effective_span(id) else {
            return false;
        };
        if bottom < min_at as isize || top > max_at as isize {
            return false;
        }
        let stations = self.column_vnodes(id);
        !self
            .vertical_order()
            .disjoint_from_interval(self.variant, &stations, lines)
    }

    /// Whether `column` may reach height `h` (`self.lines[eval_f][h]`) of
    /// `eval_f`: exact `span_in_frame` when every landing of `column` lies in
    /// `eval_f` (or it has none), and `effective_span` (when `eval_f` is
    /// `column`'s declaring frame) plus `!VerticalOrder::disjoint_from_line`
    /// otherwise so cross-frame aggressors whose height cannot be ruled out
    /// stay caught.
    pub(crate) fn column_may_reach_line_in_frame(
        &self,
        column: Id,
        eval_f: usize,
        h: usize,
    ) -> bool {
        let all_in_eval_f = self
            .landings
            .get(&column)
            .into_iter()
            .flatten()
            .all(|(line, ..)| self.line.get(line).is_some_and(|&(lf, _)| lf == eval_f));
        if all_in_eval_f {
            return self
                .span_in_frame(column, eval_f)
                .is_some_and(|(t, b)| t <= h as isize && h as isize <= b);
        }
        if self.column.get(&column).is_some_and(|&(f, _)| f == eval_f)
            && !self
                .effective_span(column)
                .is_some_and(|(t, b)| t <= h as isize && h as isize <= b)
        {
            return false;
        }
        let line = self.lines[eval_f][h];
        let stations = self.column_vnodes(column);
        !self
            .vertical_order()
            .disjoint_from_line(self.variant, &stations, line)
    }

    /// Whether landing `via` is proven vertically disjoint from `line` by
    /// authored vertical relations.
    pub(crate) fn via_disjoint_from_line(&self, via: Id, line: Id) -> bool {
        self.vertical_order()
            .disjoint_from_line(self.variant, &[VNode::Via(via)], line)
    }

    /// Whether landing `via` is proven vertically disjoint from `column` by
    /// authored vertical relations when either column crosses frames (excluding
    /// pairs landing solely in one shared foreign frame, matching
    /// [`Index::columns_overlap`]).
    pub(crate) fn via_disjoint_from_column(&self, via: Id, column: Id) -> bool {
        let via_col = self.variant.via(via).column;
        if let (Some(Some(fa)), Some(Some(fb))) = (
            self.foreign_only_frame(via_col),
            self.foreign_only_frame(column),
        ) && fa == fb
        {
            return false;
        }
        if !self.has_foreign_landing(column) && !self.has_foreign_landing(via_col) {
            return false;
        }
        let stations = self.column_vnodes(column);
        self.vertical_order()
            .disjoint(&[VNode::Via(via)], &stations, true)
    }

    /// Whether `column` has enough stations outside line index `at` of its
    /// declaring frame `frame` (other own-frame landings, foreign-frame
    /// landings, or `to` edges) to potentially span strictly both above and
    /// below `at`.
    fn can_span_both_sides_of(&self, frame: usize, column: Id, at: isize) -> bool {
        let c = self.variant.column(column);
        let mut outside = c.to.len();
        for &(line, ..) in self.landings.get(&column).into_iter().flatten() {
            match self.line.get(&line) {
                Some(&(lf, idx)) if lf == frame && idx as isize == at => {}
                Some(_) => outside += 1,
                None => {}
            }
        }
        outside >= 2
    }

    /// Whether `column` has a bracketed cell-pin landing at `line` (a
    /// `Def::Cells` band).
    fn has_cells_pin_landing(&self, column: Id, line: Id) -> bool {
        self.landings
            .get(&column)
            .into_iter()
            .flatten()
            .any(|(at, via, _)| *at == line && self.cells_pin_vias.contains(via))
    }

    /// Whether every height overlap between `metal_a` (of `col_a`) and
    /// `metal_b` (of `col_b`) in `frame`'s lines meets only at a `Def::Cells`
    /// row where neither interval passes strictly through that row and both
    /// columns land on pins of that row. The front end knows no pin heights, so
    /// whether those two face each other is left to expansion (`orders.rs`,
    /// `facing_on`).
    fn overlap_only_at_cells_pins(
        &self,
        frame: usize,
        col_a: Id,
        metal_a: &[(String, isize, isize)],
        col_b: Id,
        metal_b: &[(String, isize, isize)],
    ) -> bool {
        let mut any = false;
        for (l1, t1, b1) in metal_a {
            for (l2, t2, b2) in metal_b {
                if l1 != l2 || t1 > b2 || t2 > b1 {
                    continue;
                }
                any = true;
                let top = (*t1).max(*t2);
                let bottom = (*b1).min(*b2);
                if top != bottom {
                    return false;
                }
                let Ok(index) = usize::try_from(top) else {
                    return false;
                };
                let Some(&line) = self.lines[frame].get(index) else {
                    return false;
                };
                if !matches!(self.variant.thing(line).def, Def::Cells(_)) {
                    return false;
                }
                if (*t1 < top && top < *b1) || (*t2 < top && top < *b2) {
                    return false;
                }
                if !self.has_cells_pin_landing(col_a, line)
                    || !self.has_cells_pin_landing(col_b, line)
                {
                    return false;
                }
            }
        }
        any
    }

    /// Whether two columns `l` and `r` whose metal overlaps by line index
    /// (in their declaring frame, or in their shared foreign frame when both
    /// land only in that one other frame) meet only at a `Def::Cells` row where
    /// both land on pins of that row, leaving whether their placed y-ranges
    /// overlap to expansion.
    fn cells_pin_only_overlap(&self, l: Id, r: Id) -> bool {
        let (Some(&(fl, _)), Some(&(fr, _))) = (self.column.get(&l), self.column.get(&r)) else {
            return false;
        };
        if fl != fr {
            return false;
        }
        if let (Some(Some(fa)), Some(Some(fb))) =
            (self.foreign_only_frame(l), self.foreign_only_frame(r))
            && fa == fb
        {
            return self.overlap_only_at_cells_pins(
                fa,
                l,
                &self.metal_in_frame(l, fa),
                r,
                &self.metal_in_frame(r, fb),
            );
        }
        if !self.has_foreign_landing(l) && !self.has_foreign_landing(r) {
            return self.overlap_only_at_cells_pins(fl, l, &self.metal_of(l), r, &self.metal_of(r));
        }
        // Mixed/cross-frame case: inspect every non-disjoint overlapping layer
        // extent from `foreign_metal_extents` (matching `foreign_columns_overlap`)
        // and defer to expansion whenever every such overlap meets only at a
        // `Def::Cells` row where neither extent can pass strictly through that
        // row and both columns land on pins of that row. This handles both
        // opposite-direction same-layer runs and different-layer pairs whose
        // only shared metal is one column's cell-pin via against the other's
        // run.
        let el = self.foreign_metal_extents(l);
        let er = self.foreign_metal_extents(r);
        let vertical = self.vertical_order();
        let anchor_l = match (self.has_foreign_landing(l), self.has_foreign_landing(r)) {
            (true, false) => true,
            (false, true) => false,
            _ => el.len() <= er.len(),
        };
        let mut any = false;
        for (l1, t1, b1, s1) in &el {
            for (l2, t2, b2, s2) in &er {
                if l1 != l2 || t1 > b2 || t2 > b1 || vertical.disjoint(s1, s2, anchor_l) {
                    continue;
                }
                any = true;
                let top = (*t1).max(*t2);
                let bottom = (*b1).min(*b2);
                if top != bottom {
                    return false;
                }
                let Ok(index) = usize::try_from(top) else {
                    return false;
                };
                let Some(&line) = self.lines[fl].get(index) else {
                    return false;
                };
                if !matches!(self.variant.thing(line).def, Def::Cells(_)) {
                    return false;
                }
                let l_through = *t1 < top && top < *b1 && self.can_span_both_sides_of(fl, l, top);
                let r_through = *t2 < top && top < *b2 && self.can_span_both_sides_of(fl, r, top);
                if l_through || r_through {
                    return false;
                }
                if !self.has_cells_pin_landing(l, line) || !self.has_cells_pin_landing(r, line) {
                    return false;
                }
            }
        }
        any
    }

    /// The aligned rail group index of `line`, if `line` is a rail held at one
    /// height with rails of other frames by `align_axes` or inter-frame straps.
    pub(crate) fn aligned_rail_group(&self, line: Id) -> Option<usize> {
        self.aligned_rails.get(&line).copied()
    }

    /// Whether lines `a` and `b` stand at one vertical station height for a
    /// column: identical line, or rails in the same aligned rail group.
    pub(crate) fn same_station_height(&self, a: Id, b: Id) -> bool {
        a == b
            || self
                .aligned_rail_group(a)
                .is_some_and(|g| self.aligned_rail_group(b) == Some(g))
    }

    /// Whether `column`'s physical station at `line` (including every aligned
    /// rail join merged into that station) spans `layer` between its landing
    /// layer(s) and `column`'s own layer.
    pub(crate) fn station_spans_layer(&self, column: Id, line: Id, layer: &str) -> bool {
        let c = self.variant.column(column);
        let at_metal = |l: &str| self.metals.iter().position(|m| m == l);
        let target = at_metal(layer);
        let col_level = at_metal(&c.layer);
        self.landings
            .get(&column)
            .into_iter()
            .flatten()
            .any(|(at, _, from)| {
                if !self.same_station_height(line, *at) {
                    return false;
                }
                match (at_metal(from), col_level, target) {
                    (Some(a), Some(b), Some(l)) => a.min(b) <= l && l <= a.max(b),
                    _ => from == layer || c.layer == layer,
                }
            })
    }

    /// Number of distinct vertical stations of `column` across all frames
    /// (distinct landing heights—merging rails in one aligned rail group into
    /// one station—plus `to` edges).
    fn column_station_count(&self, column: Id) -> usize {
        let mut stations: BTreeSet<(Option<usize>, Option<Id>)> = BTreeSet::new();
        for &(line, ..) in self.landings.get(&column).into_iter().flatten() {
            match self.aligned_rail_group(line) {
                Some(g) => {
                    stations.insert((Some(g), None));
                }
                None => {
                    stations.insert((None, Some(line)));
                }
            }
        }
        stations.len() + self.variant.column(column).to.len()
    }

    /// Whether `column` draws at least one vertical segment (two or more
    /// distinct stations among its landings and `to` edges).
    fn column_has_vertical_segment(&self, column: Id) -> bool {
        self.column_station_count(column) >= 2
    }

    /// Whether `column` has a flush cell-pin landing and enough stations (`>= 3`,
    /// i.e. `>= 2` vertical pieces) that continuing an upright rail pin could
    /// split it into two or more separate vertical runs in expansion.
    fn column_may_split_into_runs(&self, column: Id) -> bool {
        self.column_station_count(column) >= 3
            && self
                .landings
                .get(&column)
                .into_iter()
                .flatten()
                .any(|(_, via, _)| self.flush_cell_vias.contains(via))
    }

    /// Whether `column` may be split into separate vertical runs by continuing
    /// an upright cell rail pin (a flush cell-pin landing on a column with
    /// vertical runs). Such columns are left to the expansion's emitted-graph
    /// check rather than treated as one single-x whole in the front end.
    pub(crate) fn column_may_split_on_cells(&self, column: Id) -> bool {
        self.column_has_vertical_segment(column)
            && self
                .landings
                .get(&column)
                .into_iter()
                .flatten()
                .any(|(_, via, _)| self.flush_cell_vias.contains(via))
    }

    /// Layers on which `id` (a column or column via, local or foreign) is
    /// guaranteed to emit orderable metal in expansion's `left_of` handling
    /// (excluding flush cell pins whose `node_layers` are empty).
    fn orderable_layers_of(&self, id: Id) -> BTreeSet<String> {
        match &self.variant.thing(id).def {
            Def::Via(via) => {
                if self.flush_cell_vias.contains(&id) {
                    BTreeSet::new()
                } else {
                    let c = self.variant.column(via.column);
                    let landings = self
                        .landings
                        .get(&via.column)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]);
                    let my_line = landings
                        .iter()
                        .find_map(|&(line, landed, _)| (landed == id).then_some(line));
                    let mut layers = BTreeSet::new();
                    for (line, landed, from) in landings {
                        if *landed == id
                            || my_line.is_some_and(|ml| self.same_station_height(ml, *line))
                        {
                            layers.extend(self.between(from, &c.layer));
                        }
                    }
                    layers
                }
            }
            Def::Column(c) => {
                let mut layers = BTreeSet::new();
                if self.column_has_vertical_segment(id) {
                    layers.insert(c.layer.clone());
                }
                for (_, via, from) in self.landings.get(&id).into_iter().flatten() {
                    if !self.flush_cell_vias.contains(via) {
                        layers.extend(self.between(from, &c.layer));
                    }
                }
                layers
            }
            _ => BTreeSet::new(),
        }
    }

    /// Whether `column` is a single-station foreign-only column landing on a
    /// flush cell pin (for which expansion's `within_item` skips emitting a
    /// `Within` because its node is a `Pin`).
    fn is_foreign_single_flush_cell_pin(&self, column: Id) -> bool {
        self.foreign_only_frame(column).is_some()
            && !self.column_has_vertical_segment(column)
            && self
                .landings
                .get(&column)
                .into_iter()
                .flatten()
                .all(|(_, via, _)| self.flush_cell_vias.contains(via))
    }

    /// Whether the bound order (`Bound::Columns` and `Bound::End`, excluding
    /// columns that may split into multiple runs and `cells_pin_only_overlap`
    /// pairs) transitively forces column `left` strictly left of column
    /// `right`.
    fn bound_columns_forced(&self, left: Id, right: Id) -> bool {
        let (Some(pl), Some(pr)) = (self.column_place(left), self.column_place(right)) else {
            return false;
        };
        if pl.at.0 != pr.at.0 {
            return false;
        }
        let edges: Vec<(Id, Id)> = self
            .column_pairs
            .iter()
            .filter(|(l, r, _)| {
                !self.cells_pin_only_overlap(*l, *r)
                    && !self.column_may_split_into_runs(*l)
                    && !self.column_may_split_into_runs(*r)
            })
            .map(|(l, r, _)| (*l, *r))
            .collect();
        let end_pairs: Vec<(Id, Id, Against)> = self
            .end_pairs
            .iter()
            .copied()
            .filter(|&(col, _, against)| {
                !self.column_may_split_into_runs(col)
                    && !(against == Against::Within && self.is_foreign_single_flush_cell_pin(col))
            })
            .collect();
        let order = Order::new(&self.ends, &edges, &end_pairs, BTreeSet::new());
        order.forced(pl, pr)
    }

    /// Layers on which `id` (a column or column via) is guaranteed to emit
    /// orderable metal in expansion's `left_of` handling (excluding flush cell
    /// pins whose `node_layers` are empty, and excluding columns that a
    /// continued upright cell rail pin may split into separate runs).
    fn guaranteed_orderable_layers(&self, id: Id) -> BTreeSet<String> {
        if matches!(self.variant.thing(id).def, Def::Column(_))
            && self.column_may_split_on_cells(id)
        {
            return BTreeSet::new();
        }
        self.orderable_layers_of(id)
    }

    /// Strict `left_of` column edges within one frame where both named items
    /// (columns or column vias) are guaranteed to emit orderable metal on at
    /// least one selected layer, and neither column may be split into separate
    /// runs by a continued upright cell rail pin. Flush cell-pin and split
    /// cases are left to the expansion's emitted-graph check.
    pub(crate) fn effective_left_of_edges(&self) -> Vec<(Id, Id)> {
        let col_of = |id: Id| match &self.variant.thing(id).def {
            Def::Column(_) => Some(id),
            Def::Via(via) => Some(via.column),
            _ => None,
        };
        let mut edges = Vec::new();
        for s in &self.variant.statements {
            let StatementKind::LeftOf { a, b, layers } = &s.kind else {
                continue;
            };
            let (Some(cx), Some(cy)) = (col_of(*a), col_of(*b)) else {
                continue;
            };
            if cx == cy
                || self.column.get(&cx).map(|p| p.0) != self.column.get(&cy).map(|p| p.0)
                || self.column_may_split_on_cells(cx)
                || self.column_may_split_on_cells(cy)
            {
                continue;
            }
            let lx = self.guaranteed_orderable_layers(*a);
            let ly = self.guaranteed_orderable_layers(*b);
            let shares_layer = lx
                .iter()
                .any(|l| ly.contains(l) && layers.as_ref().is_none_or(|named| named.contains(l)));
            if shares_layer {
                edges.push((cx, cy));
            }
        }
        edges
    }

    /// Whether the written bound order or an effective `left_of` statement
    /// forces two columns `a` and `b` of one frame strictly apart across x:
    /// returns `(left, right, why)` when they cannot stand at one x, excluding
    /// pairs that meet only at pins of one row of cells (whose placed y-ranges
    /// expansion checks) and leaving columns that may split on continued cell
    /// rails to expansion.
    pub(crate) fn columns_forced_apart(&self, a: Id, b: Id) -> Option<(Id, Id, ForcedApart)> {
        if a == b || self.column_may_split_on_cells(a) || self.column_may_split_on_cells(b) {
            return None;
        }
        let (pa, pb) = (self.column_place(a)?, self.column_place(b)?);
        if pa.at.0 != pb.at.0 {
            return None;
        }
        for (left, right, layers) in &self.column_pairs {
            if ((*left == a && *right == b) || (*left == b && *right == a))
                && !self.cells_pin_only_overlap(*left, *right)
            {
                return Some((*left, *right, ForcedApart::Overlap(layers.clone())));
            }
        }
        let left_of_edges = self.effective_left_of_edges();
        for &(cx, cy) in &left_of_edges {
            if (cx == a && cy == b) || (cx == b && cy == a) {
                return Some((cx, cy, ForcedApart::LeftOf));
            }
        }
        let mut edges: Vec<(Id, Id)> = self
            .column_pairs
            .iter()
            .filter(|(l, r, _)| {
                !self.cells_pin_only_overlap(*l, *r)
                    && !self.column_may_split_on_cells(*l)
                    && !self.column_may_split_on_cells(*r)
            })
            .map(|(l, r, _)| (*l, *r))
            .collect();
        edges.extend(left_of_edges);
        let end_pairs: Vec<(Id, Id, Against)> = self
            .end_pairs
            .iter()
            .copied()
            .filter(|(col, ..)| !self.column_may_split_on_cells(*col))
            .collect();
        let order = Order::new(&self.ends, &edges, &end_pairs, BTreeSet::new());
        if order.forced(pa, pb) {
            return Some((a, b, ForcedApart::BoundChain));
        }
        if order.forced(pb, pa) {
            return Some((b, a, ForcedApart::BoundChain));
        }
        None
    }

    /// Finds strict-order contradictions across all effective `mirror_y`
    /// column-equality pairs of frame `frame` (such as transitive chains
    /// `a == mid` and `mid == c` with `left_of(a, c)`, or multi-class cycles
    /// `a == b`, `c == d`, `a < c`, `d < b`). Columns that may split across
    /// continued upright cell rail pins are left to expansion's emitted-graph
    /// check.
    pub(crate) fn mirror_y_transitive_conflicts(
        &self,
        frame: usize,
        equalities: &[(Id, Id, Span)],
    ) -> Vec<(Span, String)> {
        let equalities: Vec<(Id, Id, Span)> = equalities
            .iter()
            .copied()
            .filter(|&(a, b, _)| {
                !self.column_may_split_on_cells(a) && !self.column_may_split_on_cells(b)
            })
            .collect();
        if equalities.is_empty() {
            return Vec::new();
        }
        let mut parent: BTreeMap<Kind, Kind> = BTreeMap::new();
        let find = |parent: &mut BTreeMap<Kind, Kind>, mut k: Kind| -> Kind {
            let mut trail = Vec::new();
            while let Some(&p) = parent.get(&k) {
                if p == k {
                    break;
                }
                trail.push(k);
                k = p;
            }
            for node in trail {
                parent.insert(node, k);
            }
            k
        };
        let mut component_span: BTreeMap<Kind, Span> = BTreeMap::new();
        for &(a, b, range) in &equalities {
            let (ka, kb) = (Kind::Column(a), Kind::Column(b));
            let (ra, rb) = (find(&mut parent, ka), find(&mut parent, kb));
            let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
            parent.insert(merged, root);
            parent.entry(root).or_insert(root);
            let span = [
                component_span.get(&ra).copied(),
                component_span.get(&rb).copied(),
                Some(range),
            ]
            .into_iter()
            .flatten()
            .max_by_key(|s| (s.start, s.end))
            .unwrap_or(range);
            component_span.insert(root, span);
        }
        // Collect merged column equivalence classes (size >= 2).
        let mut members: BTreeMap<Kind, BTreeSet<Id>> = BTreeMap::new();
        for &(a, b, _) in &equalities {
            for col in [a, b] {
                let root = find(&mut parent, Kind::Column(col));
                members.entry(root).or_default().insert(col);
            }
        }
        let rep = |parent: &mut BTreeMap<Kind, Kind>, k: Kind| -> Kind {
            if parent.contains_key(&k) {
                find(parent, k)
            } else {
                k
            }
        };
        type EdgeWhy = Option<(Id, Id, &'static str)>;
        let mut adj: BTreeMap<Kind, Vec<(Kind, EdgeWhy)>> = BTreeMap::new();
        for (l, r, _) in &self.column_pairs {
            if self.column.get(l).is_some_and(|&(cf, _)| cf == frame)
                && !self.cells_pin_only_overlap(*l, *r)
                && !self.column_may_split_on_cells(*l)
                && !self.column_may_split_on_cells(*r)
            {
                let u = rep(&mut parent, Kind::Column(*l));
                let v = rep(&mut parent, Kind::Column(*r));
                adj.entry(u)
                    .or_default()
                    .push((v, Some((*l, *r, "overlapping metal in `columns`"))));
            }
        }
        for (cx, cy) in self.effective_left_of_edges() {
            if self.column.get(&cx).is_some_and(|&(cf, _)| cf == frame) {
                let u = rep(&mut parent, Kind::Column(cx));
                let v = rep(&mut parent, Kind::Column(cy));
                adj.entry(u)
                    .or_default()
                    .push((v, Some((cx, cy, "a `left_of` statement"))));
            }
        }
        for &band in &self.bands[frame] {
            let u = rep(&mut parent, Kind::Left(band));
            let v = rep(&mut parent, Kind::Right(band));
            adj.entry(u).or_default().push((v, None));
        }
        for &(col, band, against) in &self.end_pairs {
            if !self.column.get(&col).is_some_and(|&(cf, _)| cf == frame)
                || self.column_may_split_on_cells(col)
            {
                continue;
            }
            let c = rep(&mut parent, Kind::Column(col));
            let l = rep(&mut parent, Kind::Left(band));
            let r = rep(&mut parent, Kind::Right(band));
            match against {
                Against::Left => adj.entry(c).or_default().push((l, None)),
                Against::Within => {
                    adj.entry(l).or_default().push((c, None));
                    adj.entry(c).or_default().push((r, None));
                }
                Against::Right => adj.entry(r).or_default().push((c, None)),
            }
        }
        let mut found = Vec::new();
        let mut reported: BTreeSet<Kind> = BTreeSet::new();
        for (&root, cols) in &members {
            if cols.len() < 2 || reported.contains(&root) {
                continue;
            }
            // BFS from `root` to find a shortest strict-order cycle returning to `root`.
            let mut prev: BTreeMap<Kind, (Kind, EdgeWhy)> = BTreeMap::new();
            let mut queue = std::collections::VecDeque::new();
            let mut cycle_end: Option<(Kind, EdgeWhy)> = None;
            for &(next, why) in adj.get(&root).into_iter().flatten() {
                if next == root {
                    cycle_end = Some((root, why));
                    break;
                }
                if let std::collections::btree_map::Entry::Vacant(e) = prev.entry(next) {
                    e.insert((root, why));
                    queue.push_back(next);
                }
            }
            while cycle_end.is_none()
                && let Some(curr) = queue.pop_front()
            {
                for &(next, why) in adj.get(&curr).into_iter().flatten() {
                    if next == root {
                        cycle_end = Some((curr, why));
                        break;
                    }
                    if let std::collections::btree_map::Entry::Vacant(e) = prev.entry(next) {
                        e.insert((curr, why));
                        queue.push_back(next);
                    }
                }
            }
            let Some((last, last_why)) = cycle_end else {
                continue;
            };
            // Reconstruct the cycle's nodes and edges to mark every merged
            // class on it reported once and build a clear message.
            let mut cycle_nodes = vec![root];
            let mut cycle_edges = vec![last_why];
            let mut cur = last;
            while cur != root {
                cycle_nodes.push(cur);
                let &(p, why) = prev.get(&cur).expect("BFS parent");
                cycle_edges.push(why);
                cur = p;
            }
            let merged_on_cycle: Vec<Kind> = cycle_nodes
                .iter()
                .copied()
                .filter(|k| members.get(k).is_some_and(|c| c.len() >= 2))
                .collect();
            for &k in &merged_on_cycle {
                reported.insert(k);
            }
            let span = merged_on_cycle
                .iter()
                .filter_map(|k| component_span.get(k).copied())
                .max_by_key(|s| (s.start, s.end))
                .unwrap_or_default();
            let col_list = |ids: &BTreeSet<Id>| -> String {
                let mut sorted: Vec<Id> = ids.iter().copied().collect();
                sorted.sort_by_key(|id| self.column.get(id).copied());
                sorted
                    .into_iter()
                    .map(|id| self.variant.name(id))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let message = if merged_on_cycle.len() == 1 {
                let group = col_list(cols);
                if let Some((a, b, why)) = cycle_edges.into_iter().flatten().next() {
                    format!(
                        "{} and {} are held at one x by `mirror_y` statements ({group}), but \
                         {why} orders {} left of {}",
                        self.variant.name(a),
                        self.variant.name(b),
                        self.variant.name(a),
                        self.variant.name(b),
                    )
                } else {
                    format!(
                        "columns held at one x by `mirror_y` statements ({group}) conflict with \
                         the bound left-to-right order"
                    )
                }
            } else {
                let groups = merged_on_cycle
                    .iter()
                    .map(|k| format!("({})", col_list(&members[k])))
                    .collect::<Vec<_>>()
                    .join(" and ");
                format!(
                    "`mirror_y` statements holding {groups} at equal x conflict with the strict \
                     left-to-right order"
                )
            };
            found.push((span, message));
        }
        found
    }

    /// The layers on which metal `a` and metal `b`, each by layer and
    /// height in one frame's lines ([`Index::metal_of`]), overlap in
    /// height, of `layers` where it names them, in the order in which `a`
    /// meets them: where the written order binds two columns left to right
    /// (stick_format.md, "What the order binds").
    pub(crate) fn overlap(
        &self,
        a: &[(String, isize, isize)],
        b: &[(String, isize, isize)],
        layers: Option<&[String]>,
    ) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for (layer, t1, b1) in a {
            let named = layers.is_none_or(|l| l.contains(layer));
            if named
                && !found.contains(layer)
                && b.iter()
                    .any(|(l, t2, b2)| l == layer && t1 <= b2 && t2 <= b1)
            {
                found.push(layer.clone());
            }
        }
        found
    }

    /// Each wire of track `x` and wire of track `y` on one layer, of
    /// `layers` where it names them, and the layer: where the written order
    /// binds two tracks of a frame top to bottom, on each layer where both
    /// have metal (stick_format.md, "What the order binds").
    pub(crate) fn sharing(&self, x: Id, y: Id, layers: Option<&[String]>) -> Vec<(Id, Id, String)> {
        let theirs = &self.variant.track(y).wires;
        let mut found = Vec::new();
        for &w1 in &self.variant.track(x).wires {
            let l1 = &self.variant.wire(w1).layer;
            if !layers.is_none_or(|l| l.contains(l1)) {
                continue;
            }
            for &w2 in theirs {
                if self.variant.wire(w2).layer == *l1 {
                    found.push((w1, w2, l1.clone()));
                }
            }
        }
        found
    }

    /// Where the written order puts a wire of frame `frame` (`extent`): its
    /// columns, its contacts and gate straps within their bands' ends and on
    /// their side of the columns written around them, and the edges in its
    /// `to`.
    fn wire_extent(&self, wire: &Wire, frame: usize) -> Extent {
        let mut items: Vec<Vec<Spot>> = Vec::new();
        if wire.to.contains(&Edge::Left) {
            items.push(vec![Spot::At(Place {
                at: (frame, 0),
                kind: Kind::LeftEdge,
            })]);
        }
        for item in &wire.joins {
            items.push(
                item.joins()
                    .iter()
                    .filter_map(|join| match join {
                        Join::Via(via) => self
                            .column_place(self.variant.via(*via).column)
                            .map(Spot::At),
                        Join::Contacts(Contacts { of, .. }) | Join::Gate(Gate { of, .. }) => {
                            self.ends_places(of.band).map(|(l, r)| Spot::Within(l, r))
                        }
                        Join::End(_) => None,
                    })
                    .collect(),
            );
        }
        if wire.to.contains(&Edge::Right) {
            items.push(vec![Spot::At(Place {
                at: (frame, usize::MAX),
                kind: Kind::RightEdge,
            })]);
        }
        Extent::of(&items)
    }

    /// Where column `column` stands, as a place of the [`Order`].
    pub(crate) fn column_place(&self, column: Id) -> Option<Place> {
        self.column.get(&column).map(|&at| Place {
            at,
            kind: Kind::Column(column),
        })
    }

    /// Where `band`'s ends stand, as places of the [`Order`].
    pub(crate) fn ends_places(&self, band: Id) -> Option<(Place, Place)> {
        self.ends.get(&band).map(|&(l, r)| {
            (
                Place {
                    at: l,
                    kind: Kind::Left(band),
                },
                Place {
                    at: r,
                    kind: Kind::Right(band),
                },
            )
        })
    }

    /// Where the written order puts wire `id` ([`Index::wire_extent`]);
    /// `None` for a wire whose track stands in no frame's lines.
    pub(crate) fn extent(&self, id: Id) -> Option<Extent> {
        let wire = self.variant.wire(id);
        let &(frame, _) = self.line.get(&wire.track)?;
        Some(self.wire_extent(wire, frame))
    }

    /// Each wire of track `x` and wire of track `y` that pass each other on
    /// one layer, and the layer: the stretches that the two certainly run
    /// overlap, more than at one place ([`order::overlap`]). Where one of
    /// them has no certain stretch, whether they pass needs the placed rows.
    pub(crate) fn passing(&self, x: Id, y: Id) -> Vec<(Id, Id, String)> {
        let mut found = Vec::new();
        for (w1, w2, layer) in self.sharing(x, y, None) {
            if let (Some(a), Some(b)) = (self.extent(w1), self.extent(w2))
                && order::overlap(&self.order, &a, &b)
            {
                found.push((w1, w2, layer));
            }
        }
        found
    }

    /// The layer index of `layer` among the PDK's metals, bottom up.
    pub(crate) fn level(facts: &Facts, layer: &str) -> Option<usize> {
        facts.pdk.metals.iter().position(|m| m == layer)
    }
}

/// A statement's layers as a set: their order and repeats mean nothing.
fn same_layers(layers: &[String]) -> BTreeSet<&str> {
    layers.iter().map(String::as_str).collect()
}

/// What joins a column at a station height: the line, the via, the layer of
/// what joins it, and whether it lands among the sets in its brackets.
type Joined = (Id, Id, String, bool);

/// A column's station height for join exclusivity: a single line, or an
/// aligned rail group whose rails merge into one shared station.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum JoinHeight {
    Line(Id),
    Aligned(usize),
}

/// An item of a wire's or a side-by-side strap's joins: whether it is in
/// brackets, its columns' vias, and its sets of contacts and gate straps.
type RunItem<'v> = (
    bool,
    Vec<Id>,
    Vec<(Of, &'v str, bool, Option<&'v PinFilter>)>,
);

/// A wire's or a side-by-side strap's line, layer and items.
type RunItems<'v> = (Option<Id>, String, Vec<RunItem<'v>>);

/// Whether `strap` is a diode: the contacts and the gate straps of one net
/// in one row of transistors, and nothing else.
fn diode(variant: &Variant, strap: &Strap) -> bool {
    let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
    matches!(
        joins[..],
        [StrapJoin::Contacts(c), StrapJoin::Gate(g)]
            if c.of == g.of && c.net == g.net
                && matches!(variant.thing(c.of.band).def, Def::Row(_))
    )
}

/// Every strap: each frame's, then the layout's.
pub(crate) fn all_straps(variant: &Variant) -> impl Iterator<Item = &Strap> {
    variant
        .frames
        .iter()
        .flat_map(|&f| variant.frame(f).straps.iter())
        .chain(&variant.straps)
}

/// Every symmetry statement, with its frame's index.
pub(crate) fn all_symmetry(variant: &Variant) -> impl Iterator<Item = (usize, &Symmetry)> {
    variant
        .frames
        .iter()
        .enumerate()
        .flat_map(move |(i, &f)| variant.frame(f).symmetry.iter().map(move |s| (i, s)))
}

/// Where a join stands left to right, as its order reads it.
#[derive(Clone, Copy, Debug)]
enum JoinAt {
    /// A column, at its place.
    Column(Place),
    /// Contacts or gate straps of a band, or a rail's end: within its ends.
    Band {
        band: Id,
        left: Place,
        right: Place,
        rail: bool,
    },
    /// Something whose place the order doesn't read: `end()`.
    Free,
}

/// What the bound relations prove of a free end's side of a cleared row
/// ([`Checker::free_end`]).
#[derive(Default)]
struct FreeEnd {
    /// Whether they prove it left of the row.
    left: bool,
    /// Whether they prove it right of it.
    right: bool,
    /// The places that its images' proofs compare, which may be involved.
    places: Vec<Place>,
    /// Each image that places it, in the diagram's words.
    images: Vec<String>,
}

/// The width that column `id` is drawn at, in nm: its own `width`, else
/// that of a `width` statement that sizes its net on its layer, which sizes
/// the metals from m2 up, else its layer's least; `None` where the PDK
/// states no least.
pub(crate) fn column_width(v: &Variant, facts: &Facts, id: Id) -> Option<i64> {
    let column = v.column(id);
    let routed = facts.pdk.metals.iter().skip(1).any(|m| *m == column.layer);
    let stated = v
        .statements
        .iter()
        .find_map(|statement| match &statement.kind {
            StatementKind::Width {
                nets,
                value,
                layers,
            } if routed
                && nets.contains(&column.net)
                && layers.as_ref().is_none_or(|l| l.contains(&column.layer)) =>
            {
                Some(*value)
            }
            _ => None,
        });
    column
        .width
        .or(stated)
        .or_else(|| facts.pdk.min_widths.get(&column.layer).copied())
}

/// The band of a band's end, or `None` for another place.
fn band_of(place: Place) -> Option<Id> {
    match place.kind {
        Kind::Left(band) | Kind::Right(band) => Some(band),
        _ => None,
    }
}

/// A route's columns and bands, from its joins, each a column (`Ok`) or a
/// band (`Err`), with `rows`, a `clear`'s rows, among the bands: what a
/// refusal of it names.
fn route_things(joins: impl Iterator<Item = Result<Id, Id>>, rows: &[Id]) -> (Vec<Id>, Vec<Id>) {
    let mut columns = Vec::new();
    let mut bands: Vec<Id> = rows.to_vec();
    for join in joins {
        match join {
            Ok(column) => columns.push(column),
            Err(band) => {
                if !bands.contains(&band) {
                    bands.push(band);
                }
            }
        }
    }
    (columns, bands)
}

/// Summary of one resolved private subcell's explicit `interface(...)` used
/// by enclosing scopes to enforce whole-forward chains and produce rich
/// diagnostics when an enclosing layout tries to reach through a private cut.
#[derive(Clone, Debug, Default)]
pub(crate) struct SubcellInterfaceInfo {
    pub has_interface: bool,
    pub ports: BTreeMap<String, SubcellPortInfo>,
    pub landmarks: Vec<String>,
}

/// How a private subcell's `interface(...)` exposes one crossing net.
#[derive(Clone, Debug)]
pub(crate) enum SubcellPortInfo {
    Explicit {
        site_keys: Vec<String>,
    },
    WholeForward {
        instance: String,
        child_port: String,
    },
}

impl SubcellInterfaceInfo {
    pub(crate) fn from_variant(variant: &Variant) -> Self {
        let Some(iface) = variant.interface.as_ref() else {
            return Self::default();
        };
        let mut ports = BTreeMap::new();
        for port in &iface.ports {
            let info = match &port.body {
                PortBody::Single(_) => SubcellPortInfo::Explicit {
                    site_keys: Vec::new(),
                },
                PortBody::Sites { sites, .. } => SubcellPortInfo::Explicit {
                    site_keys: sites.iter().map(|s| s.key.clone()).collect(),
                },
                PortBody::Forward {
                    instance,
                    child_port,
                    ..
                } => SubcellPortInfo::WholeForward {
                    instance: instance.clone(),
                    child_port: child_port.clone(),
                },
            };
            ports.insert(port.name.clone(), info);
        }
        let landmarks = iface.landmarks.iter().map(|l| l.name.clone()).collect();
        Self {
            has_interface: true,
            ports,
            landmarks,
        }
    }
}

pub(crate) fn check_with_subcells(
    variant: &Variant,
    facts: &Facts,
    subcell_interfaces: &BTreeMap<String, SubcellInterfaceInfo>,
) -> Vec<Diagnostic> {
    let index = Index::new(variant, facts);
    let mut checker = Checker {
        v: variant,
        facts,
        ix: &index,
        subcell_interfaces,
        diagnostics: Vec::new(),
    };
    checker.run();
    checker.diagnostics
}

/// Checks that the block's own layout pins or passes through every port of
/// `facts.ports`, so a missing pin fails in the front end before lowering
/// rather than in `Layout.finish` after it. Skipped for a subcell
/// (`facts.cut`, whose cut ports are checked by `parts::check_tree` and
/// `resolve_derived`) and for partial-layout unit fixtures
/// (`!facts.check_ports_pinned`).
pub(crate) fn ports_pinned(variant: &Variant, facts: &Facts, range: Span) -> Vec<Diagnostic> {
    if facts.cut || !facts.check_ports_pinned {
        return Vec::new();
    }
    let exported: BTreeSet<String> = variant.exports().into_iter().collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut missing: Vec<&str> = Vec::new();
    // List missing ports in the schematic's declared port order first,
    // then any synthetic port present only in `facts.ports`.
    for port in &facts.module.ports {
        let name = port.name.as_str();
        if facts.ports.contains_key(name) && seen.insert(name) && !exported.contains(name) {
            missing.push(name);
        }
    }
    for name in facts.ports.keys().map(String::as_str) {
        if seen.insert(name) && !exported.contains(name) {
            missing.push(name);
        }
    }
    if missing.is_empty() {
        return Vec::new();
    }
    let quoted: Vec<String> = missing.iter().map(|name| format!("{name:?}")).collect();
    let message = match quoted.as_slice() {
        [one] => format!(
            "the port {one} has no pin: pin a wire, rail, column or strap on it (`pin = ...`), or \
             pass it through from a row of cells (`pass_through`)"
        ),
        many => format!(
            "the ports {} have no pin: pin a wire, rail, column or strap on each (`pin = ...`), \
             or pass it through from a row of cells (`pass_through`)",
            many.join(", ")
        ),
    };
    vec![Diagnostic::new(range, message)]
}

struct Checker<'a> {
    v: &'a Variant,
    facts: &'a Facts,
    ix: &'a Index<'a>,
    subcell_interfaces: &'a BTreeMap<String, SubcellInterfaceInfo>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Checker<'a> {
    fn fail(&mut self, range: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    fn name(&self, id: Id) -> String {
        self.v.name(id)
    }

    /// The label of `id`, as a diagram writes it; "" where it has none, as
    /// a band never has.
    fn label(&self, id: Id) -> String {
        self.v.thing(id).label.clone().unwrap_or_default()
    }

    fn run(&mut self) {
        for (id, thing) in self.v.things.iter().enumerate() {
            let id = Id(id as u32);
            match &thing.def {
                Def::Wire(wire) => self.wire(id, wire),
                Def::Rail(rail) => self.rail(id, rail),
                Def::Column(column) => self.column(id, column),
                _ => {}
            }
        }
        for strap in all_straps(self.v) {
            self.strap(strap);
        }
        let mut mirror_y_equalities: BTreeMap<usize, Vec<(Id, Id, Span)>> = BTreeMap::new();
        for (f, symmetry) in all_symmetry(self.v) {
            if let Some((a, b)) = &symmetry.about {
                self.contact_set(a);
                self.contact_set(b);
            }
            self.over_parts(symmetry);
            // A statement speaks of its frame: the lines that it names are
            // its frame's.
            let named = symmetry
                .within
                .iter()
                .flat_map(|&(a, b)| [a, b])
                .chain(symmetry.about_track);
            for line in named {
                if self.ix.height(line).is_some_and(|(lf, _)| lf != f) {
                    self.fail(
                        symmetry.range,
                        format!(
                            "{} is a line of another frame than this statement's, which speaks \
                             of its own",
                            self.name(line)
                        ),
                    );
                }
            }
            let mut other_frame_cols: BTreeSet<Id> = BTreeSet::new();
            for &(a, b) in &symmetry.columns {
                for col in [a, b] {
                    if self.ix.column.get(&col).is_some_and(|&(cf, _)| cf != f)
                        && other_frame_cols.insert(col)
                    {
                        self.fail(
                            symmetry.range,
                            format!(
                                "{} is a column of another frame than this statement's, which \
                                 speaks of its own",
                                self.name(col)
                            ),
                        );
                    }
                }
            }
            if symmetry.kind == SymmetryKind::MirrorY {
                for &(a, b) in &symmetry.columns {
                    // Only pairs that actually matched at least one point pair
                    // (interior join or top/bottom edge) hold a.x == b.x.
                    let effective = a != b
                        && symmetry.judged.images.iter().any(|(p, q)| {
                            matches!(
                                (&p.place, &q.place),
                                (crate::variant::Place::Column(x), crate::variant::Place::Column(y))
                                    if (*x == a && *y == b) || (*x == b && *y == a)
                            )
                        });
                    if !effective {
                        continue;
                    }
                    if let Some((left, right, why)) = self.ix.columns_forced_apart(a, b) {
                        let reason = match why {
                            ForcedApart::Overlap(layers) => format!(
                                "their metal on {} overlaps in height, so `columns` orders {} \
                                 left of {}",
                                layers.join(", "),
                                self.name(left),
                                self.name(right)
                            ),
                            ForcedApart::LeftOf => format!(
                                "a `left_of` statement orders {} left of {}",
                                self.name(left),
                                self.name(right)
                            ),
                            ForcedApart::BoundChain => format!(
                                "the bound order forces {} left of {}",
                                self.name(left),
                                self.name(right)
                            ),
                        };
                        self.fail(
                            symmetry.range,
                            format!(
                                "{} and {} are paired by this `mirror_y`, which holds them at \
                                 one x, but {reason}",
                                self.name(a),
                                self.name(b)
                            ),
                        );
                    } else {
                        mirror_y_equalities
                            .entry(f)
                            .or_default()
                            .push((a, b, symmetry.range));
                    }
                }
            }
            if let Some(row) = symmetry.axis_cells {
                self.axis_cells(f, symmetry, row);
            }
        }
        for (f, equalities) in mirror_y_equalities {
            for (span, message) in self.ix.mirror_y_transitive_conflicts(f, &equalities) {
                self.fail(span, message);
            }
        }
        self.continues_joins();
        self.statements();
        self.port_edges();
        self.drawable();
    }

    /// Checks what Stick's expansion can't draw, which the text alone shows
    /// (stick_format.md, "Each variant checks", "Drawing"): a strap of
    /// columns alone; a column that nothing joins, unless it runs from edge
    /// to edge as its net's pin, as a net that the cell passes through (one
    /// without `pin` is floating metal, which no terminal or export puts on
    /// its net), or whose `pin = True` has no piece; a column in brackets with sets that something else joins
    /// at that height, or that isn't above its run's layer, but on it where
    /// the sets are a row of cells' pins alone, which it stands on; an `over` that
    /// no run places, or a whole set's whose run joins some of its parts
    /// outside the column's brackets; a column on m1 that lands on a rail; a
    /// diode, or a strap over a transistor's contacts, on another layer than
    /// m1; a strap on m1 that lands on a rail; a strap that lists a rail
    /// alone, or between other joins, so that no end of it stands on the
    /// side where its other joins do; two straps that land on one end of
    /// one rail; a pin between a thing and itself; and a rail's pin between
    /// two columns that it doesn't list itself, or that don't both stand
    /// beyond one of its ends.
    fn drawable(&mut self) {
        let v = self.v;
        // What joins each column at each station height: the line, via, layer,
        // and whether it lands among the sets in its brackets.
        let join_height = |line: Id| match self.ix.aligned_rail_group(line) {
            Some(gi) => JoinHeight::Aligned(gi),
            None => JoinHeight::Line(line),
        };
        let mut joins: BTreeMap<(Id, JoinHeight), Vec<Joined>> = BTreeMap::new();
        let mut listed: BTreeSet<Id> = BTreeSet::new();
        // The columns that a run places on the sets that their `over` names.
        let mut placed: BTreeSet<Id> = BTreeSet::new();
        let sets = |joins: &[(Of, &str, bool, Option<&PinFilter>)], over: &ContactSet| {
            joins
                .iter()
                .any(|&(of, net, gate, _)| !gate && of == over.of && net == over.net)
        };
        let mut runs: Vec<RunItems> = Vec::new();
        // The ends of rails that a strap lands on, by the rail and whether
        // it is the right end.
        let mut landed: BTreeSet<(Id, bool)> = BTreeSet::new();
        for (i, thing) in v.things.iter().enumerate() {
            match &thing.def {
                Def::Wire(wire) => {
                    let items = wire
                        .joins
                        .iter()
                        .map(|item| {
                            let mut vias = Vec::new();
                            let mut found = Vec::new();
                            for join in item.joins() {
                                match join {
                                    Join::Via(via) => vias.push(*via),
                                    Join::Contacts(c) => {
                                        found.push((c.of, c.net.as_str(), false, c.pins.as_ref()))
                                    }
                                    Join::Gate(g) => found.push((g.of, g.net.as_str(), true, None)),
                                    Join::End(_) => {}
                                }
                            }
                            (matches!(item, Item::Group(_)), vias, found)
                        })
                        .collect();
                    runs.push((Some(wire.track), wire.layer.clone(), items));
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            let column = v.via(*via).column;
                            listed.insert(column);
                            let line = Id(i as u32);
                            joins.entry((column, join_height(line))).or_default().push((
                                line,
                                *via,
                                "m1".to_string(),
                                false,
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in all_straps(v) {
            let line = self.ix.strap_line(strap);
            if line.is_none() {
                self.fail(
                    strap.range,
                    "a strap of columns alone stands at no height that the diagram gives: join \
                     them with a wire on a track",
                );
            }
            let diode = diode(v, strap);
            let transistors = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .find_map(|j| match j {
                    StrapJoin::Contacts(Contacts { of, range, .. })
                    | StrapJoin::Gate(Gate { of, range, .. })
                        if matches!(v.thing(of.band).def, Def::Row(_)) =>
                    {
                        Some(*range)
                    }
                    _ => None,
                });
            if strap.layer != "m1" {
                if diode {
                    self.fail(
                        strap.range,
                        format!(
                            "a diode joins each contact to the gate strap beside it on m1, the \
                             rows' metal, not on {}",
                            strap.layer
                        ),
                    );
                } else if let Some(range) = transistors {
                    self.fail(
                        range,
                        format!(
                            "these are a transistor's contacts or gate straps, on m1, which no \
                             via stands on, as its pad is wider than their window: a strap \
                             joins them on m1, and a wire on {} takes them from its track",
                            strap.layer
                        ),
                    );
                }
            }
            if !Index::vertical(strap) && !diode {
                let rails = strap
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .any(|j| matches!(j, StrapJoin::Rail(_)));
                if rails && Index::level(self.facts, &strap.layer) <= Index::level(self.facts, "m1")
                {
                    self.fail(
                        strap.range,
                        format!(
                            "a strap on {} lands on a rail's metal, m1, by a via up to its own \
                             layer, which isn't above it: join the rail on m1 by listing its \
                             columns on the rail",
                            strap.layer
                        ),
                    );
                }
                // A strap lands on a rail's end on the side where its other
                // joins stand (`Strap::landing_end`): with joins on both
                // sides, or none, there is no such side. Two straps landing
                // on one end would put their vias' cuts in one place, which
                // no diagram needs yet.
                for (k, join) in strap.joins.iter().flat_map(Item::joins).enumerate() {
                    let StrapJoin::Rail(Landing { rail, .. }) = join else {
                        continue;
                    };
                    let Some(end) = strap.landing_end(k) else {
                        let (listed, fix) = if k == 0 {
                            ("alone", "list what it joins the rail to")
                        } else {
                            (
                                "between joins written before it and after it",
                                "list the rail first or last, and write a strap for each side",
                            )
                        };
                        self.fail(
                            strap.range,
                            format!(
                                "this strap lists {} {listed}, but lands on a rail's end on \
                                 the one side where its other joins stand: {fix}",
                                self.name(*rail)
                            ),
                        );
                        continue;
                    };
                    let right = end == Half::Right;
                    if !landed.insert((*rail, right)) {
                        self.fail(
                            strap.range,
                            format!(
                                "this strap lands on {}'s {} end, where another strap lands \
                                 already, and their vias would stand in one place: list this \
                                 strap's other joins in that strap",
                                self.name(*rail),
                                if right { "right" } else { "left" }
                            ),
                        );
                    }
                }
                let items = strap
                    .joins
                    .iter()
                    .map(|item| {
                        let mut vias = Vec::new();
                        let mut found = Vec::new();
                        for join in item.joins() {
                            match join {
                                StrapJoin::Via(via) => vias.push(*via),
                                StrapJoin::Contacts(c) => {
                                    found.push((c.of, c.net.as_str(), false, c.pins.as_ref()))
                                }
                                StrapJoin::Gate(g) => {
                                    found.push((g.of, g.net.as_str(), true, None))
                                }
                                StrapJoin::Rail(_) => {}
                            }
                        }
                        (matches!(item, Item::Group(_)), vias, found)
                    })
                    .collect();
                runs.push((line, strap.layer.clone(), items));
            }
        }
        for (line, layer, items) in &runs {
            for (k, (bracket, vias, found)) in items.iter().enumerate() {
                let among = *bracket && !found.is_empty();
                for &via in vias {
                    let column = v.via(via).column;
                    listed.insert(column);
                    let c = v.column(column);
                    if among {
                        if let Some(over) = &c.over
                            && sets(found, over)
                        {
                            placed.insert(column);
                            let has_site_filter =
                                over.pins.as_ref().is_some_and(PinFilter::uses_sites)
                                    || items.iter().any(|(_, _, other)| {
                                        other.iter().any(|&(of, net, gate, pins)| {
                                            !gate
                                                && of == over.of
                                                && net == over.net
                                                && pins.is_some_and(PinFilter::uses_sites)
                                        })
                                    });
                            let has_filter = over.pins.is_some()
                                || found.iter().any(|&(of, net, gate, pins)| {
                                    !gate && of == over.of && net == over.net && pins.is_some()
                                });
                            if has_site_filter {
                                // Site-level filters (`only_sites`, `without_sites`, or keyed
                                // `site(...)` entries) depend on placed child site membership and
                                // are checked during expansion once the full `over` contact set is
                                // resolved.
                            } else if has_filter
                                && over.parts.is_empty()
                                && self.filterable_row(over.of.band)
                            {
                                let mut in_brackets = BTreeSet::new();
                                for &(of, net, gate, pins) in found {
                                    if !gate && of == over.of && net == over.net {
                                        in_brackets.extend(self.selected_pins(of, net, pins));
                                    }
                                }
                                let wanted =
                                    self.selected_pins(over.of, &over.net, over.pins.as_ref());
                                if let Some((dev, term)) = wanted.difference(&in_brackets).next() {
                                    self.fail(
                                        over.range,
                                        format!(
                                            "{}'s `over` names pin \"{dev}.{term}\" of {}'s \
                                             contacts of {:?}, which the joins in brackets with \
                                             it don't take: a column stands over contacts that \
                                             its brackets hold, so list it in brackets with the \
                                             join that takes them, or narrow `over` with \
                                             `only`/`without`",
                                            self.name(column),
                                            self.whose(over.of),
                                            over.net
                                        ),
                                    );
                                }
                            } else {
                                // A whole set's `over` stands the column on the
                                // set's middle, which brackets that hold some of
                                // its parts alone don't take.
                                let outside = items
                                    .iter()
                                    .enumerate()
                                    .any(|(l, (_, _, other))| l != k && sets(other, over));
                                if over.parts.is_empty() && outside {
                                    self.fail(
                                        over.range,
                                        format!(
                                            "{}'s `over` stands it on the middle of {}'s \
                                             contacts of {:?}, but this run joins some of them \
                                             outside the brackets that list it: a column stands \
                                             over contacts that its brackets hold, so list it in \
                                             brackets with every part of the set, or name in \
                                             `over` a part of those in its brackets",
                                            self.name(column),
                                            self.whose(over.of),
                                            over.net
                                        ),
                                    );
                                }
                            }
                        }
                        // On a row of cells' pins, a column on the run's own layer
                        // stands on one of them, on its metal, as the run stops
                        // on a pin of its own layer: the expansion judges it on
                        // the pins as placed, whose layers the front end doesn't
                        // know.
                        let (column_level, run_level) = (
                            Index::level(self.facts, &c.layer),
                            Index::level(self.facts, layer),
                        );
                        let cells = found.iter().all(|&(of, _, gate, _)| {
                            !gate && matches!(v.thing(of.band).def, Def::Cells(_))
                        });
                        if column_level < run_level || (column_level == run_level && !cells) {
                            self.fail(
                                v.thing(via).range,
                                format!(
                                    "{} lands on the run among the sets in its brackets, from \
                                     the run's layer, {layer}, up to its own, {}, which isn't \
                                     above it{}",
                                    self.name(column),
                                    c.layer,
                                    if column_level == run_level {
                                        ": a column on its run's own layer stands on a pin of a \
                                         row of cells alone, on its metal"
                                    } else {
                                        ""
                                    }
                                ),
                            );
                        }
                    }
                    if let Some(line) = line {
                        joins
                            .entry((column, join_height(*line)))
                            .or_default()
                            .push((*line, via, layer.clone(), among));
                    }
                }
            }
        }
        for ((column, _), found) in &joins {
            if found.iter().any(|j| j.3) && found.len() > 1 {
                for (_, via, ..) in found {
                    self.fail(
                        v.thing(*via).range,
                        format!(
                            "{} lands here on a run, in brackets with its contacts or gate \
                             straps, and is joined at that height by something else too, which a \
                             landing can't be",
                            self.name(*column)
                        ),
                    );
                }
            }
            let c = v.column(*column);
            if c.layer == "m1" && found.iter().all(|j| j.2 == "m1") {
                for &(line, via, ..) in found {
                    let rail = matches!(v.thing(line).def, Def::Rail(_));
                    // The list's places classify a landing on a rail within its ends
                    // or beyond one: the column joins the rail, so its pair with the
                    // rail is bound (`unordered` names no rail that a column joins),
                    // and the list is what the order binds there.
                    let within = match (self.ix.column.get(column), self.ix.ends.get(&line)) {
                        (Some(at), Some((left, right))) => left < at && at < right,
                        _ => false,
                    };
                    if rail && within {
                        self.fail(
                            v.thing(via).range,
                            format!(
                                "{} is on m1, the rail's metal, so no via lands it on the rail: \
                                 a column that lands on a rail is on m2 or above",
                                self.name(*column)
                            ),
                        );
                        break;
                    }
                }
            }
        }
        for (i, thing) in v.things.iter().enumerate() {
            let id = Id(i as u32);
            let pin = match &thing.def {
                Def::Column(c) => c.pin.as_ref(),
                Def::Wire(w) => w.pin.as_ref(),
                Def::Rail(r) => r.pin.as_ref(),
                _ => None,
            };
            if let Some(Pin::Between(a, b)) = pin
                && a == b
            {
                self.fail(
                    thing.range,
                    format!(
                        "{}'s pin is between {} and itself, which is no piece of it",
                        self.name(id),
                        self.name(*a)
                    ),
                );
                continue;
            }
            if matches!(thing.def, Def::Column(_))
                && let Some(Pin::Between(a, b)) = pin
                && a != b
                && let Some(g) = self.ix.aligned_rail_group(*a)
                && self.ix.aligned_rail_group(*b) == Some(g)
            {
                self.fail(
                    thing.range,
                    format!(
                        "{}'s pin is between {} and {}, which {} at one height, so it has no \
                         piece between them",
                        self.name(id),
                        self.name(*a),
                        self.name(*b),
                        self.ix.aligned_groups[g].by.holds_phrase(),
                    ),
                );
                continue;
            }
            match &thing.def {
                Def::Column(column) => {
                    // Both edges, as `to` may name one twice.
                    let edge_to_edge =
                        column.to.contains(&Edge::Top) && column.to.contains(&Edge::Bottom);
                    let unlisted = !listed.contains(&id);
                    if unlisted && !edge_to_edge {
                        self.fail(
                            thing.range,
                            format!(
                                "{} joins nothing: no wire, rail or strap lists it, and such a \
                                 column is drawn only from one edge to the other, with both in \
                                 `to`, as its net's pin, so nothing of it is drawn",
                                self.name(id)
                            ),
                        );
                    }
                    // From edge to edge, with nothing that lists it, it
                    // reaches no terminal, and only a pin names its net. A
                    // pin is the fix only of a port of this scope's: of the
                    // block, or of a subcell a net that crosses its cut
                    // (`Facts::of_part`), as parts.rs refuses any other.
                    // Either refusal leaves the `over` check to run, as an
                    // `over` that a `when` left unplaced is a fault of its own.
                    else if unlisted && column.pin.is_none() && !self.v.is_interface_exported(id)
                    {
                        let pin = if self.facts.ports.contains_key(&column.net) {
                            "make it its net's pin, as a cell passes a net through (`pin = True`), \
                             "
                        } else {
                            ""
                        };
                        self.fail(
                            thing.range,
                            format!(
                                "{} joins nothing: no wire, rail or strap lists it, and it has \
                                 no pin, so it is floating metal that no terminal or export puts \
                                 on its net: list it in a wire, rail or strap of {:?} that joins \
                                 it, {pin}or drop it",
                                self.name(id),
                                column.net
                            ),
                        );
                    }
                    if let Some(over) = &column.over
                        && !placed.contains(&id)
                    {
                        self.fail(
                            over.range,
                            format!(
                                "no wire or strap lists {} in brackets with the contacts that \
                                 its `over` names, so nothing places it on them",
                                self.name(id)
                            ),
                        );
                    }
                    let stations = joins.keys().filter(|(c, _)| *c == id).count();
                    let lines: BTreeSet<Id> = joins
                        .iter()
                        .filter(|((c, _), _)| *c == id)
                        .flat_map(|(_, vs)| vs.iter().map(|&(l, ..)| l))
                        .collect();
                    let edges = column.to.iter().collect::<BTreeSet<_>>().len();
                    // A column that joins nothing and runs to one edge alone is
                    // refused above, its pin with it.
                    if column.pin == Some(Pin::Whole)
                        && stations + edges < 2
                        && !(unlisted && !edge_to_edge)
                    {
                        let why = if lines.len() + edges < 2 {
                            "it joins one line and runs on to no edge"
                        } else {
                            "its joins stand at one aligned height and it runs on to no edge"
                        };
                        self.fail(
                            thing.range,
                            format!(
                                "{}'s pin is all of it, which has no height: {why}",
                                self.name(id)
                            ),
                        );
                    }
                }
                Def::Rail(rail) => {
                    if let Some(Pin::Between(a, b)) = rail.pin {
                        // Its pieces beyond an end run through the columns
                        // that it lists itself, not those that a strap joins.
                        let lists = |column: Id| {
                            rail.joins.iter().any(
                                |j| matches!(j, RailJoin::Via(via) if v.via(*via).column == column),
                            )
                        };
                        for end in [a, b] {
                            if !lists(end) {
                                self.fail(
                                    thing.range,
                                    format!(
                                        "{}'s pin is between two columns, which is a piece of \
                                         its metal only between columns that it lists, and it \
                                         doesn't list {}",
                                        self.name(id),
                                        self.name(end)
                                    ),
                                );
                            }
                        }
                        let own = id;
                        // Each column that the rail lists joins it, so its
                        // pair with the rail is bound, and its place in the
                        // list is what the order binds of it there.
                        let side = |column: Id| {
                            let at = self.ix.column.get(&column)?;
                            let (left, right) = self.ix.ends.get(&own)?;
                            if at < left {
                                Some(Edge::Left)
                            } else if at > right {
                                Some(Edge::Right)
                            } else {
                                None
                            }
                        };
                        let (x, y) = (side(a), side(b));
                        if x.is_none() || x != y {
                            self.fail(
                                thing.range,
                                format!(
                                    "{}'s pin is between two columns, which is a piece of its \
                                     metal only where its metal is taken on beyond one of its \
                                     ends to both: they don't both stand beyond the same end",
                                    self.name(id)
                                ),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        for (range, message) in self.v.aligned_rail_column_problems(&self.ix.aligned_groups) {
            self.fail(range, message);
        }
    }

    /// Checks that each port which the schematic says a parent joins at an
    /// edge, and which the diagram makes a pin of, has a pin that reaches
    /// that edge: `pin = edge`, or `pin = True` on a thing whose `to` runs
    /// it on to the edge; a strap's pin, which reaches none, is refused
    /// unless another does. A port of which the diagram makes no pin is
    /// checked by [`ports_pinned`].
    fn port_edges(&mut self) {
        let mut pins: BTreeMap<&str, Vec<(Id, bool)>> = BTreeMap::new();
        for (id, thing) in self.v.things.iter().enumerate() {
            let (net, pin, to) = match &thing.def {
                Def::Wire(w) => (&w.net, &w.pin, &w.to),
                Def::Rail(r) => (&r.net, &r.pin, &r.to),
                Def::Column(c) => (&c.net, &c.pin, &c.to),
                _ => continue,
            };
            let Some(pin) = pin else { continue };
            let Some(edge) = self
                .facts
                .ports
                .get(net.as_str())
                .and_then(|port| port.edge)
                .and_then(Edge::new)
            else {
                continue;
            };
            let reaches = match pin {
                Pin::Edge(e) => *e == edge,
                Pin::Whole => to.contains(&edge),
                Pin::Between(..) => false,
            };
            pins.entry(net.as_str())
                .or_default()
                .push((Id(id as u32), reaches));
        }
        // A strap's pin reaches no edge, as a strap runs on to none.
        let mut straps: BTreeMap<&str, Vec<Span>> = BTreeMap::new();
        for strap in all_straps(self.v) {
            if strap.pin.is_some()
                && self
                    .facts
                    .ports
                    .get(strap.net.as_str())
                    .and_then(|port| port.edge)
                    .and_then(Edge::new)
                    .is_some()
            {
                straps
                    .entry(strap.net.as_str())
                    .or_default()
                    .push(strap.range);
                pins.entry(strap.net.as_str()).or_default();
            }
        }
        for (net, found) in pins {
            if found.iter().any(|&(_, reaches)| reaches) {
                continue;
            }
            let edge = self.facts.ports[net].edge.unwrap_or_default();
            for &range in straps.get(net).into_iter().flatten() {
                self.fail(
                    range,
                    format!(
                        "this strap's pin of {net:?} reaches no edge, as a strap runs on to none, \
                         where the schematic says that a parent joins {net:?} at the {edge} edge, \
                         and no other pin of {net:?} that the diagram makes does: run a wire or a \
                         column on to that edge (`to`) and make it, or its piece there, the pin"
                    ),
                );
            }
            for (id, _) in found {
                self.fail(
                    self.v.thing(id).range,
                    format!(
                        "{}'s pin doesn't reach the {edge} edge, where the schematic says that a \
                         parent joins {net:?}, and no other pin of {net:?} that the diagram makes \
                         does: run one on to that edge (`to`) and make it, or its piece there, \
                         the pin",
                        self.name(id)
                    ),
                );
            }
        }
    }

    /// `ids` in the diagram's words, joined by "and".
    fn names(&self, ids: &[Id]) -> String {
        let names: Vec<String> = ids.iter().map(|&id| self.name(id)).collect();
        names.join(" and ")
    }

    /// What leaves `columns` and `bands` ordered by the bound relations
    /// alone, in the diagram's words: each column of `columns` that is
    /// unordered against a band, and each column unordered against a band
    /// of `bands`, "`l` is unordered against `tail`", joined by "and".
    fn released_words(&self, columns: &[Id], bands: &[Id]) -> String {
        let mut pairs: BTreeSet<(Id, Id)> = BTreeSet::new();
        for (i, thing) in self.v.things.iter().enumerate() {
            let Def::Column(c) = &thing.def else {
                continue;
            };
            let id = Id(i as u32);
            for &band in &c.unordered {
                if columns.contains(&id) || bands.contains(&band) {
                    pairs.insert((id, band));
                }
            }
        }
        let words: Vec<String> = pairs
            .iter()
            .map(|&(c, b)| format!("{} is unordered against {}", self.name(c), self.name(b)))
            .collect();
        words.join(" and ")
    }

    /// Why a `clear` refuses wire `id`, whose extent is `extent`, on its
    /// lines, against the cleared rows whose ends are `ends`, `rows` among
    /// them, as a safety check, involved or not: `None` where the bound
    /// relations prove it disjoint from each such row, its joins and its
    /// free ends together, each wholly left of the row's left end or wholly
    /// right of its right end. A free end stands where its images put it
    /// ([`Checker::free_end`]). The list's place of a column or a set, the
    /// wire's own or its free end's image, proves nothing of where it stands
    /// unless `columns` binds it against the row, and the free end's side
    /// proves nothing of its joins'.
    fn unproven_wire(
        &self,
        id: Id,
        extent: &Extent,
        ends: &[(Place, Place)],
        rows: &[Id],
    ) -> Option<String> {
        let o = &self.ix.order;
        let wire = self.v.wire(id);
        let joins: Vec<&Join> = wire.joins.iter().flat_map(Item::joins).collect();
        let mut sides = Vec::new();
        if matches!(joins.first(), Some(Join::End(_))) {
            sides.push(Half::Left);
        }
        if joins.len() > 1 && matches!(joins.last(), Some(Join::End(_))) {
            sides.push(Half::Right);
        }
        for &(l, r) in ends {
            let Some(row) = band_of(l) else {
                continue;
            };
            let free: Vec<FreeEnd> = sides
                .iter()
                .map(|&side| self.free_end(id, side, row))
                .collect();
            let places: Vec<Place> = extent
                .places()
                .chain([l, r])
                .chain(free.iter().flat_map(|f| f.places.iter().copied()))
                .collect();
            let involved = o.any_involved(places);
            let left = extent.proven_left_of(o, l) && free.iter().all(|f| f.left);
            let right = extent.proven_right_of(o, r) && free.iter().all(|f| f.right);
            if left || right {
                continue;
            }
            let joins_left = extent.proven_left_of(o, l);
            let joins_right = extent.proven_right_of(o, r);
            let free_left = !free.is_empty() && free.iter().all(|f| f.left);
            let free_right = !free.is_empty() && free.iter().all(|f| f.right);
            if (joins_left && free_right) || (joins_right && free_left) {
                // Its joins proven on one side and its free end on the
                // other: the wire runs across the row.
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let (joins_side, free_side) = if joins_left {
                    ("left", "right")
                } else {
                    ("right", "left")
                };
                return Some(format!(
                    "this wire on {:?} runs across {}'s ends, which a `clear` keeps clear of other \
                     nets and the lowering doesn't hold: its joins stand {joins_side} of them and \
                     its free end {free_side}, where its image puts it: {}",
                    wire.net,
                    self.name(row),
                    images.join(", and ")
                ));
            }
            if order::proven_disjoint(o, extent, l, r) {
                // Its joins are proven clear, and a free end isn't.
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let images = if images.is_empty() {
                    "no symmetry statement gives it an image that a column places".to_string()
                } else {
                    images.join(", and ")
                };
                return Some(format!(
                    "this wire on {:?} has its joins proven clear of {}'s ends, which a `clear` \
                     keeps clear of other nets and the lowering doesn't hold, but not its free end, \
                     which stands where its image puts it: {images}",
                    wire.net,
                    self.name(row)
                ));
            }
            if !involved && sides.is_empty() {
                return Some(self.unbound_route("wire", &wire.net, &[row]));
            }
            if !involved {
                let images: Vec<String> =
                    free.iter().flat_map(|f| f.images.iter().cloned()).collect();
                let images = if images.is_empty() {
                    "no symmetry statement gives it an image that a column places".to_string()
                } else {
                    images.join(", and ")
                };
                let side = if free.iter().all(|f| f.left) {
                    Some(("left", "written before the row's left end"))
                } else if free.iter().all(|f| f.right) {
                    Some(("right", "written after the row's right end"))
                } else {
                    None
                };
                // Its free ends proven on one side, its joins not: what
                // they need is a bound of their own there.
                if let Some((side, written)) = side {
                    let named: Vec<String> = joins
                        .iter()
                        .filter_map(|j| match j {
                            Join::Via(via) => Some(self.name(self.v.via(*via).column)),
                            Join::Contacts(c) => {
                                Some(format!("the contacts of {}", self.name(c.of.band)))
                            }
                            Join::Gate(g) => {
                                Some(format!("the gate straps of {}", self.name(g.of.band)))
                            }
                            Join::End(_) => None,
                        })
                        .collect();
                    return Some(format!(
                        "this wire on {:?} has its free end proven {side} of {}'s ends, which a \
                         `clear` keeps clear of other nets and the lowering doesn't hold, but not \
                         its joins, {}, which the bound relations don't stand {side} of them with \
                         it; the free end stands where its image puts it: {images}. Bound the \
                         joins on that side: a column {written} and run across it, or a set of a \
                         row whose ends `columns` writes there",
                        wire.net,
                        self.name(row),
                        named.join(", ")
                    ));
                }
                return Some(format!(
                    "this wire on {:?} has a free end that the bound relations don't prove on one \
                     side of {}'s ends with the rest of the wire, which a `clear` keeps clear of \
                     other nets and the lowering doesn't hold; the free end stands where its image \
                     puts it: {images}. Bound its image column against the row: write it outside \
                     the row's ends and run it across them, so that `columns` orders it there",
                    wire.net,
                    self.name(row)
                ));
            }
            let (columns, bands) = route_things(
                joins.iter().filter_map(|j| match j {
                    Join::Via(via) => Some(Ok(self.v.via(*via).column)),
                    Join::Contacts(c) => Some(Err(c.of.band)),
                    Join::Gate(g) => Some(Err(g.of.band)),
                    Join::End(_) => None,
                }),
                rows,
            );
            return Some(self.unproven_route("wire", &wire.net, &columns, &bands));
        }
        None
    }

    /// What the bound relations prove of where wire `wire`'s free end at
    /// its `side` stands against `row`. A symmetry statement holds a free
    /// end at T(image), its transform of the image that it gives the end, a
    /// column of the image track that it doesn't pair (stick_format.md,
    /// "Symmetry"); the order knows places as written, so it proves where
    /// T(image) stands against the row only where T maps the row onto
    /// itself across x:
    ///
    /// - a `mirror_y` keeps x, so the free end stands left of the row where
    ///   the image column does;
    /// - a `mirror_x`, or a `half_turn` about the frame's own axis that
    ///   pairs the row with itself, mirrors x about the axis, about which
    ///   the row's ends are each other's images, so the free end stands left
    ///   of the row where the image column stands right of it;
    /// - anything else proves nothing: a `half_turn` about two sets, which
    ///   may turn off the axis, or one that pairs the row with another,
    ///   whose width may differ, or with none.
    ///
    /// Any one statement's proof holds: the expansion writes each existing
    /// statement's correspondence, the free end's pair with its image among
    /// them, or refuses the diagram, and the lowering holds every pair of
    /// every correspondence as a hard constraint, refusing a layout where it
    /// can't (the expansion's `correspond`, the lowering's
    /// `graph_rows::correspondences`), so the
    /// free end stands at each statement's transform of its image at once.
    ///
    /// Whatever the statement's lines cover, the image column is a place
    /// that the proof compares, and so may make the judgement involved.
    /// An image that is another free end proves nothing.
    fn free_end(&self, wire: Id, side: Half, row: Id) -> FreeEnd {
        let o = &self.ix.order;
        let mut found = FreeEnd::default();
        let end = crate::variant::Place::End(wire, side);
        let Some((l, r)) = self.ix.ends_places(row) else {
            return found;
        };
        for (_, s) in all_symmetry(self.v) {
            for (a, b) in &s.judged.images {
                let image = if a.place == end {
                    b
                } else if b.place == end {
                    a
                } else {
                    continue;
                };
                let crate::variant::Place::Column(c) = image.place else {
                    let what = match image.place {
                        crate::variant::Place::End(other, half) => {
                            let w = self.v.wire(other);
                            let side = if half == Half::Left { "left" } else { "right" };
                            format!(
                                "the free end at the {side} of the wire on {:?} on {}",
                                w.net,
                                self.name(w.track)
                            )
                        }
                        _ => "no column".to_string(),
                    };
                    found.images.push(format!(
                        "under `{}` its image is {what}, which places it nowhere",
                        s.text
                    ));
                    continue;
                };
                let Some(at) = self.ix.column_place(c) else {
                    continue;
                };
                found.places.extend([at, l, r]);
                let own_image = s.judged.lines.iter().any(|&(x, y)| x == row && y == row);
                let (left, right) = match s.kind {
                    SymmetryKind::MirrorY => (o.forced(at, l), o.forced(r, at)),
                    SymmetryKind::MirrorX => (o.forced(r, at), o.forced(at, l)),
                    SymmetryKind::HalfTurn if s.about.is_none() && own_image => {
                        (o.forced(r, at), o.forced(at, l))
                    }
                    SymmetryKind::HalfTurn => {
                        let partner = s.judged.lines.iter().find_map(|&(x, y)| {
                            if x == row {
                                Some(y)
                            } else if y == row {
                                Some(x)
                            } else {
                                None
                            }
                        });
                        let why = if s.about.is_some() {
                            "it turns about two sets, which may stand off the frame's axis"
                                .to_string()
                        } else if let Some(other) = partner {
                            format!(
                                "it pairs {} with {}, whose width may differ",
                                self.name(row),
                                self.name(other)
                            )
                        } else {
                            format!(
                                "its lines don't take {}, which it so pairs with no row",
                                self.name(row)
                            )
                        };
                        found.images.push(format!(
                            "under `{}` it stands at the mirror place of {}, which proves nothing \
                             of its side of {}, as {why}",
                            s.text,
                            self.name(c),
                            self.name(row)
                        ));
                        continue;
                    }
                };
                found.left |= left;
                found.right |= right;
                if left || right {
                    // The image column's side, and the free end's, which a
                    // mirror_y keeps and the others swap.
                    let end = if left { "left" } else { "right" };
                    let image = match (s.kind == SymmetryKind::MirrorY, left) {
                        (true, _) => end,
                        (false, true) => "right",
                        (false, false) => "left",
                    };
                    found.images.push(format!(
                        "under `{}` it stands at the mirror place of {}, which the bound \
                         relations stand {image} of {}'s ends, so that the free end stands {end} \
                         of them",
                        s.text,
                        self.name(c),
                        self.name(row)
                    ));
                    continue;
                }
                let side = if s.kind == SymmetryKind::MirrorY {
                    "on the side of the wire's joins"
                } else {
                    "on the side opposite the wire's joins"
                };
                found.images.push(format!(
                    "under `{}` it stands at the mirror place of {}, which the bound relations \
                     would have to stand outside {}'s ends, {side}",
                    s.text,
                    self.name(c),
                    self.name(row)
                ));
            }
        }
        found
    }

    /// Why a `clear` refuses a wire or a strap on its lines that the order
    /// allows within the rows' ends but doesn't stand there for certain:
    /// the columns and bands of its joins, and the cleared rows, that a
    /// column's `unordered` leaves ordered by the bound relations alone.
    /// Why a `clear` refuses a wire on its lines that nothing involves, of
    /// no free end, which the bound relations don't prove clear of `rows`.
    fn unbound_route(&self, what: &str, net: &str, rows: &[Id]) -> String {
        format!(
            "this {what} on {net:?} isn't proven outside the ends of {}, which a `clear` keeps \
             clear of other nets and the lowering doesn't hold: the written order relates its \
             joins to the rows' ends only through what `columns` binds. Bound its joins on one \
             side of each row: a column written outside its ends and run across it, or a set of \
             a row whose ends `columns` writes there",
            self.names(rows)
        )
    }

    fn unproven_route(&self, what: &str, net: &str, columns: &[Id], bands: &[Id]) -> String {
        format!(
            "this {what} on {net:?} isn't proven clear of the rows' ends over the bands that a \
             `clear` keeps clear of other nets, which the lowering doesn't hold: {}, so the \
             written order relates its joins to the rows' ends only through what `columns` \
             binds; stand a column that it joins on its side of the rows, written outside their \
             ends and run across them, so that `columns` orders it against their ends, or don't \
             free the column there",
            self.released_words(columns, bands)
        )
    }

    /// Checks whose contacts or gate straps: a half only of a row whose
    /// pattern has a `|`, and a net that the devices there have such a
    /// terminal on (`gate`: gates, and the row's bulk where it has dummies).
    /// A row of cells' contacts are its instances' pins, on the nets of
    /// their connections, whatever the port, or a subcell's row's its
    /// subcell's pins, on their nets, and it has no gate straps.
    /// Whether `band` supports `only`/`without` pin filters: a row of schematic
    /// instances (`cells(...)` with a pattern, not a subcell) or a passive row.
    fn filterable_row(&self, band: Id) -> bool {
        match &self.v.thing(band).def {
            Def::Cells(c) => c.subcell.is_none(),
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Diodes(_) => {
                true
            }
            _ => false,
        }
    }

    /// All schematic `(device, terminal)` contact pins of `of` on `net`, for
    /// a filterable row (empty otherwise).
    fn row_pins(&self, of: Of, net: &str) -> BTreeSet<(String, String)> {
        let mut found = BTreeSet::new();
        let (pattern, cells, diode, terminals): (&Pattern, bool, bool, &[&str]) =
            match &self.v.thing(of.band).def {
                Def::Cells(c) if c.subcell.is_none() => (&c.pattern, true, false, &[]),
                Def::Resistors(r) => (&r.pattern, false, false, &["a", "b"]),
                Def::Capacitors(c) => (&c.pattern, false, false, &["a", "b"]),
                Def::CapacitorUnits(u) => (&u.pattern, false, false, &["a", "b"]),
                Def::Diodes(d) => (&d.pattern, false, true, &["a", "c"]),
                _ => return found,
            };
        for device in pattern.half(of.half) {
            let Some(d) = self.facts.devices.get(device.as_str()) else {
                continue;
            };
            if cells {
                for (term, term_net) in &d.terminals {
                    if term_net == net {
                        found.insert((device.clone(), term.clone()));
                    }
                }
            } else {
                let body = if diode { self.facts.body(device) } else { None };
                for &t in terminals {
                    if Some(t) != body && d.net(t) == Some(net) {
                        found.insert((device.clone(), t.to_string()));
                    }
                }
            }
        }
        found
    }

    /// The schematic `(device, terminal)` pins of `of` on `net` kept by `pins`
    /// (or all of them when `pins` is `None`), for a filterable row.
    fn selected_pins(
        &self,
        of: Of,
        net: &str,
        pins: Option<&PinFilter>,
    ) -> BTreeSet<(String, String)> {
        let all = self.row_pins(of, net);
        match pins {
            None => all,
            Some(filter) => all
                .into_iter()
                .filter(|(device, terminal)| filter.matches(device, terminal))
                .collect(),
        }
    }

    /// The earliest `(device, terminal)` shared by two joins/sets on the same
    /// `(band, net)`, if they overlap: opposite halves of one band are
    /// disjoint, while a whole band overlaps either half when both select a
    /// common pin.
    fn shared_pin(
        &self,
        a_of: Of,
        a_pins: Option<&PinFilter>,
        b_of: Of,
        b_pins: Option<&PinFilter>,
        net: &str,
    ) -> Option<(String, String)> {
        if a_of.band != b_of.band {
            return None;
        }
        if matches!(
            (a_of.half, b_of.half),
            (Some(Half::Left), Some(Half::Right)) | (Some(Half::Right), Some(Half::Left))
        ) {
            return None;
        }
        if a_pins.is_some_and(PinFilter::uses_sites) || b_pins.is_some_and(PinFilter::uses_sites) {
            return None;
        }
        let sa = self.selected_pins(a_of, net, a_pins);
        let sb = self.selected_pins(b_of, net, b_pins);
        sa.intersection(&sb).next().cloned()
    }

    /// Checks a join or set of contacts or gate straps (and its `only`/`without`
    /// pin filter, if any). Returns whether all checks succeeded.
    fn set(
        &mut self,
        of: Of,
        net: &str,
        gate: bool,
        pins: Option<&PinFilter>,
        range: Span,
    ) -> bool {
        let (pattern, dummies) = match &self.v.thing(of.band).def {
            Def::Row(row) => (&row.pattern, row.dummies),
            Def::Resistors(r) => (&r.pattern, 0),
            Def::Capacitors(c) => (&c.pattern, 0),
            Def::CapacitorUnits(u) => (&u.pattern, 0),
            Def::Diodes(d) => (&d.pattern, 0),
            Def::Cells(_) if gate => {
                self.fail(
                    range,
                    format!(
                        "{} is a row of cells, which has no gate straps: its instances' pins \
                         are its contacts, `contacts(row, net)`",
                        self.name(of.band)
                    ),
                );
                return false;
            }
            Def::Cells(c) => (&c.pattern, 0),
            _ => return false,
        };
        if of.half.is_some() && pattern.right.is_none() {
            self.fail(
                range,
                format!(
                    "{} has no halves, as its pattern {:?} has no `|`",
                    self.name(of.band),
                    pattern.text
                ),
            );
            return false;
        }
        if let Some(filter) = pins {
            let keyword = filter.kind.word();
            let is_cells = matches!(self.v.thing(of.band).def, Def::Cells(_));
            if filter.kind.is_site_list() && !is_cells {
                self.fail(
                    filter.range,
                    format!(
                        "`{keyword}` selects named sites of a row of cells, not a device row: \
                         {} has no block layout sites",
                        self.name(of.band)
                    ),
                );
                return false;
            }
            if !is_cells && let Some(entry) = filter.pins.iter().find(|p| p.site.is_some()) {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` uses {}, but {} is a device row and schematic device \
                         terminals have no named sites",
                        entry.code(),
                        self.name(of.band)
                    ),
                );
                return false;
            }
            match &self.v.thing(of.band).def {
                Def::Row(_) => {
                    self.fail(
                        filter.range,
                        format!(
                            "`{keyword}` selects pins of a row of cells or a passive row, not a \
                             row of transistors: {} is a row of transistors",
                            self.name(of.band)
                        ),
                    );
                    return false;
                }
                Def::Cells(c) if c.subcell.is_some() && !filter.kind.is_site_list() => {
                    let sub = c.subcell.as_deref().unwrap_or_default();
                    let site_hint = self
                        .subcell_site_keys_hint(sub, net)
                        .map(|keys| format!(" (available site keys on {net:?}: {keys})"))
                        .unwrap_or_default();
                    self.fail(
                        filter.range,
                        format!(
                            "`{keyword}` filters schematic instance pins, not a subcell's row: {} \
                             places private subcell `{sub}`; use `only_sites` or `without_sites` \
                             on {} instead{site_hint}",
                            self.name(of.band),
                            self.name(of.band),
                        ),
                    );
                    return false;
                }
                _ => {}
            }
        }
        let terminals: &[&str] = match (gate, &self.v.thing(of.band).def) {
            (true, _) => &["g"],
            (false, Def::Row(_)) => &["d", "s"],
            (false, Def::Diodes(_)) => &["a", "c"],
            (false, _) => &["a", "b"],
        };
        let cells = matches!(self.v.thing(of.band).def, Def::Cells(_));
        // A diode's terminal in the substrate or the well is its row's
        // body, its tap's rail, and no contact of the row's, as a
        // resistor's body is none: that terminal alone, whatever net its
        // other terminal is on.
        let diode = matches!(self.v.thing(of.band).def, Def::Diodes(_));
        let resistor = matches!(self.v.thing(of.band).def, Def::Resistors(_));
        let exported = matches!(&self.v.thing(of.band).def,
            Def::Cells(c) if c.exports.iter().any(|n| n == net));
        let found = exported
            || pattern.half(of.half).iter().any(|device| {
                let body = if diode { self.facts.body(device) } else { None };
                self.facts.devices.get(device.as_str()).is_some_and(|d| {
                    (cells && d.nets().contains(&net))
                        || terminals
                            .iter()
                            .any(|t| Some(*t) != body && d.net(t) == Some(net))
                        || (gate && dummies > 0 && d.net("b") == Some(net))
                })
            });
        if !found {
            let whose = self.whose(of);
            let what = if gate { "gate strap" } else { "contact" };
            self.fail(range, format!("{whose} has no {what} of {net:?}"));
            return false;
        }
        let Some(filter) = pins else {
            return true;
        };
        let keyword = filter.kind.word();
        let whose = self.whose(of);
        let in_half: BTreeSet<&str> = pattern
            .half(of.half)
            .into_iter()
            .map(String::as_str)
            .collect();
        let in_whole: BTreeSet<&str> = pattern.half(None).into_iter().map(String::as_str).collect();
        if filter.kind.is_site_list() {
            return true;
        }
        let mut ok = true;
        for entry in &filter.pins {
            let pin_name = entry.name();
            if !in_half.contains(entry.device.as_str()) {
                let hint = if of.half.is_some() && in_whole.contains(entry.device.as_str()) {
                    " (it stands in the other half)".to_string()
                } else if let Some((row_id, sub)) =
                    self.intervening_subcell_for_instance(&entry.device)
                {
                    let keys_hint = self
                        .subcell_site_keys_hint(sub, net)
                        .map(|keys| format!(" with site keys {keys}"))
                        .unwrap_or_default();
                    format!(
                        " (instance {:?} is inside private subcell `{sub}` placed in {}; \
                         address that private cut via `only_sites`/`without_sites` on {}{keys_hint})",
                        entry.device,
                        self.name(row_id),
                        self.name(row_id)
                    )
                } else {
                    String::new()
                };
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, but `{}` is not in {whose}{hint}",
                        entry.device
                    ),
                );
                ok = false;
                continue;
            }
            let Some(dev) = self.facts.devices.get(entry.device.as_str()) else {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, but `{}` is no device of the schematic",
                        entry.device
                    ),
                );
                ok = false;
                continue;
            };
            if resistor && entry.terminal == "body" && dev.terminals.contains_key("body") {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, which is the resistor's body, tied to \
                         its row's tap rail rather than a contact of the row"
                    ),
                );
                ok = false;
                continue;
            }
            if diode && self.facts.body(&entry.device) == Some(entry.terminal.as_str()) {
                self.fail(
                    entry.range,
                    format!(
                        "`{keyword}` names {pin_name:?}, which is the diode's body, tied to its \
                         row's tap rail rather than a contact of the row"
                    ),
                );
                ok = false;
                continue;
            }
            match dev.net(&entry.terminal) {
                None => {
                    let what = if cells { "port" } else { "terminal" };
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, but `{}` has no {what} {:?}",
                            entry.device, entry.terminal
                        ),
                    );
                    ok = false;
                }
                Some(_) if !cells && !terminals.contains(&entry.terminal.as_str()) => {
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, which is no contact terminal of `{}`",
                            entry.device
                        ),
                    );
                    ok = false;
                }
                Some(actual) if actual != net => {
                    self.fail(
                        entry.range,
                        format!(
                            "`{keyword}` names {pin_name:?}, whose net is {actual:?}, not {net:?}"
                        ),
                    );
                    ok = false;
                }
                Some(_) => {}
            }
        }
        if ok
            && filter.kind == PinFilterKind::Without
            && !filter.uses_sites()
            && self.selected_pins(of, net, Some(filter)).is_empty()
        {
            let what = if cells { "pins" } else { "contacts" };
            self.fail(
                filter.range,
                format!("`without` leaves {whose} with no {what} of {net:?}"),
            );
            return false;
        }
        ok
    }

    /// `of` in the diagram's words: its band, or the half of it.
    fn whose(&self, of: Of) -> String {
        match of.half {
            None => self.name(of.band),
            Some(Half::Left) => format!("the left half of {}", self.name(of.band)),
            Some(Half::Right) => format!("the right half of {}", self.name(of.band)),
        }
    }

    /// Under a statement centred on the frame's axis, which swaps left and
    /// right, a `mirror_x` or a `half_turn` without `about`, a part's image
    /// is the image set's part of the same word and count, as the axis is
    /// the centre that both count from (stick_format.md, "Symmetry"): so
    /// two columns that it pairs stand over parts alike, or neither over a
    /// part. Under a `half_turn` about two sets, whose centre may stand off
    /// the axis, the expansion checks them on the placed rows.
    fn over_parts(&mut self, symmetry: &Symmetry) {
        if symmetry.about.is_some() {
            return;
        }
        let parts = |column: &Column| -> Vec<(PartEnd, i64)> {
            column
                .over
                .iter()
                .flat_map(|over| over.parts.iter().map(|p| (p.end, p.n)))
                .collect()
        };
        let how = if symmetry.kind.swaps_x() {
            "which turns about the frame's axis"
        } else {
            "which keeps each part on its own side of the frame's axis"
        };
        for &(a, b) in &symmetry.columns {
            let (x, y) = (self.v.column(a), self.v.column(b));
            if x.over.as_ref().is_some_and(|o| o.pins.is_some())
                || y.over.as_ref().is_some_and(|o| o.pins.is_some())
            {
                // Expansion's `over_images` checks placed contacts when either
                // column narrows `over` by `only`/`without`.
                continue;
            }
            let (px, py) = (parts(x), parts(y));
            if px == py {
                continue;
            }
            let range = [y, x]
                .iter()
                .find_map(|c| c.over.as_ref().filter(|o| !o.parts.is_empty()))
                .map_or(symmetry.range, |over| over.range);
            self.fail(
                range,
                format!(
                    "{} and {} are images under this {}, {how}, \
                     but stand over different parts: a part's image is the image set's part \
                     of the same word and count",
                    self.name(a),
                    self.name(b),
                    symmetry.kind.word()
                ),
            );
        }
    }

    fn contact_set(&mut self, set: &ContactSet) {
        self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
    }

    /// The bands that a wire or a rail on `line` may name: a row's own track
    /// its row and the nearest row beyond it on its side; a track in `rows`,
    /// or a rail, the nearest band above and below, with only tracks between.
    fn nameable(&self, line: Id) -> BTreeSet<Id> {
        let mut found = BTreeSet::new();
        let Some((f, at)) = self.ix.height(line) else {
            return found;
        };
        let lines = &self.ix.lines[f];
        let nearest = |from: usize, up: bool| -> Option<Id> {
            let mut i = from as isize;
            loop {
                i += if up { -1 } else { 1 };
                let id = *lines.get(usize::try_from(i).ok()?)?;
                match &self.v.thing(id).def {
                    Def::Track(_) => continue,
                    Def::Row(_)
                    | Def::Resistors(_)
                    | Def::Capacitors(_)
                    | Def::CapacitorUnits(_)
                    | Def::Diodes(_)
                    | Def::Cells(_) => {
                        return Some(id);
                    }
                    _ => return None,
                }
            }
        };
        let row = match &self.v.thing(line).def {
            Def::Track(track) => track.row,
            _ => None,
        };
        match row {
            Some((row, side)) => {
                found.insert(row);
                let (_, row_at) = self.ix.line[&row];
                found.extend(nearest(row_at, side == Side::Up));
            }
            None => {
                found.extend(nearest(at, true));
                found.extend(nearest(at, false));
            }
        }
        found
    }

    /// Whether `net`'s terminals of `band` are a row of capacitor units'
    /// feet, the ends of its units' legs, its terminals b.
    fn feet(&self, band: Id, net: &str) -> bool {
        matches!(&self.v.thing(band).def, Def::CapacitorUnits(u) if u.feet_of(net))
    }

    /// Checks that a wire on `track` may take `net`'s feet of `band`, a row
    /// of capacitor units: a wire of a track in the channel on the row's
    /// legs' side, the nearest band beyond the track towards the row being
    /// the row, with only tracks between (stick_format.md, "Passive rows").
    /// It is the one wire of a passive row's own frame that takes the row's
    /// terminals: each foot leaves by a stub on the plates' metal to a via
    /// beyond the row's bound, on the track's side, which an order holds
    /// there, as a script's stub is held; so a track on the other side, a
    /// row's own, or one of another frame, which stands at the terminals'
    /// height or beyond the row's other side, is refused.
    fn feet_track(&mut self, track: Id, band: Id, net: &str, range: Span) {
        let Def::CapacitorUnits(units) = &self.v.thing(band).def else {
            return;
        };
        let down = units.legs == Side::Down;
        let in_rows = matches!(&self.v.thing(track).def, Def::Track(t) if t.row.is_none());
        let here = self.ix.height(track);
        let there = self.ix.height(band);
        let found = match (in_rows, here, there) {
            (true, Some((f, at)), Some((g, _))) if f == g => {
                let lines = &self.ix.lines[f];
                // The nearest band towards the row: above the track where
                // the legs leave down, below it where they leave up.
                let mut i = at as isize;
                loop {
                    i += if down { -1 } else { 1 };
                    let Some(&id) = usize::try_from(i).ok().and_then(|k| lines.get(k)) else {
                        break None;
                    };
                    if matches!(self.v.thing(id).def, Def::Track(_)) {
                        continue;
                    }
                    break Some(id);
                }
            }
            _ => None,
        };
        if found == Some(band) {
            return;
        }
        let (side, beyond) = if down {
            ("down", "below it")
        } else {
            ("up", "above it")
        };
        self.fail(
            range,
            format!(
                "{} takes {}'s feet of {net:?}, but stands {}: a row of capacitor units' feet are \
                 taken by a wire of a track in `rows` in the channel on the row's legs' side, \
                 its legs leaving {side}, so {beyond} with only tracks between, where each foot's \
                 stub reaches a via beyond the row's bound",
                self.name(track),
                self.name(band),
                match (in_rows, here, there) {
                    (_, Some((f, _)), Some((g, _))) if f != g => "in another frame",
                    (false, ..) => "over a row as a row's own track",
                    (true, Some((_, at)), Some((_, row))) if (at < row) == down => {
                        "on the row's other side"
                    }
                    _ => "beyond another band, not in the row's channel",
                }
            ),
        );
    }

    /// Refuses `what`, which takes `net`'s feet of `band`, a row of
    /// capacitor units, by other than a wire of a track in its channel: a
    /// strap stands at its terminals' height, within the row's bound, a
    /// rail joins on m1, and a column `over` them rises from a via on one,
    /// each where the plates' space keeps metal off (stick_format.md,
    /// "Passive rows").
    fn feet_elsewhere(&mut self, band: Id, net: &str, what: &str, range: Span) {
        self.fail(
            range,
            format!(
                "{what} takes {}'s feet of {net:?}, which a wire of a track in the channel on the \
                 row's legs' side alone takes: a foot leaves by a stub on the plates' metal to a \
                 via beyond the row's bound, which the channel's track holds, where a strap \
                 stands at its terminals' height, within the bound, and a via on a foot within \
                 the plate's space of its own plate",
                self.name(band)
            ),
        );
    }

    /// Checks that a wire or a rail on `line` may name `band`'s contacts or
    /// gate straps: a row that `nameable` gives, or a passive row of a
    /// neighbouring frame, for a wire. A row of cells is named as a row of
    /// transistors is, its own tracks lying over it, by a wire alone: a
    /// rail's joins are the rows' contacts on m1, which a cell's pins
    /// needn't be.
    fn names_row(&mut self, line: Id, band: Id, wire: bool, range: Span) {
        if !wire && matches!(self.v.thing(band).def, Def::Cells(_)) {
            self.fail(
                range,
                format!(
                    "{} names {}, a row of cells: a rail joins a row of transistors' contacts \
                     on m1, and a cell's pins are joined by a wire on a track or by a strap",
                    self.name(line),
                    self.name(band)
                ),
            );
            return;
        }
        let here = self.ix.height(line).map(|(f, _)| f);
        let there = self.ix.height(band).map(|(f, _)| f);
        let passive = matches!(
            self.v.thing(band).def,
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Diodes(_)
        );
        // A passive row has no tracks of its own: straps join its terminals
        // in its frame, and a wire lists them only from a neighbouring frame
        // (stick_format.md, "Passive rows").
        if passive {
            if let (Some(a), Some(b)) = (here, there)
                && a.abs_diff(b) == 1
            {
                return;
            }
            self.fail(
                range,
                format!(
                    "{} names {}, a passive row of {}: straps join a passive row's terminals, \
                     and a wire lists them only from a neighbouring frame",
                    self.name(line),
                    self.name(band),
                    if here == there {
                        "its own frame"
                    } else {
                        "a frame that isn't its neighbour"
                    }
                ),
            );
            return;
        }
        if self.nameable(line).contains(&band) {
            return;
        }
        let what = if wire {
            "a wire on it may name its row, the nearest row beyond it on its side, or for a \
             track in `rows` the nearest row above or below it, with only tracks between, and \
             a passive row of a neighbouring frame"
        } else {
            "a rail's contacts and gate straps are of the nearest row above or below it, with \
             only tracks between"
        };
        self.fail(
            range,
            format!(
                "{} names {}, which {} can't: {what}",
                self.name(line),
                self.name(band),
                self.name(line)
            ),
        );
    }

    /// Where `band`'s ends stand, as a place of contacts or a rail's end.
    fn band_place(&self, band: Id, rail: bool) -> JoinAt {
        match self.ix.ends_places(band) {
            Some((left, right)) => JoinAt::Band {
                band,
                left,
                right,
                rail,
            },
            None => JoinAt::Free,
        }
    }

    /// Checks that the order of joins, items of one join or joins in
    /// brackets, each with where it stands and its range, agrees with
    /// `columns`: columns in their order; a column after a band's contacts
    /// right of its left end, before them left of its right end, among them
    /// within their ends; a rail's end beyond the columns before and after
    /// it. A column against a band that it is unordered against is judged
    /// by the bound relations alone ([`Order`]), and refused only where
    /// every placement that they allow breaks the join's order.
    fn order(&mut self, what: &str, items: &[Vec<(JoinAt, Span)>]) {
        let mut last_column: Option<(X, Span)> = None;
        for (i, item) in items.iter().enumerate() {
            for &(place, range) in item {
                if let JoinAt::Column(x) = place {
                    if let Some((before, _)) = last_column
                        && before >= x.at
                    {
                        self.fail(
                            range,
                            format!(
                                "this column stands before, or is, the one written before it in \
                                 {what}, where they are written in the order of `columns`"
                            ),
                        );
                    }
                    last_column = Some((x.at, range));
                }
            }
            // Within brackets: each column among the contacts and gate
            // straps, all their bands' taken together, which fails only
            // where it stands at or left of every band's left end, or at or
            // right of every band's right end.
            let bands: Vec<(Id, Place, Place)> = item
                .iter()
                .filter_map(|&(place, _)| match place {
                    JoinAt::Band {
                        band, left, right, ..
                    } => Some((band, left, right)),
                    _ => None,
                })
                .collect();
            if !bands.is_empty() {
                let o = &self.ix.order;
                for &(place, range) in item {
                    let JoinAt::Column(x) = place else {
                        continue;
                    };
                    let left_of_all = bands.iter().all(|&(_, l, _)| o.not_after(x, l));
                    let right_of_all = bands.iter().all(|&(_, _, r)| o.not_after(r, x));
                    if left_of_all || right_of_all {
                        let names: Vec<String> = bands.iter().map(|b| self.name(b.0)).collect();
                        self.fail(
                            range,
                            format!(
                                "this column is in brackets with contacts or gate straps of {}, \
                                 but `columns` doesn't stand it within their ends",
                                names.join(" and ")
                            ),
                        );
                    }
                }
            }
            for later in &items[i + 1..] {
                for &(a, _) in item {
                    for &(b, range) in later {
                        self.before(what, a, b, range);
                    }
                }
            }
        }
    }

    /// Checks that `b`, written after `a`, may stand right of it, refused
    /// where the order puts it at or left of where it must stand right of
    /// ([`Order::not_after`]).
    fn before(&mut self, what: &str, a: JoinAt, b: JoinAt, range: Span) {
        let o = &self.ix.order;
        let problem = match (a, b) {
            (JoinAt::Column(_), JoinAt::Column(_)) | (JoinAt::Free, _) | (_, JoinAt::Free) => None,
            (JoinAt::Column(x), JoinAt::Band { band, left, right, rail }) => {
                let fails = if rail { o.not_after(left, x) } else { o.not_after(right, x) };
                fails.then(|| {
                    if rail {
                        format!("a column written before {} stands right of its left end", self.name(band))
                    } else {
                        format!(
                            "a column written before {}'s contacts or gate straps stands right of its right end",
                            self.name(band)
                        )
                    }
                })
            }
            (JoinAt::Band { band, left, right, rail }, JoinAt::Column(x)) => {
                let fails = if rail { o.not_after(x, right) } else { o.not_after(x, left) };
                fails.then(|| {
                    if rail {
                        format!(
                            "this column, written after {}, stands left of its right end",
                            self.name(band)
                        )
                    } else {
                        format!(
                            "this column, written after {}'s contacts or gate straps, stands left \
                             of its left end",
                            self.name(band)
                        )
                    }
                })
            }
            (
                JoinAt::Band { band: x, right: xr, rail: true, .. },
                JoinAt::Band { band: y, left: yl, rail: true, .. },
            ) => o.not_after(yl, xr).then(|| {
                format!(
                    "{} is written after {}, but its left end doesn't stand right of {}'s right end",
                    self.name(y),
                    self.name(x),
                    self.name(x)
                )
            }),
            _ => None,
        };
        if let Some(problem) = problem {
            self.fail(range, format!("{problem}, against the order of {what}"));
        }
    }

    /// Checks that contacts and gate straps written one after another, with
    /// no column between, are in the canonical order: the wire's frame's
    /// first, the upper row first, `contacts` before `gate`.
    fn canonical(&mut self, frame: Option<usize>, runs: &[Vec<(Of, bool, Span)>]) {
        for run in runs {
            let key = |of: Of, gate: bool| {
                let (f, at) = self.ix.height(of.band).unwrap_or((usize::MAX, 0));
                (Some(f) != frame, at, gate)
            };
            for pair in run.windows(2) {
                let (a, ag, _) = pair[0];
                let (b, bg, range) = pair[1];
                if key(a, ag) > key(b, bg) {
                    self.fail(
                        range,
                        "contacts and gate straps with no column between them are written this \
                         frame's before another frame's, the upper row first, `contacts` before \
                         `gate`",
                    );
                }
            }
        }
    }

    fn wire(&mut self, id: Id, wire: &Wire) {
        let what = format!("{}'s joins", self.name(id));
        let mut items = Vec::new();
        let mut runs: Vec<Vec<(Of, bool, Span)>> = vec![Vec::new()];
        let mut valid_contacts: Vec<&Contacts> = Vec::new();
        let count = wire.joins.len();
        for (i, item) in wire.joins.iter().enumerate() {
            let mut places = Vec::new();
            let mut seen_column = false;
            for join in item.joins() {
                match join {
                    Join::Via(via) => {
                        let column = self.v.via(*via).column;
                        let range = self.v.thing(*via).range;
                        self.same_net(&wire.net, column, range, "a wire");
                        if let Some(x) = self.ix.column_place(column) {
                            places.push((JoinAt::Column(x), range));
                        }
                        seen_column = true;
                        runs.push(Vec::new());
                    }
                    Join::Contacts(c) => {
                        if seen_column {
                            self.fail(
                                c.range,
                                "inside brackets, `contacts` and `gate` are written first and the \
                                 columns after",
                            );
                        }
                        self.join_net(&wire.net, &c.net, c.range);
                        if self.set(c.of, &c.net, false, c.pins.as_ref(), c.range) {
                            valid_contacts.push(c);
                        }
                        if self.feet(c.of.band, &c.net) {
                            self.feet_track(wire.track, c.of.band, &c.net, c.range);
                        } else {
                            self.names_row(wire.track, c.of.band, true, c.range);
                        }
                        places.push((self.band_place(c.of.band, false), c.range));
                        runs.last_mut().expect("a run").push((c.of, false, c.range));
                    }
                    Join::Gate(g) => {
                        if seen_column {
                            self.fail(
                                g.range,
                                "inside brackets, `contacts` and `gate` are written first and the \
                                 columns after",
                            );
                        }
                        self.join_net(&wire.net, &g.net, g.range);
                        self.set(g.of, &g.net, true, None, g.range);
                        if self.feet(g.of.band, &g.net) {
                            self.feet_track(wire.track, g.of.band, &g.net, g.range);
                        } else {
                            self.names_row(wire.track, g.of.band, true, g.range);
                        }
                        places.push((self.band_place(g.of.band, false), g.range));
                        runs.last_mut().expect("a run").push((g.of, true, g.range));
                    }
                    Join::End(range) => {
                        if i != 0 && i + 1 != count {
                            self.fail(*range, "`end()` is a wire's first join or its last");
                        }
                        places.push((JoinAt::Free, *range));
                    }
                }
            }
            items.push(places);
        }
        self.order(&what, &items);
        let frame = self.ix.height(wire.track).map(|(f, _)| f);
        self.canonical(frame, &runs);
        self.covered(wire, &valid_contacts);
        self.pin(id, wire.pin.as_ref(), &wire.to);
    }

    /// Checks that `contacts` joins of one wire or strap on the same
    /// `(band, net)` select disjoint schematic pins whenever any of them
    /// narrows pins with `only`/`without`.
    fn disjoint_pins(&mut self, contacts: &[&Contacts], what: &str) {
        let mut by_band_net: BTreeMap<(Id, &str), Vec<&Contacts>> = BTreeMap::new();
        for &c in contacts {
            if self.filterable_row(c.of.band) {
                by_band_net
                    .entry((c.of.band, c.net.as_str()))
                    .or_default()
                    .push(c);
            }
        }
        for ((band, net), joins) in by_band_net {
            if joins.len() < 2 || joins.iter().all(|c| c.pins.is_none()) {
                continue;
            }
            let mut seen: Vec<&Contacts> = Vec::new();
            for c in joins {
                let mut dup = None;
                for earlier in &seen {
                    if let Some((dev, term)) = self.shared_pin(
                        earlier.of,
                        earlier.pins.as_ref(),
                        c.of,
                        c.pins.as_ref(),
                        net,
                    ) {
                        dup = Some((dev, term));
                        break;
                    }
                }
                if let Some((dev, term)) = dup {
                    self.fail(
                        c.range,
                        format!(
                            "{what} joins {}'s pin \"{dev}.{term}\" of {net:?} twice: joins that \
                             narrow pins with `only` or `without` must name disjoint pins",
                            self.name(band)
                        ),
                    );
                } else {
                    seen.push(c);
                }
            }
        }
    }

    /// The parts of one set that a wire joins cover the set exactly once, as
    /// a wire takes a set whole (stick_format.md, "Halves"): judged on the
    /// text, each `inner(S, n)` beside its complement `outer(S, -n)`, or
    /// `outer(S, n)` beside `inner(S, -n)`, and each of those whole or
    /// itself parted so. Contacts of the set that the rows place would make
    /// no other split certain at every finger count. Also refuses mixing
    /// `inner`/`outer` with `only`/`without` on one set, and enforces pin
    /// disjointness among filtered joins of one wire.
    fn covered(&mut self, wire: &Wire, valid_contacts: &[&Contacts]) {
        let mut mixed_bands: BTreeSet<(Id, &str)> = BTreeSet::new();
        let contacts: Vec<&Contacts> = wire
            .joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|j| match j {
                Join::Contacts(c) => Some(c),
                _ => None,
            })
            .collect();
        for c in &contacts {
            if c.pins.is_none() {
                continue;
            }
            let has_part = contacts.iter().any(|o| {
                o.of.band == c.of.band
                    && o.net == c.net
                    && !o.parts.is_empty()
                    && !matches!(
                        (o.of.half, c.of.half),
                        (Some(Half::Left), Some(Half::Right))
                            | (Some(Half::Right), Some(Half::Left))
                    )
            });
            if has_part {
                mixed_bands.insert((c.of.band, c.net.as_str()));
                self.fail(
                    c.range,
                    format!(
                        "this wire mixes `inner`/`outer` and `only`/`without` on {}'s contacts \
                         of {:?}: split one set by position (`inner`/`outer`) or by pin name \
                         (`only`/`without`), not both",
                        self.whose(c.of),
                        c.net
                    ),
                );
            }
        }
        let mut sets: BTreeMap<(Of, &str, bool), Vec<PartJoin>> = BTreeMap::new();
        for join in wire.joins.iter().flat_map(Item::joins) {
            let (of, net, gate, parts, range) = match join {
                Join::Contacts(c) => (c.of, c.net.as_str(), false, &c.parts, c.range),
                Join::Gate(g) => (g.of, g.net.as_str(), true, &g.parts, g.range),
                Join::Via(_) | Join::End(_) => continue,
            };
            if !gate && mixed_bands.contains(&(of.band, net)) {
                continue;
            }
            sets.entry((of, net, gate))
                .or_default()
                .push((parts.as_slice(), range));
        }
        for ((of, net, gate), joins) in sets {
            if joins.iter().all(|(parts, _)| parts.is_empty()) {
                continue;
            }
            if let Err((range, why)) = cover(&joins, 0) {
                let whose = self.whose(of);
                let what = if gate { "gate straps" } else { "contacts" };
                self.fail(
                    range,
                    format!(
                        "the parts of {whose}'s {what} of {net:?} that this wire joins don't \
                         cover them exactly once: {why}; a wire takes a set whole, so a part's \
                         join is written beside its complement's, `outer(S, n)` beside \
                         `inner(S, -n)`"
                    ),
                );
            }
        }
        let unmixed: Vec<&Contacts> = valid_contacts
            .iter()
            .copied()
            .filter(|c| !mixed_bands.contains(&(c.of.band, c.net.as_str())))
            .collect();
        self.disjoint_pins(&unmixed, "this wire");
    }

    fn rail(&mut self, id: Id, rail: &Rail) {
        let mut seen_column = false;
        for join in &rail.joins {
            match join {
                RailJoin::Via(via) => {
                    let column = self.v.via(*via).column;
                    let range = self.v.thing(*via).range;
                    self.same_net(&rail.net, column, range, "a rail");
                    seen_column = true;
                }
                RailJoin::Contacts(c) => {
                    if seen_column {
                        self.fail(
                            c.range,
                            "a rail's `contacts` and `gate` are written first, then its columns",
                        );
                    }
                    self.join_net(&rail.net, &c.net, c.range);
                    self.set(c.of, &c.net, false, None, c.range);
                    if self.feet(c.of.band, &c.net) {
                        self.feet_elsewhere(c.of.band, &c.net, "a rail", c.range);
                    } else {
                        self.names_row(id, c.of.band, false, c.range);
                    }
                }
                RailJoin::Gate(g) => {
                    if seen_column {
                        self.fail(
                            g.range,
                            "a rail's `contacts` and `gate` are written first, then its columns",
                        );
                    }
                    self.join_net(&rail.net, &g.net, g.range);
                    self.set(g.of, &g.net, true, None, g.range);
                    self.names_row(id, g.of.band, false, g.range);
                }
            }
        }
        let mut last: Option<X> = None;
        for join in &rail.joins {
            if let RailJoin::Via(via) = join
                && let Some(&x) = self.ix.column.get(&self.v.via(*via).column)
            {
                if last.is_some_and(|l| l >= x) {
                    self.fail(
                        self.v.thing(*via).range,
                        "a rail's columns are written in the order of `columns`",
                    );
                }
                last = Some(x);
            }
        }
        self.pin(id, rail.pin.as_ref(), &rail.to);
    }

    fn column(&mut self, id: Id, column: &Column) {
        if let Some(over) = &column.over {
            self.contact_set(over);
            if self.feet(over.of.band, &over.net) {
                self.feet_elsewhere(over.of.band, &over.net, "a column's `over`", over.range);
            }
            if over.net != column.net {
                self.fail(
                    over.range,
                    format!(
                        "{} is on {:?}, and stands over contacts of {:?}: `over` names the \
                         column's own net's contacts",
                        self.name(id),
                        column.net,
                        over.net
                    ),
                );
            }
        }
        if let Some(width) = column.width {
            let range = self.v.thing(id).range;
            let least = self.facts.pdk.min_widths.get(&column.layer).copied();
            if width <= 0 {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide: a column's width is more than 0 nm",
                        self.name(id)
                    ),
                );
            } else if let Some(least) = least.filter(|&least| width < least) {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide, under {}'s least width, {least} nm",
                        self.name(id),
                        column.layer
                    ),
                );
            }
            // As the lowering refuses a `width` statement's (widths.rs): a
            // wire centred on its points is a whole even number of grid
            // steps wide, and the drawing would round any other width out,
            // past the room that the lowering keeps for it.
            // In i128, as twice the grid may pass 64 bits.
            let grid = self.facts.pdk.grid;
            let twice = 2 * i128::from(grid);
            if width > 0 && grid > 0 && i128::from(width) % twice != 0 {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide: a column's width is a multiple of {twice} nm, \
                         twice the PDK's {grid} nm grid, as a column centred on its points is drawn",
                        self.name(id)
                    ),
                );
            }
        }
        self.pin(id, column.pin.as_ref(), &column.to);
        self.unordered(id, column);
    }

    /// Checks a column's `unordered` (stick_format.md, "Row ends"): each
    /// band is one whose height the column reaches, as against any other
    /// `columns` binds nothing to free, and no rail that the column joins,
    /// one that lists it or that a strap joins to it, as its side of that
    /// rail's end is how the two join, by a landing within the rail's ends
    /// or by the rail's metal taken on beyond one. `resolve` refuses a band
    /// of another frame.
    fn unordered(&mut self, id: Id, column: &Column) {
        let range = self.v.thing(id).range;
        for &band in &column.unordered {
            let reaches = self.ix.reaches_line(id, band);
            if !reaches {
                self.fail(
                    range,
                    format!(
                        "{} is unordered against {}, whose height it doesn't reach, which says \
                         nothing: `columns` orders a column only against the bands that it \
                         passes or stands among",
                        self.name(id),
                        self.name(band)
                    ),
                );
                continue;
            }
            let Def::Rail(rail) = &self.v.thing(band).def else {
                continue;
            };
            let via_of = |join: &StrapJoin| matches!(join, StrapJoin::Via(via) if self.v.via(*via).column == id);
            let lists = rail
                .joins
                .iter()
                .any(|j| matches!(j, RailJoin::Via(via) if self.v.via(*via).column == id));
            let strapped = all_straps(self.v).any(|strap| {
                let joins = || strap.joins.iter().flat_map(Item::joins);
                joins().any(|j| matches!(j, StrapJoin::Rail(Landing { rail, .. }) if *rail == band))
                    && joins().any(via_of)
            });
            if lists || strapped {
                self.fail(
                    range,
                    format!(
                        "{} is unordered against {}, a rail that it joins: its side of the rail's \
                         end is how the two join, by a landing within its ends or by its metal \
                         taken on beyond one, which `columns` says",
                        self.name(id),
                        self.name(band)
                    ),
                );
            }
        }
    }

    /// Checks a strap's `width`, as a column's is, on no diode, whose m1
    /// stands on its contacts' and gate straps' windows: more than 0 nm, no less
    /// than the least width of the layer that its pieces stand on, a
    /// multiple of twice the PDK's grid, and the width of a `width`
    /// statement that sizes its net on that layer where one does, as the
    /// lowering holds a segment's own width to its net's (widths.rs).
    fn strap_width(&mut self, strap: &Strap) {
        let Some(width) = strap.width else { return };
        if strap.is_diode() {
            self.fail(
                strap.range,
                format!(
                    "this strap is a diode, {width} nm wide: its pieces are m1 on its row's \
                     contacts and gate straps, which hold no metal wider than their windows, so a \
                     diode takes no width"
                ),
            );
            return;
        }
        let layer = strap.pieces_layer().to_string();
        let least = self.facts.pdk.min_widths.get(&layer).copied();
        let grid = self.facts.pdk.grid;
        let twice = 2 * i128::from(grid);
        if width <= 0 {
            self.fail(
                strap.range,
                format!("this strap is {width} nm wide: a strap's width is more than 0 nm"),
            );
            return;
        }
        if let Some(least) = least.filter(|&least| width < least) {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide, under {layer}'s least width, {least} nm, on \
                     which its pieces stand"
                ),
            );
        }
        if grid > 0 && i128::from(width) % twice != 0 {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide: a strap's width is a multiple of {twice} nm, \
                     twice the PDK's {grid} nm grid, as a wire centred on its points is drawn"
                ),
            );
        }
        // A `width` statement sizes the metals from m2 up.
        let routed = self.facts.pdk.metals.iter().skip(1).any(|m| *m == layer);
        let stated = self
            .v
            .statements
            .iter()
            .find_map(|statement| match &statement.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } if routed
                    && nets.contains(&strap.net)
                    && layers.as_ref().is_none_or(|l| l.contains(&layer)) =>
                {
                    Some(*value)
                }
                _ => None,
            });
        if let Some(stated) = stated.filter(|&stated| stated != width) {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide, where a `min_width` statement sizes {:?}'s \
                     every wire on {layer} {stated} nm wide: a net's wires on a layer that a \
                     `min_width` sizes are one width, so leave the strap's `min_width` out, or \
                     the net's on {layer}",
                    strap.net
                ),
            );
        }
    }

    fn strap(&mut self, strap: &Strap) {
        self.strap_width(strap);
        let what = "the strap's joins";
        // A pin between two columns is the strap's piece between two of
        // its own: a strap side by side that joins both.
        if let Some(Pin::Between(a, b)) = strap.pin
            && a == b
        {
            self.fail(
                strap.range,
                format!(
                    "the strap on {:?}'s pin is between two columns, and it names {} twice",
                    strap.net,
                    self.name(a)
                ),
            );
        } else if let Some(Pin::Between(a, b)) = strap.pin {
            let columns: Vec<Id> = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .filter_map(|join| match join {
                    StrapJoin::Via(via) => Some(self.v.via(*via).column),
                    _ => None,
                })
                .collect();
            for end in [a, b] {
                if !columns.contains(&end) {
                    self.fail(
                        strap.range,
                        format!(
                            "the strap on {:?}'s pin is between two columns that it joins, and \
                             it joins no {}",
                            strap.net,
                            self.name(end)
                        ),
                    );
                }
            }
        }
        let mut valid_contacts: Vec<&Contacts> = Vec::new();
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Rail(Landing { rail, .. }) => {
                    let net = self.v.rail(*rail).net.clone();
                    if net != strap.net {
                        self.fail(
                            strap.range,
                            format!(
                                "the strap on {:?} names {}, a rail on {net:?}: a strap's joins \
                                 are of its own net",
                                strap.net,
                                self.name(*rail)
                            ),
                        );
                    }
                }
                StrapJoin::Via(via) => {
                    let column = self.v.via(*via).column;
                    self.same_net(&strap.net, column, self.v.thing(*via).range, "a strap");
                }
                StrapJoin::Contacts(c) => {
                    self.join_net(&strap.net, &c.net, c.range);
                    if self.set(c.of, &c.net, false, c.pins.as_ref(), c.range) {
                        valid_contacts.push(c);
                    }
                    if self.feet(c.of.band, &c.net) {
                        self.feet_elsewhere(c.of.band, &c.net, "a strap", c.range);
                    }
                }
                StrapJoin::Gate(g) => {
                    self.join_net(&strap.net, &g.net, g.range);
                    self.set(g.of, &g.net, true, None, g.range);
                }
            }
        }
        self.disjoint_pins(&valid_contacts, "this strap");
        if Index::vertical(strap) {
            // Upper first, `contacts` before `gate` within one row.
            let mut last: Option<((usize, usize), bool)> = None;
            for join in strap.joins.iter().flat_map(Item::joins) {
                let (of, gate, range) = match join {
                    StrapJoin::Contacts(c) => (c.of, false, c.range),
                    StrapJoin::Gate(g) => (g.of, true, g.range),
                    _ => continue,
                };
                let key = (self.ix.height(of.band).unwrap_or_default(), gate);
                if last.is_some_and(|l| l > key) {
                    self.fail(
                        range,
                        "a strap between things one above the other is written upper first, and \
                         `contacts` before `gate` within one row",
                    );
                }
                last = Some(key);
            }
            return;
        }
        let items: Vec<Vec<(JoinAt, Span)>> = strap
            .joins
            .iter()
            .map(|item| {
                item.joins()
                    .iter()
                    .map(|join| match join {
                        StrapJoin::Rail(Landing { rail, .. }) => {
                            (self.band_place(*rail, true), strap.range)
                        }
                        StrapJoin::Via(via) => {
                            let column = self.v.via(*via).column;
                            let range = self.v.thing(*via).range;
                            match self.ix.column_place(column) {
                                Some(x) => (JoinAt::Column(x), range),
                                None => (JoinAt::Free, range),
                            }
                        }
                        StrapJoin::Contacts(c) => (self.band_place(c.of.band, false), c.range),
                        StrapJoin::Gate(g) => (self.band_place(g.of.band, false), g.range),
                    })
                    .collect()
            })
            .collect();
        self.order(what, &items);
    }

    fn same_net(&mut self, net: &str, column: Id, range: Span, what: &str) {
        let theirs = &self.v.column(column).net;
        if theirs != net {
            self.fail(
                range,
                format!(
                    "{} is on {theirs:?}, where {what} on {net:?} lists only columns of its own net",
                    self.name(column)
                ),
            );
        }
    }

    fn join_net(&mut self, net: &str, theirs: &str, range: Span) {
        if theirs != net {
            self.fail(
                range,
                format!("this join is of {theirs:?}, where its wire, rail or strap is on {net:?}"),
            );
        }
    }

    /// Checks a pin: an edge in `to`; `[a, b]` two things joined to the
    /// thing.
    fn pin(&mut self, id: Id, pin: Option<&Pin>, to: &[Edge]) {
        let range = self.v.thing(id).range;
        match pin {
            Some(Pin::Edge(edge)) if !to.contains(edge) => self.fail(
                range,
                format!(
                    "{}'s pin is from the {edge} edge, which it doesn't run on to: `to` has no {:?}",
                    self.name(id),
                    edge.as_str()
                ),
            ),
            Some(Pin::Between(a, b)) => {
                for &end in [a, b] {
                    if !self.joined(id, end) {
                        self.fail(
                            range,
                            format!(
                                "{}'s pin is between things joined to it, and {} isn't",
                                self.name(id),
                                self.name(end)
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether `other` is joined to `id`: a column listed by a wire or a
    /// rail, a track one of whose wires lists a column, a rail that lists
    /// it or a strap that joins both.
    fn joined(&self, id: Id, other: Id) -> bool {
        let (column, line) = match (&self.v.thing(id).def, &self.v.thing(other).def) {
            (Def::Column(_), _) => (id, other),
            (_, Def::Column(_)) => (other, id),
            _ => return false,
        };
        let landed = self
            .ix
            .landings
            .get(&column)
            .is_some_and(|l| l.iter().any(|(at, ..)| *at == line));
        if landed {
            return true;
        }
        match &self.v.thing(id).def {
            Def::Wire(wire) => wire
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, Join::Via(v) if self.v.via(*v).column == column)),
            _ => false,
        }
    }

    // ---- The statements ----

    /// Checks `continues = True` on `contacts(...)` joins across wires and straps:
    /// refuses cut options (`cuts = ...`), non-cell rows, and `inner`/`outer` parts.
    fn continues_joins(&mut self) {
        let mut errors: Vec<(Span, &'static str)> = Vec::new();
        let mut check_contacts = |c: &Contacts| {
            if !c.continues {
                return;
            }
            if c.cuts.is_some() {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` cannot specify `cuts`: a continuation \
                     extends the offered strip directly on its own layer without a via",
                ));
            }
            if !self.ix.cells(c.of) {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` applies only to contacts on a `cells(...)` \
                     row",
                ));
            }
            if !c.parts.is_empty() {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` cannot be wrapped in `inner`/`outer`",
                ));
            }
        };
        for thing in &self.v.things {
            if let Def::Wire(wire) = &thing.def {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    if let Join::Contacts(c) = join {
                        check_contacts(c);
                    }
                }
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                if let StrapJoin::Contacts(c) = join {
                    check_contacts(c);
                }
            }
        }
        for (range, msg) in errors {
            self.fail(range, msg);
        }
    }

    fn statements(&mut self) {
        let statements = &self.v.statements;
        let mut widths: BTreeMap<&str, Span> = BTreeMap::new();
        let mut single: BTreeMap<&str, Span> = BTreeMap::new();
        let mut shields: BTreeMap<&str, &str> = BTreeMap::new();
        // The sets that meet, the rows passed through and the rows that
        // the fill keeps out of, each once.
        let mut met: Vec<&ContactSet> = Vec::new();
        let mut passed: BTreeSet<Id> = BTreeSet::new();
        let mut excluded: BTreeSet<Id> = BTreeSet::new();
        let mut duplicate_excluded = false;
        let metals = &self.facts.pdk.metals;
        let routed: BTreeSet<&str> = metals.iter().skip(1).map(String::as_str).collect();
        for s in statements {
            let range = s.range;
            match &s.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } => {
                    if nets.is_empty() {
                        self.fail(range, "this `min_width` names no net");
                    }
                    if *value <= 0 {
                        self.fail(
                            range,
                            format!("a width of {value} nm: a width is more than 0 nm"),
                        );
                    }
                    if let Some(layers) = layers {
                        if layers.is_empty() {
                            self.fail(
                                range,
                                "`layers = []` names no layer, which would read as every metal: \
                                 leave `layers` out for every metal from m2 up",
                            );
                        }
                        for layer in layers {
                            if !routed.contains(layer.as_str()) {
                                self.fail(
                                    range,
                                    format!(
                                        "{layer:?} is no layer that a width sizes: the PDK's metals \
                                         from m2 up"
                                    ),
                                );
                            }
                        }
                    }
                    for net in nets {
                        if widths.contains_key(net.as_str()) {
                            self.fail(
                                range,
                                format!(
                                    "{net:?} is sized by another `min_width` too, where one sizes \
                                     a net"
                                ),
                            );
                        }
                        widths.insert(net, range);
                        // Settled by the route's layers, as a landing on a
                        // cell's pins rises to its route ([`Index::pinned`]):
                        // nothing after the front end checks a width's net
                        // or its partner's.
                        if !self.routed(net) {
                            self.fail(
                                range,
                                format!("{net:?} has no metal from m2 up in the diagram for a width to size"),
                            );
                        }
                        for (_, symmetry) in all_symmetry(self.v) {
                            let partner = symmetry.partner(net);
                            if partner == net || !self.routed(partner) {
                                continue;
                            }
                            let sized = statements.iter().any(|o| {
                                matches!(&o.kind, StatementKind::Width { nets: n, value: v, layers: l }
                                    if n.iter().any(|x| x == partner) && v == value
                                        && l.as_deref().map(same_layers) == layers.as_deref().map(same_layers))
                            });
                            if !sized {
                                self.fail(
                                    range,
                                    format!(
                                        "{net:?}'s partner under {}, {partner:?}, isn't sized alike: \
                                         state a `min_width` of it of the same value and layers",
                                        symmetry.kind.word()
                                    ),
                                );
                            }
                        }
                    }
                }
                StatementKind::Spacing { a, b, times } => {
                    if a.is_empty() || b.is_empty() {
                        self.fail(range, "each list of a `spacing` names a net");
                    }
                    let both: Vec<&String> = a.iter().filter(|n| b.contains(n)).collect();
                    if !both.is_empty() {
                        self.fail(
                            range,
                            format!("{both:?} are in both lists of this `spacing`"),
                        );
                    }
                    if *times < 2 {
                        self.fail(
                            range,
                            format!("times = {times}: a whole number of each layer's least spacing, at least 2"),
                        );
                    }
                    let layers = |of: &BTreeMap<String, BTreeSet<String>>,
                                  nets: &[String]|
                     -> BTreeSet<String> {
                        nets.iter()
                            .flat_map(|n| of.get(n).into_iter().flatten())
                            .filter(|l| routed.contains(l.as_str()))
                            .cloned()
                            .collect()
                    };
                    // Each list's metal from m2 up that may be, as a
                    // landing on a cell's pins may hold the layers below its
                    // route: a list that has none maybe has none, as its
                    // routes are below m2, and two lists that share no layer
                    // maybe share none. Where they share one maybe and none
                    // for certain, a pin's layer decides, which the front end
                    // doesn't know: it leaves the spacing to the lowering
                    // (routing/lowering/rules/spacings.rs), which counts each via
                    // stack's metal, keeps the two apart on each layer that
                    // they share, and refuses the spacing where the drawn
                    // metal shares no layer, as `Layout.finish` does.
                    let (ma, mb) = (layers(&self.ix.maybe, a), layers(&self.ix.maybe, b));
                    if ma.is_empty() || mb.is_empty() {
                        self.fail(
                            range,
                            "a list of this `spacing` has no metal from m2 up in the diagram, which \
                             it would keep apart",
                        );
                    } else if ma.is_disjoint(&mb) {
                        self.fail(
                            range,
                            "the two lists of this `spacing` have metal on no layer from m2 up alike, \
                             where it would keep them apart",
                        );
                    }
                    for o in statements {
                        if let StatementKind::Shield { net, by } = &o.kind
                            && ((a.contains(net) && b.contains(by))
                                || (b.contains(net) && a.contains(by)))
                        {
                            self.fail(
                                range,
                                format!(
                                    "{by:?} shields {net:?}, within room for another wire of it, \
                                     which a spacing of the two contradicts: state one or the other"
                                ),
                            );
                        }
                    }
                }
                StatementKind::Shield { net, by } => {
                    let mut refused = false;
                    if !self.facts.is_power(by) {
                        self.fail(
                            range,
                            format!("{by:?} is no supply or ground port, which a shield is"),
                        );
                        refused = true;
                    }
                    if net == by {
                        self.fail(range, "a net can't shield itself");
                        refused = true;
                    }
                    match shields.get(net.as_str()) {
                        Some(other) if other != by => {
                            self.fail(
                                range,
                                format!("{net:?} is shielded by {other:?} already: one net shields a net"),
                            );
                            refused = true;
                        }
                        _ => {
                            shields.insert(net, by);
                        }
                    }
                    // The written order beside its columns, of a shield that
                    // could hold.
                    if !refused {
                        crate::shield::check(
                            self.ix,
                            self.facts,
                            net,
                            by,
                            range,
                            &mut self.diagnostics,
                        );
                    }
                }
                StatementKind::Clear { first, last } => self.clear(*first, *last, range),
                // Which diagram draws each device is the call tree's to
                // check (`parts::check_tree`): the block's own layout may
                // name the devices that its subcells draw.
                StatementKind::SameMetal { devices, coverage } => {
                    self.group(devices, range, Some(*coverage));
                }
                StatementKind::AllowUnrelatedConductors { devices } => {
                    self.group(devices, range, None);
                }
                StatementKind::LeastSpaces { nets, layers } => {
                    let rows_figures = layers.iter().any(|l| l == "poly" || l == "diff");
                    for layer in layers {
                        if !(metals.contains(layer) || layer == "poly" || layer == "diff") {
                            self.fail(
                                range,
                                format!(
                                    "{layer:?} is none of the PDK's metals, \"poly\" or \"diff\""
                                ),
                            );
                        }
                    }
                    if rows_figures
                        && (!nets.is_empty() || layers.iter().any(|l| metals.contains(l)))
                    {
                        self.fail(
                            range,
                            "the rows' poly and diffusion figures are the block's, of no net and of \
                             no metal: state them apart",
                        );
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::LeastSpaces { nets: n, layers: l } = &o.kind else {
                            continue;
                        };
                        let nets_meet =
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x));
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `least_spaces` covers some of the same nets on the same \
                                 layers: a line is kept at the least by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::LeastSpaces { nets: n, layers: l }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `least_spaces` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::LeastWidths { nets, layers } => {
                    for layer in layers {
                        if !metals.contains(layer) {
                            self.fail(range, format!("{layer:?} is none of the PDK's metals"));
                        }
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::LeastWidths { nets: n, layers: l } = &o.kind else {
                            continue;
                        };
                        let nets_meet =
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x));
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `least_widths` covers some of the same nets on the same \
                                 layers: a line is kept at the least by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::LeastWidths { nets: n, layers: l }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `least_widths` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::NoEndPads { nets, layers, at } => {
                    for layer in layers {
                        if !metals.contains(layer) {
                            self.fail(range, format!("{layer:?} is none of the PDK's metals"));
                        }
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::NoEndPads {
                            nets: n,
                            layers: l,
                            at: a,
                        } = &o.kind
                        else {
                            continue;
                        };
                        // Two that name joins meet at a join that both name;
                        // one that names joins meets one of nets at their
                        // nets, as it releases the vias of its joins' nets.
                        let nets_meet = if !at.is_empty() && !a.is_empty() {
                            at.iter().any(|x| a.contains(x))
                        } else {
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x))
                        };
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `no_end_pads` covers some of the same nets on the same \
                                 layers: a line's end pads are released by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::NoEndPads { nets: n, layers: l, .. }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `no_end_pads` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::SingleCuts { nets } => {
                    if nets.is_empty() {
                        self.fail(range, "this `single_cuts` names no net");
                    }
                    for net in nets {
                        if single.insert(net, range).is_some() {
                            self.fail(
                                range,
                                format!("{net:?} is named by another `single_cuts` too"),
                            );
                        }
                    }
                }
                StatementKind::PinsAt { pins } => {
                    let mut seen = BTreeSet::new();
                    for pin in pins {
                        match self.facts.ports.get(&pin.port) {
                            None => self.fail(
                                range,
                                format!("the pin {:?} is of no port of the schematic", pin.port),
                            ),
                            Some(port) if port.edge.is_none() => self.fail(
                                range,
                                format!(
                                    "the port {:?} declares no edge, along which its pin would stand",
                                    pin.port
                                ),
                            ),
                            Some(_) => {}
                        }
                        if !seen.insert(&pin.port) {
                            self.fail(range, format!("the port {:?} is placed twice", pin.port));
                        }
                    }
                }
                StatementKind::LeftOf { a, b, .. } | StatementKind::Above { a, b, .. } => {
                    self.ordered(&s.kind, *a, *b, range);
                }
                // The contacts exist; the column's order against them, which
                // no written order binds, is the solve's to hold.
                StatementKind::LeftOfContacts { contacts, .. } => self.contact_set(contacts),
                StatementKind::LeastGap { a, b, .. } | StatementKind::ExactGap { a, b, .. } => {
                    self.gap(*a, *b, range);
                }
                StatementKind::MostGap { a, b, length } => self.most_gap(*a, *b, *length, range),
                StatementKind::Abut { .. } => {}
                StatementKind::Meet { a, b } => {
                    if self.meet(a, b, range) {
                        for set in [a, b] {
                            let mut overlapped = false;
                            for earlier in &met {
                                if earlier.of.band != set.of.band || earlier.net != set.net {
                                    continue;
                                }
                                let same_filter = match (&earlier.pins, &set.pins) {
                                    (None, None) => true,
                                    (Some(x), Some(y)) => x.same(y),
                                    _ => false,
                                };
                                if earlier.of.half == set.of.half && same_filter {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already: a set \
                                             meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                                if let Some((dev, term)) = self.shared_pin(
                                    earlier.of,
                                    earlier.pins.as_ref(),
                                    set.of,
                                    set.pins.as_ref(),
                                    &set.net,
                                ) {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already (pin \
                                             \"{dev}.{term}\"): a pin meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                                // Subcell rows have no schematic devices for `shared_pin`, so
                                // compare whole-vs-half directly when neither side uses
                                // site-level filtering (`only_sites`/`without_sites`). Distinct
                                // site-filtered `meet` calls on the same private row and net are
                                // checked for overlap on resolved placed sites during placement.
                                let has_site_filter =
                                    earlier.pins.as_ref().is_some_and(PinFilter::uses_sites)
                                        || set.pins.as_ref().is_some_and(PinFilter::uses_sites);
                                if !has_site_filter
                                    && matches!(
                                        &self.v.thing(set.of.band).def,
                                        Def::Cells(c) if c.subcell.is_some()
                                    )
                                    && !matches!(
                                        (earlier.of.half, set.of.half),
                                        (Some(Half::Left), Some(Half::Right))
                                            | (Some(Half::Right), Some(Half::Left))
                                    )
                                {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already: a set \
                                             meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                            }
                            if !overlapped {
                                met.push(set);
                            }
                        }
                    }
                }
                StatementKind::LineUp { a, b } => self.line_up(a, b, range),
                StatementKind::PassThrough { rows, ports } => {
                    for &row in rows {
                        if !passed.insert(row) {
                            self.fail(
                                range,
                                format!(
                                    "{} is passed through twice: name each row of cells once, in \
                                     one `pass_through`",
                                    self.name(row)
                                ),
                            );
                        }
                    }
                    if ports.is_empty() {
                        self.fail(
                            range,
                            "this `pass_through` passes no port: its rows' cells join no port of \
                             the schematic that the diagram leaves unpinned, and a row passed \
                             through joins one at least (a pinned port keeps its own pin)",
                        );
                    }
                }
                StatementKind::ExcludeFill { rows } => {
                    for &row in rows {
                        if !excluded.insert(row) {
                            duplicate_excluded = true;
                            self.fail(
                                range,
                                format!(
                                    "{} is excluded from the fill twice: name each row once, in \
                                     one `exclude_fill`",
                                    self.name(row)
                                ),
                            );
                        }
                    }
                }
                StatementKind::AlignAxes { .. } => {}
                StatementKind::AlignLines { lines } => {
                    for line in lines {
                        self.check_line_expr(line);
                    }
                }
                StatementKind::LineAt(spec) => {
                    self.check_line_at(spec);
                }
            }
        }
        if !duplicate_excluded {
            self.exclude_fill_spans();
        }
        self.align_axes();
        self.check_align_lines();
        self.check_interface();
        // The nets of `single_cuts`: no `cuts` on their joins, and their
        // partners and images named too.
        for (net, &range) in &single {
            for (_, symmetry) in all_symmetry(self.v) {
                let partner = symmetry.partner(net);
                if !single.contains_key(partner) {
                    self.fail(
                        range,
                        format!(
                            "{net:?}'s partner under {}, {partner:?}, keeps two cuts: name it too, \
                             as mirror images take their cuts alike",
                            symmetry.kind.word()
                        ),
                    );
                }
            }
            let image = self.facts.image(net);
            if !single.contains_key(image) {
                self.fail(
                    range,
                    format!(
                        "{net:?}'s image under the schematic's pairs, {image:?}, keeps two cuts: \
                         name it too, as mirror images take their cuts alike"
                    ),
                );
            }
        }
        if !single.is_empty() {
            self.cuts_of_single(&single);
        }
    }

    /// Check `align_axes(...)` statements: multi-frame layout only, distinct
    /// frames per statement, shared-frame statements merged into one connected
    /// group without assigning two different items to one frame, and no
    /// `layout(align = ...)` when every frame is already covered.
    fn align_axes(&mut self) {
        let mut statements: Vec<(Span, &[Id])> = Vec::new();
        for s in &self.v.statements {
            if let StatementKind::AlignAxes { items } = &s.kind {
                statements.push((s.range, items.as_slice()));
            }
        }
        if statements.is_empty() {
            return;
        }
        if self.v.frames.len() < 2 {
            for &(range, _) in &statements {
                self.fail(
                    range,
                    "this `align_axes` aligns frames side by side, but the layout has only one \
                     frame",
                );
            }
            return;
        }
        let frame_of = |item: Id| -> Option<usize> {
            match &self.v.thing(item).def {
                Def::Frame(_) => self.v.frames.iter().position(|&f| f == item),
                Def::Rail(_) => self.v.thing(item).frame,
                _ => None,
            }
        };
        let mut groups: Vec<(BTreeMap<usize, Id>, Span)> = Vec::new();
        let mut has_error = false;
        for (range, items) in statements {
            let mut own: BTreeMap<usize, Id> = BTreeMap::new();
            let mut ok = true;
            for &item in items {
                let Some(f) = frame_of(item) else {
                    ok = false;
                    continue;
                };
                if let Some(&first) = own.get(&f) {
                    ok = false;
                    has_error = true;
                    if first == item {
                        self.fail(
                            range,
                            format!("{} is named twice in this `align_axes`", self.name(item)),
                        );
                    } else {
                        let frame_desc = self.v.thing(self.v.frames[f]).label.as_ref().map_or_else(
                            || "the same frame".to_string(),
                            |label| format!("frame `{label}`"),
                        );
                        self.fail(
                            range,
                            format!(
                                "{} and {} both belong to {frame_desc}: `align_axes` aligns at \
                                 most one axis or rail of each frame",
                                self.name(first),
                                self.name(item),
                            ),
                        );
                    }
                } else {
                    own.insert(f, item);
                }
            }
            if !ok {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(g, _)| own.keys().any(|f| g.contains_key(f)));
            let first_range = meeting.first().map_or(range, |(_, r)| *r);
            let mut merged = BTreeMap::new();
            for (g, _) in meeting {
                for (f, item) in g {
                    merged.insert(f, item);
                }
            }
            let mut conflict = false;
            for (f, item) in own {
                if let Some(&earlier) = merged.get(&f)
                    && earlier != item
                {
                    conflict = true;
                    has_error = true;
                    let frame_desc = self.v.thing(self.v.frames[f]).label.as_ref().map_or_else(
                        || "the same frame".to_string(),
                        |label| format!("frame `{label}`"),
                    );
                    self.fail(
                        range,
                        format!(
                            "this `align_axes` names {} of {frame_desc}, where an earlier \
                             `align_axes` names {}: one frame can't stand level at two different \
                             rows",
                            self.name(item),
                            self.name(earlier),
                        ),
                    );
                } else {
                    merged.insert(f, item);
                }
            }
            groups = apart;
            if !conflict {
                groups.push((merged, first_range));
            }
        }
        if has_error {
            return;
        }
        groups.sort_by_key(|(_, range)| (range.start, range.end));
        if groups.len() > 1 {
            for (_, range) in groups.iter().skip(1) {
                self.fail(
                    *range,
                    "this `align_axes` aligns frames apart from an earlier `align_axes`: frames \
                     aligned by `align_axes` must form one connected group (or connect through a \
                     shared frame)",
                );
            }
            return;
        }
        if let Some((group, range)) = groups.first()
            && group.len() == self.v.frames.len()
            && self.v.align.is_some()
        {
            self.fail(
                *range,
                "this `align_axes` already aligns every frame of the layout, so \
                 `layout(align = ...)` has no uncovered frame to align: drop `align` from \
                 `layout(...)`",
            );
        }
    }

    /// A statement naming passive rows draws one box from its first named
    /// passive row to its last. Where another statement's passive row stands
    /// between them in one frame's stack, refuse at the statement before
    /// anything is drawn. Mixed block+passive spans and blocks-only bridges
    /// are left to `finish`'s geometric check.
    fn exclude_fill_spans(&mut self) {
        let is_passive = |row: Id| {
            matches!(
                self.v.thing(row).def,
                Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_)
            )
        };
        let mut fills: Vec<(&str, Span, &[Id], usize)> = Vec::new();
        let mut passive_owner: BTreeMap<Id, usize> = BTreeMap::new();
        for s in &self.v.statements {
            let StatementKind::ExcludeFill { rows } = &s.kind else {
                continue;
            };
            let idx = fills.len();
            let mut passive_count = 0usize;
            for &r in rows {
                if is_passive(r) {
                    passive_count += 1;
                    passive_owner.entry(r).or_insert(idx);
                }
            }
            fills.push((s.text.as_str(), s.range, rows.as_slice(), passive_count));
        }
        for (idx, &(text, range, rows, passive_count)) in fills.iter().enumerate() {
            if passive_count < 2 {
                continue;
            }
            for &frame in &self.v.frames {
                let stack = &self.v.frame(frame).rows;
                let positions: Vec<usize> = stack
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| rows.contains(r) && is_passive(**r))
                    .map(|(k, _)| k)
                    .collect();
                let (Some(&first), Some(&last)) = (positions.first(), positions.last()) else {
                    continue;
                };
                if first + 1 >= last {
                    continue;
                }
                for mid in (first + 1)..last {
                    let mid_row = stack[mid];
                    if rows.contains(&mid_row) {
                        continue;
                    }
                    if let Some(&other_idx) = passive_owner.get(&mid_row)
                        && other_idx != idx
                    {
                        let other_text = fills[other_idx].0;
                        self.fail(
                            range,
                            format!(
                                "{text} spans {}, which {other_text} names: a statement with a \
                                 passive row draws one box from {} to {}, which would cover {}'s \
                                 exclusion",
                                self.name(mid_row),
                                self.name(stack[first]),
                                self.name(stack[last]),
                                self.name(mid_row),
                            ),
                        );
                    }
                }
            }
        }
    }

    /// Whether `net` has metal from m2 up in the diagram. Its layers
    /// settle it: a landing on a cell's pins may add only layers below its
    /// route's, which has m2 up where they have ([`Index::pinned`]).
    fn routed(&self, net: &str) -> bool {
        let routed: BTreeSet<&str> = self
            .facts
            .pdk
            .metals
            .iter()
            .skip(1)
            .map(String::as_str)
            .collect();
        self.ix
            .layers
            .get(net)
            .is_some_and(|l| l.iter().any(|x| routed.contains(x.as_str())))
    }

    /// The joins of single cuts' nets that write a `cuts`, and their gate
    /// joins that write a `head_cuts`, whose heads hold one cut already.
    fn cuts_of_single(&mut self, single: &BTreeMap<&str, Span>) {
        let mut found = Vec::new();
        for thing in &self.v.things {
            if let Def::Via(via) = &thing.def
                && via.cuts.is_some()
            {
                let net = &self.v.column(via.column).net;
                if single.contains_key(net.as_str()) {
                    found.push((thing.range, net.clone()));
                }
            }
        }
        let mut sets = Vec::new();
        for thing in &self.v.things {
            if let Def::Wire(wire) = &thing.def {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        Join::Contacts(c) if c.cuts.is_some() => {
                            sets.push((c.range, c.net.clone()))
                        }
                        Join::Gate(g) if g.cuts.is_some() => sets.push((g.range, g.net.clone())),
                        _ => {}
                    }
                }
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                match join {
                    StrapJoin::Contacts(c) if c.cuts.is_some() => {
                        sets.push((c.range, c.net.clone()))
                    }
                    StrapJoin::Gate(g) if g.cuts.is_some() => sets.push((g.range, g.net.clone())),
                    StrapJoin::Rail(landing) if landing.cuts.is_some() => {
                        sets.push((landing.range, strap.net.clone()))
                    }
                    _ => {}
                }
            }
        }
        // Every gate join that states its heads' cuts: a wire's, a rail's
        // and a strap's.
        let mut heads = Vec::new();
        for thing in &self.v.things {
            match &thing.def {
                Def::Wire(wire) => {
                    for join in wire.joins.iter().flat_map(Item::joins) {
                        if let Join::Gate(g) = join
                            && g.head_cuts.is_some()
                        {
                            heads.push((g.range, g.net.clone()));
                        }
                    }
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        if let RailJoin::Gate(g) = join
                            && g.head_cuts.is_some()
                        {
                            heads.push((g.range, g.net.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                if let StrapJoin::Gate(g) = join
                    && g.head_cuts.is_some()
                {
                    heads.push((g.range, g.net.clone()));
                }
            }
        }
        for (range, net) in heads {
            if single.contains_key(net.as_str()) {
                self.fail(
                    range,
                    format!(
                        "{net:?} keeps single cuts by `single_cuts`, its heads among them, so its \
                         gate joins state no `head_cuts`"
                    ),
                );
            }
        }
        for (range, net) in found {
            self.fail(
                range,
                format!("{net:?} keeps single cuts by `single_cuts`, so its joins state no `cuts`"),
            );
        }
        for (range, net) in sets {
            if single.contains_key(net.as_str()) {
                self.fail(
                    range,
                    format!(
                        "{net:?} keeps single cuts by `single_cuts`, so its joins state no `cuts`"
                    ),
                );
            }
        }
    }

    /// `same_metal`'s, of `coverage`, or `allow_unrelated_conductors`'
    /// devices, where `coverage` is None: none twice, MOSFETs for
    /// `same_metal`, and exactly the members of one matched group that asks
    /// for what the statement serves, but a subcell's `same_metal` at
    /// coverage "none", which may name part of one, whose other members
    /// other diagrams draw, as the call tree checks, with the block's own
    /// statement of it whole (`parts::unrowed_same_metal`); of a placed
    /// block's group, named by its members' paths, [`Checker::placed_group`].
    fn group(&mut self, devices: &[String], range: Span, coverage: Option<Coverage>) {
        let same_metal = coverage.is_some();
        if devices.iter().any(|d| d.contains('/')) {
            self.placed_group(devices, range, same_metal);
            return;
        }
        let mut seen = BTreeSet::new();
        for device in devices {
            if !seen.insert(device) {
                self.fail(range, format!("{device:?} is named twice"));
            }
            if same_metal
                && let Some(d) = self.facts.devices.get(device)
                && d.kind != DeviceKind::Mosfet
            {
                self.fail(
                    range,
                    format!(
                        "{device:?} is {}, where `same_metal` names MOSFETs",
                        d.kind.what()
                    ),
                );
            }
        }
        let mut members: Vec<String> = seen.into_iter().cloned().collect();
        members.sort();
        let asking: Vec<&crate::facts::MatchGroup> = self
            .facts
            .groups
            .iter()
            .filter(|g| {
                if same_metal {
                    g.equal_metal_coverage
                } else {
                    g.no_unrelated_conductors
                }
            })
            .collect();
        // Which group a `same_metal` means, by the one resolution that
        // `Layout.state`, the lowering and the call tree's checks make
        // (`cuts::same_metal_group`): a group whole, or a subcell's part of
        // one at "none", which the call tree holds (`parts`).
        let meant = coverage.map(|coverage| {
            let groups: Vec<cuts::MatchedGroup> = (self.facts.groups.iter())
                .map(|g| cuts::MatchedGroup {
                    members: g.members.iter().map(String::as_str).collect(),
                    same_metal: g.equal_metal_coverage,
                })
                .collect();
            let set: BTreeSet<&str> = members.iter().map(String::as_str).collect();
            let none = coverage == Coverage::None;
            match cuts::same_metal_group(&set, &groups, self.facts.cut, none) {
                cuts::Meant::Whole | cuts::Meant::Part(_) => Ok(()),
                cuts::Meant::PartEqual(group) => {
                    Err(Some(circuit_references::group(group.iter().copied())))
                }
                _ => Err(None),
            }
        });
        match meant {
            Some(Ok(())) => return,
            Some(Err(Some(group))) => {
                let named = match members.as_slice() {
                    [one] => format!("the device {one} is"),
                    _ => format!("the devices {} are", members.join(", ")),
                };
                self.fail(
                    range,
                    format!(
                        "{named} part of the matched group {group}, which a subcell states at \
                         coverage \"none\" alone: the members' shares compared across separate \
                         solves can't be held by either solve, so the block's own layout states \
                         the group's equal coverage whole"
                    ),
                );
                return;
            }
            _ => {}
        }
        if same_metal || !asking.iter().any(|g| g.members == members) {
            let (what, property) = if same_metal {
                ("the same metal", "EqualMetalCoverage")
            } else {
                ("no unrelated conductors", "NoUnrelatedConductors")
            };
            let groups: Vec<String> = (asking.iter())
                .map(|g| circuit_references::group(&g.members))
                .collect();
            self.fail(
                range,
                format!(
                    "the devices {} aren't exactly the members of one matched group of the \
                     schematic's that asks for {what} ({property}); those that do: {}",
                    members.join(", "),
                    if groups.is_empty() {
                        "none".to_string()
                    } else {
                        groups.join(", ")
                    }
                ),
            );
        }
    }

    /// `same_metal`'s or `allow_unrelated_conductors`' devices where they
    /// name a placed block's group by its members' paths ("XC/M1"): each a
    /// path, as a statement names one group, the block's own or a placed
    /// block's; none twice; exactly the members of one group of a block that
    /// the schematic places, at any depth, that asks for what the statement
    /// serves, of those that a parent's lowering holds ([`Facts::placed`]);
    /// and MOSFETs for `same_metal`. Which diagram places the block is the
    /// call tree's to check (`parts::unplaced_paths`).
    fn placed_group(&mut self, devices: &[String], range: Span, same_metal: bool) {
        let own: Vec<&str> = (devices.iter())
            .filter(|d| !d.contains('/'))
            .map(String::as_str)
            .collect();
        if !own.is_empty() {
            self.fail(
                range,
                format!(
                    "{} {} the block's own beside a placed block's devices named by their paths: \
                     a statement names one matched group, of the block's own devices or of a \
                     block that it places, by all its members' paths",
                    own.iter()
                        .map(|d| format!("{d:?}"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    if own.len() == 1 { "is" } else { "are" },
                ),
            );
            return;
        }
        let mut seen = BTreeSet::new();
        for device in devices {
            if !seen.insert(device.as_str()) {
                self.fail(range, format!("{device:?} is named twice"));
            }
        }
        let asking: Vec<&crate::facts::PlacedGroup> = (self.facts.placed.iter())
            .filter(|g| {
                if same_metal {
                    g.equal_metal_coverage
                } else {
                    g.no_unrelated_conductors
                }
            })
            .collect();
        let found = asking.iter().find(|g| {
            g.members
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == seen
        });
        let Some(group) = found else {
            let (what, property) = if same_metal {
                ("the same metal", "EqualMetalCoverage")
            } else {
                ("no unrelated conductors", "NoUnrelatedConductors")
            };
            let groups: Vec<&str> = asking.iter().map(|g| g.group.as_str()).collect();
            self.fail(
                range,
                format!(
                    "the devices {} aren't exactly the members of one matched group of a block \
                     that the schematic places that asks for {what} ({property}); those that do: \
                     {}",
                    seen.iter().copied().collect::<Vec<_>>().join(", "),
                    if groups.is_empty() {
                        "none".to_string()
                    } else {
                        groups.join(", ")
                    }
                ),
            );
            return;
        };
        if same_metal {
            for device in devices {
                if !group.mosfets.contains(device) {
                    self.fail(
                        range,
                        format!(
                            "{device:?} is no MOSFET of its block, where `same_metal` names MOSFETs"
                        ),
                    );
                }
            }
        }
    }

    fn clear(&mut self, first: Id, last: Id, range: Span) {
        let (Some((ff, fa)), Some((lf, la))) = (self.ix.height(first), self.ix.height(last)) else {
            return;
        };
        if ff != lf {
            self.fail(range, "a `clear`'s bands are of one frame");
            return;
        }
        if fa > la {
            self.fail(range, "a `clear`'s last band stands above its first");
            return;
        }
        // From the first band's own tracks above to the last's below.
        let lines = &self.ix.lines[ff];
        let mut top = fa;
        while top > 0
            && matches!(&self.v.thing(lines[top - 1]).def, Def::Track(t) if t.row == Some((first, Side::Up)))
        {
            top -= 1;
        }
        let mut bottom = la;
        while bottom + 1 < lines.len()
            && matches!(&self.v.thing(lines[bottom + 1]).def, Def::Track(t) if t.row == Some((last, Side::Down)))
        {
            bottom += 1;
        }
        let range_lines: Vec<Id> = lines[top..=bottom].to_vec();
        let mut allowed: BTreeSet<String> = BTreeSet::new();
        let mut rows = Vec::new();
        for &line in &range_lines {
            match &self.v.thing(line).def {
                Def::Row(row) => {
                    rows.push(line);
                    for device in row.pattern.devices() {
                        if let Some(d) = self.facts.devices.get(device) {
                            allowed.extend(d.nets().into_iter().map(String::from));
                        }
                    }
                }
                Def::Rail(rail) => {
                    allowed.insert(rail.net.clone());
                }
                Def::Resistors(_)
                | Def::Capacitors(_)
                | Def::CapacitorUnits(_)
                | Def::Diodes(_) => {
                    self.fail(
                        range,
                        format!(
                            "{} is a passive row, which a `clear` keeps none of",
                            self.name(line)
                        ),
                    );
                }
                Def::Cells(_) => {
                    self.fail(
                        range,
                        format!(
                            "{} is a row of cells, which a `clear` keeps none of",
                            self.name(line)
                        ),
                    );
                }
                _ => {}
            }
        }
        if rows.is_empty() {
            self.fail(
                range,
                "a `clear` keeps a row of transistors clear, and names none",
            );
            return;
        }
        // `clear` is a safety check ([`order`]): the lowering holds no
        // `clear`, so where a column's `unordered` involves a place that it
        // compares, a column, wire or strap is accepted against a cleared
        // row only where the bound relations prove it disjoint from the
        // row, wholly left of its left end or wholly right of its right end,
        // every link of the proof a bound relation. So too every column and
        // wire, involved or not: the list's place of a column or a set, or
        // of a free end's image column, proves nothing of where it stands
        // unless `columns` binds it, nor does a free end's side prove its
        // joins'. A strap side by side that nothing involves is read by the
        // list, refused where it stands within the row for certain: none of
        // another net stands on the cleared lines, each of whose rows and
        // rails names its nets as allowed, a strap standing on its own net's.
        // A strap one above the other crosses every line between its bands,
        // and takes the bound order's proof against each cleared row there.
        // What stands within a row for certain is judged by the bound
        // relations alone.
        let ends: Vec<(Place, Place)> = rows
            .iter()
            .filter_map(|&r| self.ix.ends_places(r))
            .collect();
        let o = &self.ix.order;
        // What stands within a row for certain, by the bound relations alone,
        // as the list's place of what `columns` binds to nothing proves
        // nothing of where it stands: such a thing is refused as unproven,
        // not as within.
        let bound = o.bound_only();
        let b = &bound;
        // Where a wire or a strap certainly runs over a row's ends, or one
        // of its sets stands wholly within them. Strictly within: a set's
        // place equals a row's end only where one `left_end` or `right_end`
        // names both bands, which doesn't order their ends ("Row ends"), so
        // the set's band may be the wider.
        let within_row = |extent: &Extent, l: Place, r: Place| {
            (extent.runs(b) && extent.starts_left_of(b, r) && extent.ends_right_of(b, l))
                || extent.sets.iter().any(|set| order::inside(b, set, l, r))
        };
        let stands_within = |extent: &Extent| ends.iter().any(|&(l, r)| within_row(extent, l, r));
        // The rows that a wire or a strap is to be proven clear of, as an
        // involved place takes part, and isn't.
        let unproven_rows = |extent: &Extent| -> Vec<Id> {
            ends.iter()
                .filter(|&&(l, r)| {
                    o.any_involved(extent.places().chain([l, r]))
                        && !order::proven_disjoint(o, extent, l, r)
                })
                .filter_map(|&(l, _)| band_of(l))
                .collect()
        };
        // Columns over the lines. A column of another net that is unordered
        // against one of the rows may stand over it, which no written order
        // keeps it from: the lowering holds no `clear`, whose rows the
        // written orders keep other nets out of (stick_format.md, "Each
        // variant checks", "Clears").
        for (&column, &x) in &self.ix.column {
            if x.0 != ff {
                continue;
            }
            let c = self.v.column(column);
            let net = &c.net;
            if allowed.contains(net) {
                continue;
            }
            if let Some(&row) = rows.iter().find(|r| c.unordered.contains(r)) {
                self.fail(
                    self.v.thing(column).range,
                    format!(
                        "{} on {net:?} is unordered against {}, which a `clear` keeps clear of \
                         other nets, so nothing keeps it off the row: write its side of the row",
                        self.name(column),
                        self.name(row)
                    ),
                );
                continue;
            }
            let crosses = self.ix.reaches_interval(column, &range_lines);
            let Some(at) = self.ix.column_place(column) else {
                continue;
            };
            if !crosses {
                continue;
            }
            // Outside each row: left of its left end or right of its right
            // end, proven by the bound relations, as the list's place of a
            // column that `columns` doesn't bind against the row proves
            // nothing of where it stands.
            let unproven: Vec<(Place, Place)> = ends
                .iter()
                .copied()
                .filter(|&(l, r)| !(o.forced(at, l) || o.forced(r, at)))
                .collect();
            if unproven.is_empty() {
                continue;
            }
            let certain = unproven
                .iter()
                .any(|&(l, r)| o.forced(l, at) && o.forced(at, r));
            let message = if certain {
                format!(
                    "{} on {net:?} stands within the rows' ends over the bands that a `clear` \
                     keeps clear of other nets",
                    self.name(column)
                )
            } else {
                let bands: Vec<Id> = unproven.iter().filter_map(|(l, _)| band_of(*l)).collect();
                let released = self.released_words(&[column], &bands);
                if released.is_empty() {
                    format!(
                        "{} on {net:?} isn't proven outside the ends of {}, which a `clear` keeps \
                         clear of other nets, and which the lowering doesn't hold: `columns` \
                         binds a column against a row only where it reaches the row's height, so \
                         its place in the list proves nothing of where it stands; run the column \
                         across the row, so that `columns` orders it against the row's ends",
                        self.name(column),
                        self.names(&bands)
                    )
                } else {
                    format!(
                        "{} on {net:?} isn't proven outside the ends of {}, which a `clear` keeps \
                     clear of other nets, and which the lowering doesn't hold: {}, so the \
                     written order relates them only through what `columns` binds; run the \
                     column across the row, so that `columns` orders it against the row's \
                     ends, or write its side of the row and don't free it there",
                        self.name(column),
                        self.names(&bands),
                        released
                    )
                }
            };
            self.fail(self.v.thing(column).range, message);
        }
        // Wires and straps on the lines.
        for &line in &range_lines {
            let Def::Track(track) = &self.v.thing(line).def else {
                continue;
            };
            for &wire_id in &track.wires {
                let wire = self.v.wire(wire_id);
                if allowed.contains(&wire.net) {
                    continue;
                }
                let extent = self.ix.wire_extent(wire, ff);
                if stands_within(&extent) {
                    self.fail(
                        self.v.thing(wire_id).range,
                        format!(
                            "this wire on {:?} runs within the rows' ends over the bands that a \
                             `clear` keeps clear of other nets",
                            wire.net
                        ),
                    );
                } else if let Some(message) = self.unproven_wire(wire_id, &extent, &ends, &rows) {
                    self.fail(self.v.thing(wire_id).range, message);
                }
            }
        }
        for strap in all_straps(self.v) {
            if allowed.contains(&strap.net) {
                continue;
            }
            if Index::vertical(strap) {
                // One above the other: across every line between its bands,
                // which a cleared row among them doesn't keep it off.
                let places: Vec<(usize, usize)> = strap
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .filter_map(|j| match j {
                        StrapJoin::Contacts(c) => self.ix.height(c.of.band),
                        StrapJoin::Gate(g) => self.ix.height(g.of.band),
                        _ => None,
                    })
                    .collect();
                let (Some(lo), Some(hi)) = (
                    places.iter().map(|p| p.1).min(),
                    places.iter().map(|p| p.1).max(),
                ) else {
                    continue;
                };
                if places.iter().any(|p| p.0 != ff) || hi < top || lo > bottom {
                    continue;
                }
                let extent = self.strap_extent(strap);
                let unproven: Vec<Id> = ends
                    .iter()
                    .filter(|&&(l, r)| !order::proven_disjoint(o, &extent, l, r))
                    .filter_map(|&(l, _)| band_of(l))
                    .collect();
                if !unproven.is_empty() {
                    self.fail(
                        strap.range,
                        format!(
                            "this strap on {:?} joins its contacts one above the other across \
                             the lines of {}, which a `clear` keeps clear of other nets and the \
                             lowering doesn't hold, and the bound relations don't prove it clear \
                             of their ends: stand its contacts' rows wholly beside the cleared \
                             rows, by a column that `columns` binds between them, or route it \
                             beside them",
                            strap.net,
                            self.names(&unproven)
                        ),
                    );
                }
                continue;
            }
            // Side by side across frames: at the height of its lines in the
            // other frames, which nothing relates to this frame's lines, so
            // one that passes the cleared frame, joining no line of it, may
            // run over the cleared rows; one that joins a line of it stands
            // at that line's height, outside the cleared lines, as a line
            // among them would be of an allowed net.
            let frames: Vec<(usize, Option<Id>)> = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .filter_map(|j| match j {
                    StrapJoin::Rail(Landing { rail, .. }) => {
                        self.ix.height(*rail).map(|(f, _)| (f, Some(*rail)))
                    }
                    StrapJoin::Contacts(c) => {
                        self.ix.height(c.of.band).map(|(f, _)| (f, Some(c.of.band)))
                    }
                    StrapJoin::Gate(g) => {
                        self.ix.height(g.of.band).map(|(f, _)| (f, Some(g.of.band)))
                    }
                    StrapJoin::Via(via) => {
                        let column = self.v.via(*via).column;
                        self.ix.column.get(&column).map(|x| (x.0, None))
                    }
                })
                .collect();
            let (Some(lo), Some(hi)) = (
                frames.iter().map(|f| f.0).min(),
                frames.iter().map(|f| f.0).max(),
            ) else {
                continue;
            };
            if lo != hi && lo <= ff && ff <= hi {
                let joins_here = frames.iter().any(|&(f, line)| f == ff && line.is_some());
                // Or where the bound order proves its whole run beside each
                // cleared row, as a column bound beside the row and a rail of
                // the next frame put it, whatever its height.
                let extent = self.strap_extent(strap);
                let beside = ends
                    .iter()
                    .all(|&(l, r)| order::proven_disjoint(o, &extent, l, r));
                if !joins_here && !beside {
                    self.fail(
                        strap.range,
                        format!(
                            "this strap on {:?} runs side by side from frame to frame past the \
                             frame of {}, which a `clear` keeps clear of other nets and the \
                             lowering doesn't hold, at the height of its lines in the other \
                             frames, which nothing relates to that frame's lines, and the bound \
                             relations don't stand it wholly beside them: join it to a line of \
                             that frame outside the cleared rows, whose height it then takes, or \
                             bound its joins on one side of the rows",
                            strap.net,
                            self.names(&rows)
                        ),
                    );
                }
                continue;
            }
            let Some(line) = self.ix.strap_line(strap) else {
                continue;
            };
            if !range_lines.contains(&line) {
                continue;
            }
            let extent = self.strap_extent(strap);
            if stands_within(&extent) {
                self.fail(
                    strap.range,
                    format!(
                        "this strap on {:?} runs within the rows' ends over the bands that a \
                         `clear` keeps clear of other nets",
                        strap.net
                    ),
                );
            } else if !unproven_rows(&extent).is_empty() {
                let (columns, bands) = route_things(
                    strap.joins.iter().flat_map(Item::joins).map(|j| match j {
                        StrapJoin::Via(via) => Ok(self.v.via(*via).column),
                        StrapJoin::Rail(Landing { rail, .. }) => Err(*rail),
                        StrapJoin::Contacts(c) => Err(c.of.band),
                        StrapJoin::Gate(g) => Err(g.of.band),
                    }),
                    &rows,
                );
                self.fail(
                    strap.range,
                    self.unproven_route("strap", &strap.net, &columns, &bands),
                );
            }
        }
    }

    /// Where the written order puts a strap side by side, as
    /// [`Index::wire_extent`] a wire: its columns, its contacts and gate
    /// straps, and its landing on a rail's end, the right end of a rail
    /// written first and the left of one written last.
    fn strap_extent(&self, strap: &Strap) -> Extent {
        let count = strap.joins.len();
        let items: Vec<Vec<Spot>> = strap
            .joins
            .iter()
            .enumerate()
            .map(|(i, item)| {
                item.joins()
                    .iter()
                    .filter_map(|join| {
                        let (band, rail) = match join {
                            StrapJoin::Via(via) => {
                                return self.ix.column_place(self.v.via(*via).column).map(Spot::At);
                            }
                            StrapJoin::Rail(Landing { rail, .. }) => (*rail, true),
                            StrapJoin::Contacts(c) => (c.of.band, false),
                            StrapJoin::Gate(g) => (g.of.band, false),
                        };
                        let (l, r) = self.ix.ends_places(band)?;
                        Some(match (rail, i) {
                            (true, 0) => Spot::At(r),
                            (true, i) if i + 1 == count => Spot::At(l),
                            _ => Spot::Within(l, r),
                        })
                    })
                    .collect()
            })
            .collect();
        Extent::of(&items)
    }

    /// Checks a `meet(a, b)` (stick_format.md, "Rows of cells"): two sets
    /// of rows of cells, each of which exists, of one net, `b` no whole row
    /// with an axis, in a layout of one frame, the rows neighbours in its `rows` with nothing
    /// between, `a`'s above `b`'s, and their gap pinned at 0 by an
    /// `exact_gap(a_row, b_row, 0)`. Whether the two sets' pins can stand at one place across and
    /// touch is the rows' placement's, which knows the cells. Whether it
    /// passes, so that its sets count as met.
    fn meet(&mut self, a: &ContactSet, b: &ContactSet, range: Span) -> bool {
        let mut cells = true;
        for set in [a, b] {
            let def = &self.v.thing(set.of.band).def;
            if !matches!(def, Def::Cells(_)) {
                self.fail(
                    set.range,
                    format!(
                        "{} is a {} and no row of cells: `meet` joins the pins of rows of cells \
                         by touching",
                        self.name(set.of.band),
                        def.word()
                    ),
                );
                cells = false;
            }
        }
        if !cells {
            return false;
        }
        let before = self.diagnostics.len();
        self.contact_set(a);
        self.contact_set(b);
        // The rows' placement moves a mirrored row's half with its image,
        // so a whole row with an axis can't be moved under `a`'s pins.
        if let Def::Cells(cells) = &self.v.thing(b.of.band).def
            && b.of.half.is_none()
            && cells.pattern.right.is_some()
        {
            let label = self.label(b.of.band);
            self.fail(
                b.range,
                format!(
                    "`meet`'s `b` is a whole row with an axis, {}: the rows' placement moves a \
                     half of a mirrored row with its image, so name a half, `left({label})` or \
                     `right({label})`",
                    self.name(b.of.band)
                ),
            );
        }
        if a.net != b.net {
            self.fail(
                range,
                format!(
                    "this `meet` joins pins of {:?} to pins of {:?}: two sets that touch are of \
                     one net",
                    a.net, b.net
                ),
            );
        }
        let place = |band: Id| {
            self.v.frames.iter().enumerate().find_map(|(f, &frame)| {
                let rows = &self.v.frame(frame).rows;
                rows.iter().position(|&r| r == band).map(|k| (f, k))
            })
        };
        let (upper, lower) = (a.of.band, b.of.band);
        match (place(upper), place(lower)) {
            (Some((f, x)), Some((g, y))) if f == g && x + 1 == y => {
                let pinned = self.v.statements.iter().any(|s| {
                    matches!(s.kind, StatementKind::ExactGap { a: x, b: y, length: 0 }
                        if (x, y) == (upper, lower) || (y, x) == (upper, lower))
                });
                if !pinned {
                    let (u, l) = (self.label(upper), self.label(lower));
                    self.fail(
                        range,
                        format!(
                            "this `meet`'s rows, {} and {}, abut, which a diagram writes out: \
                             write `exact_gap({u}, {l}, 0)`, as the rows' placement places a meet \
                             only where that gap is pinned at 0; or, where the pins aren't to \
                             touch, write `line_up`, which asks no gap",
                            self.name(upper),
                            self.name(lower)
                        ),
                    );
                }
            }
            (Some((f, x)), Some((g, y))) if f == g && y + 1 == x => self.fail(
                range,
                format!(
                    "{} stands below {}: `meet`'s `a` is the row above, so write {}'s set first",
                    self.name(upper),
                    self.name(lower),
                    self.name(lower)
                ),
            ),
            // Frames side by side stand as far apart as the rules between
            // their shapes ask, so that no two rows of two frames meet.
            (Some((f, _)), Some((g, _))) if f != g => self.fail(
                range,
                format!(
                    "{} and {} stand in two frames, and a `meet` joins two rows of one frame: \
                     frames side by side stand as far apart as the rules between their shapes \
                     ask, their cells' among them, so join the two by the routing, or draw \
                     both rows in one frame",
                    self.name(upper),
                    self.name(lower)
                ),
            ),
            _ => self.fail(
                range,
                format!(
                    "{} and {} don't abut: `meet`'s rows are next to each other in one frame's \
                     `rows`, with no track or band between, their own tracks aside; to stand \
                     pins that don't touch one under the other, write `line_up`, which takes \
                     any two rows of a frame",
                    self.name(upper),
                    self.name(lower)
                ),
            ),
        }
        self.diagnostics.len() == before
    }

    /// Checks a `line_up(a, b)` (stick_format.md, "Rows of cells"): two
    /// sets of rows of cells, each of which exists, of one net, `b` no
    /// whole row with an axis, of two rows of one frame. Unlike a meet's,
    /// its rows may stand in either order, with rows between, their gap
    /// unpinned, and a set may stand in several statements. Where the
    /// sets' middles stand, and whether the moves of the statements that
    /// move one row agree, is the rows' placement's, which knows the cells.
    fn line_up(&mut self, a: &ContactSet, b: &ContactSet, range: Span) {
        let mut cells = true;
        for set in [a, b] {
            let def = &self.v.thing(set.of.band).def;
            if !matches!(def, Def::Cells(_)) {
                self.fail(
                    set.range,
                    format!(
                        "{} is a {} and no row of cells: `line_up` places a row of cells across \
                         by its cells' pins, so name rows of cells",
                        self.name(set.of.band),
                        def.word()
                    ),
                );
                cells = false;
            }
        }
        if !cells {
            return;
        }
        self.contact_set(a);
        self.contact_set(b);
        // The rows' placement moves a mirrored row's half with its image,
        // so a whole row with an axis can't move off the axis.
        if let Def::Cells(cells) = &self.v.thing(b.of.band).def
            && b.of.half.is_none()
            && cells.pattern.right.is_some()
        {
            let label = self.label(b.of.band);
            self.fail(
                b.range,
                format!(
                    "`line_up`'s `b` is a whole row with an axis, {}: the rows' placement moves a \
                     half of a mirrored row with its image, so name a half, `left({label})` or \
                     `right({label})`",
                    self.name(b.of.band)
                ),
            );
        }
        if a.net != b.net {
            self.fail(
                range,
                format!(
                    "this `line_up` lines up pins of {:?} with pins of {:?}: a line-up lines up \
                     the pins of one net, which a wire of the net joins, so name one net in both \
                     sets",
                    a.net, b.net
                ),
            );
        }
        let (stands, moves) = (a.of.band, b.of.band);
        if stands == moves {
            self.fail(
                range,
                format!(
                    "this `line_up` lines up {} with itself: a line-up moves its `b`'s row to its \
                     `a`'s, so name two rows",
                    self.name(stands)
                ),
            );
            return;
        }
        let frame = |band: Id| {
            self.v
                .frames
                .iter()
                .position(|&frame| self.v.frame(frame).rows.contains(&band))
        };
        // Frames side by side stand at their gaps and alignment, so no
        // statement of rows places one frame's row by another's.
        if let (Some(f), Some(g)) = (frame(stands), frame(moves))
            && f != g
        {
            self.fail(
                range,
                format!(
                    "{} and {} stand in two frames, and a `line_up` places a row by another row \
                     of its frame: frames side by side stand at their gaps and alignment, so \
                     draw both rows in one frame",
                    self.name(stands),
                    self.name(moves)
                ),
            );
        }
    }

    /// A `mirror_y`'s `axis`, `row`, of `symmetry`, a statement of frame
    /// `f`: the row of cells whose subcell is its own image top to bottom,
    /// whose own axis height, which its cell records, the statement relies
    /// on for its frame's fill (stick_format.md, "Symmetry"). Refused where
    /// the statement has `within`, which asks nothing of the fill; in the
    /// block's own layout of one frame, whose fill is mirrored about its box's
    /// middle row and reads no source; where the row stands in another frame,
    /// places instances rather than a subcell, or turns its subcell a quarter,
    /// which lays the subcell's axis across; and where the statement's lines
    /// don't make the row its own image, the middle band of an odd number,
    /// as the frame's axis then stands elsewhere than the subcell's.
    fn axis_cells(&mut self, f: usize, symmetry: &Symmetry, row: Id) {
        let name = self.name(row);
        let says = "`axis` names a row of cells, alone in it a subcell whose diagram is its own \
                    image top to bottom, whose own axis height its frame's fill is mirrored about";
        if symmetry.within.is_some() {
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y` has `within`, which asks nothing of its frame's fill, and \
                     `axis`, {name}, which gives the height that its frame's fill is mirrored \
                     about: drop one"
                ),
            );
            return;
        }
        if self.v.frames.len() < 2 && self.v.part.is_none() {
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y`'s `axis`, {name}, gives no height here: a layout of one \
                     frame mirrors its fill about its drawn box's middle row, which reads no \
                     source; {says}, in a frame among several or in a subcell's own layout"
                ),
            );
            return;
        }
        if self.ix.height(row).is_some_and(|(rf, _)| rf != f) {
            self.fail(
                symmetry.range,
                format!(
                    "{name} is a row of another frame than this statement's, which speaks of its \
                     own"
                ),
            );
            return;
        }
        let Def::Cells(cells) = &self.v.thing(row).def else {
            return;
        };
        let Some(subcell) = &cells.subcell else {
            self.fail(
                symmetry.range,
                format!("{name} places the schematic's instances, not a subcell: {says}"),
            );
            return;
        };
        if let Some((_, turn)) = cells.turned.iter().find(|(_, t)| t.rem_euclid(180) == 90) {
            self.fail(
                symmetry.range,
                format!(
                    "{name} turns its subcell `{subcell}` by {turn}, which lays the subcell's own \
                     axis across, where no height can stand on it: turn it 180, or not at all, \
                     or establish the frame's axis height otherwise"
                ),
            );
            return;
        }
        if !symmetry
            .judged
            .lines
            .iter()
            .any(|&(a, b)| a == row && b == row)
        {
            let partner = symmetry.judged.lines.iter().find_map(|&(a, b)| {
                if a == row {
                    Some(b)
                } else if b == row {
                    Some(a)
                } else {
                    None
                }
            });
            let why = match partner {
                Some(other) => format!("its lines pair {name} with {}", self.name(other)),
                None => format!("its lines don't take {name}"),
            };
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y` relies on {name}'s subcell's own axis height, but {why}: \
                     the subcell's axis stands on the frame's where the statement makes its row \
                     its own image, the middle band of an odd number of its lines"
                ),
            );
            return;
        }
        if let Some(callee) = self.v.callees.iter().find(|c| c.name == *subcell)
            && !callee.top_to_bottom
        {
            self.fail(
                symmetry.range,
                format!(
                    "{name} places the subcell `{subcell}`, whose own layout has no whole-frame \
                     `mirror_y` (without `within`) on one frame, so its drawing records no axis \
                     height: add a whole-frame `mirror_y` (such as `mirror_y(axis = ...)` when \
                     wrapping a subcell) in `{subcell}`, or establish the frame's axis height \
                     otherwise"
                ),
            );
        }
    }

    fn gap(&mut self, a: Id, b: Id, range: Span) {
        let frames = &self.v.frames;
        let fa = frames.iter().position(|&f| f == a);
        let fb = frames.iter().position(|&f| f == b);
        let neighbours = match (fa, fb) {
            (Some(x), Some(y)) => x.abs_diff(y) == 1,
            (None, None) => self.ix.bands.iter().any(|bands| {
                let x = bands.iter().position(|&id| id == a);
                let y = bands.iter().position(|&id| id == b);
                matches!((x, y), (Some(x), Some(y)) if x.abs_diff(y) == 1)
            }),
            _ => false,
        };
        if !neighbours {
            self.fail(
                range,
                format!(
                    "{} and {} aren't neighbours: a gap is between two bands next to each other in \
                     `rows`, tracks aside, or two frames next to each other",
                    self.name(a),
                    self.name(b)
                ),
            );
        }
    }

    /// `most_gap(a, b, length)` (stick_format.md, "Stating a choice"): two
    /// columns, across x, or two joins, labelled vias, up and down, never a
    /// column and a join, nor one thing twice, at least 0 nm apart, and two
    /// joins never of one column on one line, which stand at one point. Two
    /// joins may be of two frames, as an `above` orders them, whose heights
    /// the lowering's one solve relates; their pads are the lowering's, so a
    /// bound that shapes contest is its to judge. Two columns are of one
    /// frame, and no nearer than two columns can stand where it is plain
    /// that they can't:
    /// of two nets, on one layer, each drawing a vertical run there, as a
    /// column whose height spans two lines or an edge does, and the two runs
    /// overlapping in height, they stand at least the layer's least space
    /// and half of each one's width apart, which the lowering would find no
    /// order to keep, so it would read the bound as unproven. A column that
    /// only lands at one line draws no run, only its via's pads, whose
    /// figures are the lowering's, so the check leaves it to the lowering.
    fn most_gap(&mut self, a: Id, b: Id, length: i64, range: Span) {
        let column = |id: Id| matches!(self.v.thing(id).def, Def::Column(_));
        if a == b {
            let things = if column(a) { "columns" } else { "joins" };
            self.fail(
                range,
                format!(
                    "this `most_gap` names {} twice, where it bounds the distance between two \
                     {things}",
                    self.name(a)
                ),
            );
            return;
        }
        match (column(a), column(b)) {
            (true, true) => {}
            (false, false) => {
                // Two joins of one column on one line, a wire's track, a rail
                // or the line that a strap stands on, are one join there,
                // one point: the expansion's station is the column and the
                // line, as the index lands each via (`Index::landings`).
                let line = |id: Id| {
                    let column = self.v.via(id).column;
                    self.ix
                        .landings
                        .get(&column)
                        .into_iter()
                        .flatten()
                        .find(|(_, landed, _)| *landed == id)
                        .map(|(line, ..)| (column, *line))
                };
                if let (Some((ca, la)), Some((cb, lb))) = (line(a), line(b))
                    && ca == cb
                {
                    if la == lb {
                        self.fail(
                            range,
                            format!(
                                "this `most_gap` names {} and {}, two joins of {} on {}, which \
                                 stand at one point, where the column meets the line: it bounds \
                                 two points, so it names joins on two lines",
                                self.name(a),
                                self.name(b),
                                self.name(ca),
                                self.name(la)
                            ),
                        );
                        return;
                    }
                    if let Some(g) = self.ix.aligned_rail_group(la)
                        && self.ix.aligned_rail_group(lb) == Some(g)
                    {
                        self.fail(
                            range,
                            format!(
                                "this `most_gap` names {} and {}, two joins of {} on {} and {}, \
                                 which {} at one height, so they stand at one point: it bounds \
                                 two points",
                                self.name(a),
                                self.name(b),
                                self.name(ca),
                                self.name(la),
                                self.name(lb),
                                self.ix.aligned_groups[g].by.holds_phrase(),
                            ),
                        );
                        return;
                    }
                }
                if length < 0 {
                    self.fail(
                        range,
                        format!("this `most_gap` is {length} nm: a distance is at least 0 nm"),
                    );
                }
                return;
            }
            (first, _) => {
                let (c, j) = if first { (a, b) } else { (b, a) };
                self.fail(
                    range,
                    format!(
                        "this `most_gap` names a column, {}, and a join, {}: it holds two \
                         columns' centre lines near each other across x, or two joins' points up \
                         and down, so it names two columns or two labelled joins",
                        self.name(c),
                        self.name(j)
                    ),
                );
                return;
            }
        }
        let (Some(&(fa, _)), Some(&(fb, _))) = (self.ix.column.get(&a), self.ix.column.get(&b))
        else {
            return;
        };
        if fa != fb {
            self.fail(
                range,
                format!(
                    "{} and {} are columns of two frames, which a `most_gap` doesn't bound: it \
                     holds two columns of one frame near each other",
                    self.name(a),
                    self.name(b)
                ),
            );
            return;
        }
        if length < 0 {
            self.fail(
                range,
                format!("this `most_gap` is {length} nm: a distance is at least 0 nm"),
            );
            return;
        }
        let (x, y) = (self.v.column(a), self.v.column(b));
        if x.net == y.net || x.layer != y.layer {
            return;
        }
        let layer = x.layer.clone();
        // Each one's proven vertical run, top and bottom in its frame's lines
        // (or their shared foreign frame when both land only there): a height
        // that spans more than one line. Uses `span_in_frame` rather than the
        // synthetic full-frame span so a foreign-only column whose run in
        // another frame may not overlap `b`'s height in `f` is left to the
        // lowering rather than falsely refused.
        let (f, _) = self.ix.column[&a];
        let shared_foreign = match (self.ix.foreign_only_frame(a), self.ix.foreign_only_frame(b)) {
            (Some(Some(fa)), Some(Some(fb))) if fa == fb => Some(fa),
            _ => None,
        };
        let target_frame = shared_foreign.unwrap_or(f);
        let run = |id: Id| {
            self.ix
                .span_in_frame(id, target_frame)
                .filter(|&(t, b)| t < b)
        };
        let (Some((t1, b1)), Some((t2, b2))) = (run(a), run(b)) else {
            return;
        };
        if t1.max(t2) >= b1.min(b2) {
            return;
        }
        let (Some(space), Some(wa), Some(wb)) = (
            self.facts.pdk.min_spaces.get(&layer).copied(),
            column_width(self.v, self.facts, a),
            column_width(self.v, self.facts, b),
        ) else {
            return;
        };
        // Half of each width, the two halves together rounded up, in i128,
        // as a width or a space may pass half of 64 bits.
        let least = i128::from(space) + (i128::from(wa) + i128::from(wb) + 1) / 2;
        if i128::from(length) < least {
            self.fail(
                range,
                format!(
                    "this `most_gap` holds {} and {} at most {length} nm apart, which can't \
                     hold: on {layer}, where both run at one height, columns of {:?} and {:?} \
                     stand at least the layer's least space, {space} nm, and half of each one's \
                     width, {wa} and {wb} nm, apart, {least} nm",
                    self.name(a),
                    self.name(b),
                    x.net,
                    y.net
                ),
            );
        }
    }

    /// `left_of` or `above`: two things, not against what the written order
    /// binds ([`Index::overlap`], [`Index::sharing`]).
    fn ordered(&mut self, kind: &StatementKind, a: Id, b: Id, range: Span) {
        let layers = match kind {
            StatementKind::LeftOf { layers, .. } | StatementKind::Above { layers, .. } => {
                layers.clone()
            }
            _ => None,
        };
        if a == b {
            self.fail(
                range,
                format!("this statement names {} twice", self.name(a)),
            );
            return;
        }
        match kind {
            StatementKind::LeftOf { .. } => {
                let column = |id: Id| match &self.v.thing(id).def {
                    Def::Column(_) => Some(id),
                    Def::Via(via) => Some(via.column),
                    _ => None,
                };
                let (Some(x), Some(y)) = (column(a), column(b)) else {
                    return;
                };
                let (Some(&px), Some(&py)) = (self.ix.column.get(&x), self.ix.column.get(&y))
                else {
                    return;
                };
                if px.0 != py.0 || px < py {
                    return;
                }
                // Check against the same bound relation and run membership
                // that expansion uses, including foreign via endpoints.
                let la = self.ix.orderable_layers_of(a);
                let lb = self.ix.orderable_layers_of(b);
                let stmt_layers: Vec<String> = la
                    .intersection(&lb)
                    .filter(|l| layers.as_ref().is_none_or(|named| named.contains(*l)))
                    .cloned()
                    .collect();
                if stmt_layers.is_empty() {
                    return;
                }
                if x == y {
                    if !self.ix.column_may_split_into_runs(x) {
                        self.fail(
                            range,
                            format!(
                                "{} and {} are joins of the same column {}, which stands at one \
                                 x: this statement contradicts its vertical run",
                                self.name(a),
                                self.name(b),
                                self.name(x)
                            ),
                        );
                    }
                    return;
                }
                // `y` is written before `x` in `columns` (`py < px`). A via on
                // a column that can split across upright cell rail pins may
                // belong to a different run than the bound order; expansion's
                // run check judges those.
                let via_on_split = |id: Id, col: Id| {
                    matches!(self.v.thing(id).def, Def::Via(_))
                        && self.ix.column_may_split_into_runs(col)
                };
                if via_on_split(a, x) || via_on_split(b, y) {
                    return;
                }
                if let Some((_, _, bound_layers)) = self
                    .ix
                    .column_pairs
                    .iter()
                    .find(|(l, r, _)| *l == y && *r == x)
                    && !self.ix.cells_pin_only_overlap(y, x)
                {
                    let layer = bound_layers
                        .iter()
                        .find(|l| stmt_layers.contains(*l))
                        .or_else(|| bound_layers.first())
                        .expect("bound column pair has at least one layer");
                    self.fail(
                        range,
                        format!(
                            "{} stands right of {} by the order of `columns`, as their metal on {} \
                             overlaps in height: this statement is against the written order",
                            self.name(x),
                            self.name(y),
                            layer
                        ),
                    );
                    return;
                }
                if !self.ix.column_may_split_into_runs(x)
                    && !self.ix.column_may_split_into_runs(y)
                    && self.ix.bound_columns_forced(y, x)
                {
                    self.fail(
                        range,
                        format!(
                            "{} stands right of {} by the bound order of `columns`: this statement \
                             is against the written order",
                            self.name(x),
                            self.name(y)
                        ),
                    );
                }
            }
            _ => {
                if let (Def::Via(va), Def::Via(vb)) = (&self.v.thing(a).def, &self.v.thing(b).def)
                    && va.column == vb.column
                {
                    let via_line = |via: Id| {
                        self.ix
                            .landings
                            .get(&va.column)?
                            .iter()
                            .find_map(|&(line, landed, _)| (landed == via).then_some(line))
                    };
                    if let (Some(la), Some(lb)) = (via_line(a), via_line(b))
                        && la != lb
                        && let Some(g) = self.ix.aligned_rail_group(la)
                        && self.ix.aligned_rail_group(lb) == Some(g)
                    {
                        self.fail(
                            range,
                            format!(
                                "{} and {} stand at one height, as {} and {} are held level by \
                                 {}: neither can stand above the other; remove this `above`",
                                self.name(a),
                                self.name(b),
                                self.name(la),
                                self.name(lb),
                                self.ix.aligned_groups[g].by.by_phrase(),
                            ),
                        );
                        return;
                    }
                }
                let track = |id: Id| match &self.v.thing(id).def {
                    Def::Track(_) => Some(id),
                    Def::Wire(wire) => Some(wire.track),
                    Def::Via(via) => via.of.and_then(|w| match &self.v.thing(w).def {
                        Def::Wire(wire) => Some(wire.track),
                        _ => None,
                    }),
                    _ => None,
                };
                let (Some(x), Some(y)) = (track(a), track(b)) else {
                    return;
                };
                let (Some((fx, hx)), Some((fy, hy))) = (self.ix.height(x), self.ix.height(y))
                else {
                    return;
                };
                if fx != fy || hx < hy {
                    return;
                }
                if let Some((.., layer)) = self.ix.sharing(x, y, layers.as_deref()).first() {
                    self.fail(
                        range,
                        format!(
                            "{} stands below {} by the order of `rows`, as both have wires on \
                             {layer}: this statement is against the written order",
                            self.name(x),
                            self.name(y)
                        ),
                    );
                }
            }
        }
    }

    /// Find active `Cells` rows placing schematic instance `inst`, returning
    /// `(row_id, frame_index)` pairs.
    fn placed_cell_instance_rows(&self, inst: &str) -> Vec<(Id, usize)> {
        let mut found = Vec::new();
        for (i, thing) in self.v.things.iter().enumerate() {
            if let Def::Cells(cells) = &thing.def
                && cells.subcell.is_none()
                && cells.pattern.half(None).iter().any(|name| *name == inst)
                && let Some(frame) = thing.frame
            {
                found.push((Id(i as u32), frame));
            }
        }
        found
    }

    /// If schematic instance `inst` is owned by an active private subcell row
    /// in this scope, return `(row_id, subcell_name)`.
    fn intervening_subcell_for_instance(&self, inst: &str) -> Option<(Id, &str)> {
        for (i, thing) in self.v.things.iter().enumerate() {
            if let Def::Cells(cells) = &thing.def
                && let Some(sub) = cells.subcell.as_deref()
                && self
                    .v
                    .callees
                    .iter()
                    .any(|p| p.name == sub && p.instances.iter().any(|x| x == inst))
            {
                return Some((Id(i as u32), sub));
            }
        }
        None
    }

    /// Formatted list of explicit site keys declared by private subcell `sub`
    /// on crossing net `net`, when known from whole-file resolution.
    fn subcell_site_keys_hint(&self, sub: &str, net: &str) -> Option<String> {
        let info = self.subcell_interfaces.get(sub)?;
        if !info.has_interface {
            return None;
        }
        match info.ports.get(net)? {
            SubcellPortInfo::Explicit { site_keys } if site_keys.is_empty() => {
                Some("<single unnamed site>".to_string())
            }
            SubcellPortInfo::Explicit { site_keys } => Some(
                site_keys
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            SubcellPortInfo::WholeForward {
                instance,
                child_port,
            } => Some(format!("whole-forwarded from `{instance}.{child_port}`")),
        }
    }

    /// Formatted list of landmarks declared by private subcell `sub`, when
    /// known from whole-file resolution.
    fn subcell_landmarks_hint(&self, sub: &str) -> Option<String> {
        let info = self.subcell_interfaces.get(sub)?;
        if !info.has_interface {
            return None;
        }
        if info.landmarks.is_empty() {
            Some("none".to_string())
        } else {
            Some(
                info.landmarks
                    .iter()
                    .map(|l| format!("{l:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        }
    }

    /// Resolve a `Landmark` reference through `interface.landmarks`, returning
    /// the resolved non-landmark `LineExpr` if it exists and is acyclic.
    fn resolve_local_landmark<'b>(&'b self, start: &'b LineExpr) -> Option<&'b LineExpr> {
        let iface = self.v.interface.as_ref()?;
        let mut cur = start;
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let LineExpr::Landmark { name, .. } = cur {
            if !seen.insert(name.as_str()) {
                return None;
            }
            let next = iface.landmarks.iter().find(|l| l.name == *name)?;
            cur = &next.line;
        }
        Some(cur)
    }

    /// Statically determine a strap's line coordinate when unambiguous from its
    /// joins: straps joining contacts/gates across distinct rows run vertically
    /// (`LineCoord::X`); side-by-side straps run horizontally (`LineCoord::Y`);
    /// diode straps and lone-terminal pin straps have no straight orientation
    /// (`None`).
    fn strap_static_coord(&self, strap: &Strap) -> Option<LineCoord> {
        if strap.is_diode() {
            return None;
        }
        let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
        if joins.len() <= 1 {
            return None;
        }
        let mut bands = Vec::new();
        let mut all_sets = true;
        for join in &joins {
            match join {
                StrapJoin::Contacts(c) => bands.push(c.of.band),
                StrapJoin::Gate(g) => bands.push(g.of.band),
                _ => all_sets = false,
            }
        }
        if all_sets {
            bands.dedup();
            if bands.len() > 1 {
                return Some(LineCoord::X);
            }
        }
        Some(LineCoord::Y)
    }

    /// Statically determine whether a `midline` source is known to be
    /// horizontal (`LineCoord::Y`) or vertical (`LineCoord::X`), returning
    /// `None` when orientation depends on placed geometry or expansion.
    fn static_midline_source_coord(&self, src: &MidlineSource) -> Option<LineCoord> {
        match src {
            MidlineSource::Conductor(id, _) => match &self.v.thing(*id).def {
                Def::Wire(_) | Def::Rail(_) => Some(LineCoord::Y),
                Def::Column(_) => Some(LineCoord::X),
                Def::Strap(_) => self.strap_static_coord(self.v.strap_of(*id)),
                _ => None,
            },
            MidlineSource::Site { .. } | MidlineSource::ContactSet(_) => None,
        }
    }

    /// Statically determine whether a line expression is known to be horizontal
    /// (`LineCoord::Y`) or vertical (`LineCoord::X`), returning `None` when
    /// orientation depends on placed child geometry or an unknown/cyclic landmark.
    fn static_line_coord(&self, expr: &LineExpr) -> Option<LineCoord> {
        let resolved = match expr {
            LineExpr::Landmark { .. } => self.resolve_local_landmark(expr)?,
            other => other,
        };
        match resolved {
            LineExpr::Axis { mirror, .. } => {
                let (_, sym) = self.v.mirror_of(*mirror);
                match sym.kind {
                    SymmetryKind::MirrorX => Some(LineCoord::X),
                    SymmetryKind::MirrorY => Some(LineCoord::Y),
                    SymmetryKind::HalfTurn => None,
                }
            }
            LineExpr::Midline { first, second, .. } => match second {
                None => self.static_midline_source_coord(first),
                Some(second) => match (
                    self.static_midline_source_coord(first),
                    self.static_midline_source_coord(second),
                ) {
                    (Some(a), Some(b)) if a == b => Some(a),
                    (Some(_), Some(_)) => None,
                    (Some(a), None) | (None, Some(a)) => Some(a),
                    (None, None) => None,
                },
            },
            LineExpr::Landmark { .. } | LineExpr::LandmarkOf { .. } => None,
        }
    }

    /// Check a `site("X1.vdd"[, "key"])` reference. When `expected_net` is
    /// `Some`, verify that `X1.vdd` connects to that net in the schematic.
    fn check_site_pin(&mut self, pin: &PinEntry, expected_net: Option<&str>, range: Span) {
        let Some(dev) = self.facts.devices.get(&pin.device) else {
            self.fail(
                range,
                format!(
                    "{} names unknown instance {:?}: not a device or block instance of the \
                     schematic",
                    pin.code(),
                    pin.device
                ),
            );
            return;
        };
        if dev.kind != DeviceKind::Instance {
            self.fail(
                range,
                format!(
                    "{} names {}, not a placed block instance: device terminals have no layout \
                     sites",
                    pin.code(),
                    dev.kind.what()
                ),
            );
            return;
        }
        let Some(net) = dev.net(&pin.terminal) else {
            self.fail(
                range,
                format!(
                    "{} names unknown port {:?} on instance {:?}",
                    pin.code(),
                    pin.terminal,
                    pin.device
                ),
            );
            return;
        };
        if let Some(expected) = expected_net
            && net != expected
        {
            self.fail(
                range,
                format!(
                    "{} connects to net {:?}, not port net {:?}",
                    pin.code(),
                    net,
                    expected
                ),
            );
        }
        let rows = self.placed_cell_instance_rows(&pin.device);
        if rows.is_empty() {
            if let Some((row_id, sub)) = self.intervening_subcell_for_instance(&pin.device) {
                let row_name = self.name(row_id);
                let keys_hint = self
                    .subcell_site_keys_hint(sub, net)
                    .map(|keys| format!(" (available site keys on {net:?}: {keys})"))
                    .unwrap_or_default();
                self.fail(
                    range,
                    format!(
                        "{} cannot reach through private subcell `{sub}` placed in {row_name} to \
                         inner instance {:?}: address the private cut via `contact_set({row_name}, \
                         {net:?}, ...)`{keys_hint}",
                        pin.code(),
                        pin.device
                    ),
                );
            } else {
                self.fail(
                    range,
                    format!(
                        "{} names instance {:?}, which is not placed in any active row of cells",
                        pin.code(),
                        pin.device
                    ),
                );
            }
        } else if rows.len() > 1 {
            self.fail(
                range,
                format!(
                    "{} names instance {:?}, which appears in more than one active row of cells",
                    pin.code(),
                    pin.device
                ),
            );
        }
    }

    /// Check a `between_joins` endpoint against `run`.
    /// Whether two `between_joins` endpoints on `run` name the exact same
    /// target (e.g. the same column twice, a column and its via on `run`, the
    /// same track/rail twice, the same contact/gate selector twice, or the
    /// same join label twice).
    fn same_between_endpoint(&self, run: Id, a: &JoinEndpoint, b: &JoinEndpoint) -> bool {
        self.v.same_join_endpoint(run, a, b)
    }

    fn check_join_endpoint(&mut self, run: Id, run_net: &str, ep: &JoinEndpoint) {
        let run_is_col = matches!(self.v.thing(run).def, Def::Column(_));
        let run_is_wire = matches!(self.v.thing(run).def, Def::Wire(_));
        let run_is_rail = matches!(self.v.thing(run).def, Def::Rail(_));
        let run_is_strap = matches!(self.v.thing(run).def, Def::Strap(_));
        match ep {
            JoinEndpoint::Thing(id, range) => match &self.v.thing(*id).def {
                Def::Track(_) => {
                    if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a track, which can only stop a \
                                 column, not {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.joined(run, *id) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which {} does not cross",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Column(col) => {
                    if col.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                col.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot stop at column {}",
                                self.name(run),
                                self.name(*id)
                            ),
                        );
                    } else if !self.v.run_lists_column(run, *id) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which {} does not join",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Wire(w) => {
                    if w.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                w.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a wire, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.v.run_lists_column(*id, run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which does not join {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Rail(r) => {
                    if r.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                r.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        if !self.joined(run, *id) {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} references {}, which {} does not join",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_strap {
                        let lands = self
                            .v
                            .strap_of(run)
                            .joins
                            .iter()
                            .flat_map(Item::joins)
                            .any(|j| matches!(j, StrapJoin::Rail(l) if l.rail == *id));
                        if !lands {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} references {}, which {} does not land on",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a rail, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Strap(_) => {
                    let s = self.v.strap_of(*id);
                    if s.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                s.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a strap, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.v.run_lists_column(*id, run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which does not join {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Via(v) => {
                    if self.v.column(v.column).net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                self.v.column(v.column).net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        if v.column != run {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} cannot use via {}, which belongs to \
                                     {}, not {}",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(v.column),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_wire || run_is_rail {
                        if v.of != Some(run) {
                            let (_, owner) = self.v.via_owner(*id);
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} cannot use via {}, which belongs to \
                                     {owner}, not {}",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_strap && !self.v.strap_owns_via(run, *id) {
                        let (_, owner) = self.v.via_owner(*id);
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot use via {}, which belongs to \
                                 {owner}, not {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Row(_)
                | Def::Cells(_)
                | Def::Resistors(_)
                | Def::Capacitors(_)
                | Def::CapacitorUnits(_)
                | Def::Diodes(_) => {}
                other => {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` endpoint {} is a {}, which cannot stop a run",
                            self.name(*id),
                            other.word()
                        ),
                    );
                }
            },
            JoinEndpoint::JoinLabel {
                name,
                def_range,
                range,
            } => {
                if let Some((owner_id, owner_desc)) = self.v.join_label_owner(*def_range) {
                    if owner_id != Some(run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot use join `{name}`, which belongs to \
                                 {owner_desc}, not {}",
                                self.name(run),
                                self.name(run)
                            ),
                        );
                    }
                } else {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` on {} cannot use join `{name}`, which does not \
                             belong to {}",
                            self.name(run),
                            self.name(run)
                        ),
                    );
                }
            }
            JoinEndpoint::ContactSet(set) => {
                if set.net != run_net {
                    self.fail(
                        set.range,
                        format!(
                            "this `contact_set` is on net {:?}, not {:?} like {}",
                            set.net,
                            run_net,
                            self.name(run)
                        ),
                    );
                } else {
                    self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                }
            }
            JoinEndpoint::Gate { of, net, range, .. } => {
                if net != run_net {
                    self.fail(
                        *range,
                        format!(
                            "this `gate` is on net {:?}, not {:?} like {}",
                            net,
                            run_net,
                            self.name(run)
                        ),
                    );
                } else {
                    self.set(*of, net, true, None, *range);
                }
            }
        }
    }

    /// Check an access expression for port `port_name`.
    fn check_access_expr(&mut self, port_name: &str, expr: &AccessExpr) {
        match expr {
            AccessExpr::Run { id, range } => {
                if let Some(net) = self.v.conductor_net(*id)
                    && net != port_name
                {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*id),
                            net,
                            port_name
                        ),
                    );
                }
            }
            AccessExpr::EdgePart { run, edge, range }
            | AccessExpr::RunAtEnd { run, edge, range } => {
                let func = if matches!(expr, AccessExpr::EdgePart { .. }) {
                    "edge_part"
                } else {
                    "run_at_end"
                };
                if let Some(net) = self.v.conductor_net(*run)
                    && net != port_name
                {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*run),
                            net,
                            port_name
                        ),
                    );
                }
                let (valid_edges, reached): (&[Edge], &[Edge]) = match &self.v.thing(*run).def {
                    Def::Wire(w) => (&[Edge::Left, Edge::Right], w.to.as_slice()),
                    Def::Rail(r) => (&[Edge::Left, Edge::Right], r.to.as_slice()),
                    Def::Column(c) => (&[Edge::Top, Edge::Bottom], c.to.as_slice()),
                    Def::Strap(_) => {
                        self.fail(
                            *range,
                            format!(
                                "`{func}` cannot select an edge of strap {}: straps do not run \
                                 to cell edges",
                                self.name(*run)
                            ),
                        );
                        return;
                    }
                    _ => (&[], &[]),
                };
                if !valid_edges.contains(edge) {
                    self.fail(
                        *range,
                        format!(
                            "`{func}` edge {edge:?} does not match the direction of {}",
                            self.name(*run)
                        ),
                    );
                } else if !reached.contains(edge) {
                    self.fail(
                        *range,
                        format!(
                            "{} does not reach the {edge:?} edge: add {edge:?} to its `to` edges \
                             or select a part of the run that exists",
                            self.name(*run)
                        ),
                    );
                }
            }
            AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                let Some(net) = self.v.conductor_net(*run).map(str::to_string) else {
                    return;
                };
                if net != port_name {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*run),
                            net,
                            port_name
                        ),
                    );
                }
                self.check_join_endpoint(*run, &net, first);
                self.check_join_endpoint(*run, &net, last);
                if self.same_between_endpoint(*run, first, last) {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` on {} requires two distinct endpoints, not the same \
                             endpoint twice",
                            self.name(*run)
                        ),
                    );
                }
            }
            AccessExpr::Site { pin, range } => {
                self.check_site_pin(pin, Some(port_name), *range);
            }
            AccessExpr::ContactSet(set) => {
                if !matches!(self.v.thing(set.of.band).def, Def::Cells(_)) {
                    self.fail(
                        set.range,
                        format!(
                            "`contact_set` in port {port_name:?} access references {} ({}), not a \
                             row of cells: `contact_set` in port access only selects a placed \
                             block or private subcell site",
                            self.name(set.of.band),
                            self.v.thing(set.of.band).def.word()
                        ),
                    );
                } else if set.net != port_name {
                    self.fail(
                        set.range,
                        format!(
                            "this `contact_set` is on net {:?}, not port {:?}",
                            set.net, port_name
                        ),
                    );
                } else {
                    self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                }
            }
            AccessExpr::Union { items, .. } => {
                for item in items {
                    self.check_access_expr(port_name, item);
                }
            }
        }
    }

    /// Check a line expression (`axis`, `midline`, `landmark`, `landmark_of`).
    fn check_line_expr(&mut self, expr: &LineExpr) {
        match expr {
            LineExpr::Axis { mirror, range } => {
                let (_, sym) = self.v.mirror_of(*mirror);
                if sym.within.is_some()
                    || !matches!(sym.kind, SymmetryKind::MirrorX | SymmetryKind::MirrorY)
                {
                    self.fail(
                        *range,
                        format!(
                            "`axis` requires a whole-frame `mirror_x` or `mirror_y`, not {}",
                            self.name(*mirror)
                        ),
                    );
                }
            }
            LineExpr::Midline {
                first,
                second,
                range,
            } => {
                for src in std::iter::once(first.as_ref()).chain(second.as_deref()) {
                    match src {
                        MidlineSource::Conductor(_, _) => {}
                        MidlineSource::Site { pin, range } => {
                            self.check_site_pin(pin, None, *range);
                        }
                        MidlineSource::ContactSet(set) => {
                            self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                        }
                    }
                }
                if let Some(second) = second
                    && let (Some(a), Some(b)) = (
                        self.static_midline_source_coord(first),
                        self.static_midline_source_coord(second),
                    )
                    && a != b
                {
                    self.fail(
                        *range,
                        "`midline` requires two parallel conductors, not one horizontal and one \
                         vertical",
                    );
                }
            }
            LineExpr::Landmark { name, range } => {
                let found = self
                    .v
                    .interface
                    .as_ref()
                    .is_some_and(|iface| iface.landmarks.iter().any(|l| l.name == *name));
                if !found {
                    let port_hint = if self
                        .v
                        .interface
                        .as_ref()
                        .is_some_and(|iface| iface.ports.iter().any(|p| p.name == *name))
                        || self.facts.ports.contains_key(name)
                    {
                        " (a port of the same name is not a landmark; declare it in `landmarks`)"
                    } else {
                        ""
                    };
                    self.fail(*range, format!("unknown landmark {name:?}{port_hint}"));
                }
            }
            LineExpr::LandmarkOf { target, range, .. } => match target {
                LandmarkTarget::Instance(inst, inst_range) => {
                    let Some(dev) = self.facts.devices.get(inst) else {
                        self.fail(
                            *inst_range,
                            format!(
                                "`landmark_of` names unknown instance {inst:?}: not a block \
                                 instance of the schematic"
                            ),
                        );
                        return;
                    };
                    if dev.kind != DeviceKind::Instance {
                        self.fail(
                            *inst_range,
                            format!(
                                "`landmark_of` names {inst:?}, which is {}, not a block instance",
                                dev.kind.what()
                            ),
                        );
                        return;
                    }
                    let rows = self.placed_cell_instance_rows(inst);
                    if rows.is_empty() {
                        if let Some((row_id, sub)) = self.intervening_subcell_for_instance(inst) {
                            let row_name = self.name(row_id);
                            let lm_hint = self
                                .subcell_landmarks_hint(sub)
                                .map(|lms| format!(" (available landmarks on `{sub}`: {lms})"))
                                .unwrap_or_default();
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of` cannot reach through private subcell `{sub}` \
                                     placed in {row_name} to inner instance {inst:?}: use \
                                     `landmark_of({row_name}, \"<landmark>\")`{lm_hint}"
                                ),
                            );
                        } else {
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of` names instance {inst:?}, which is not placed \
                                     in any active row of cells"
                                ),
                            );
                        }
                    } else if rows.len() > 1 {
                        self.fail(
                            *range,
                            format!(
                                "`landmark_of` names instance {inst:?}, which appears in more \
                                 than one active row of cells"
                            ),
                        );
                    }
                }
                LandmarkTarget::Row(row_id, row_range) => {
                    if !matches!(self.v.thing(*row_id).def, Def::Cells(_)) {
                        self.fail(
                            *row_range,
                            format!(
                                "`landmark_of` requires a block instance name or a row of cells, \
                                 not {}",
                                self.name(*row_id)
                            ),
                        );
                    }
                }
            },
        }
    }

    /// Check a `line_at(line, x = ... | y = ...)` declaration or statement.
    fn check_line_at(&mut self, spec: &LineAtSpec) {
        self.check_line_expr(&spec.line);
        if let Some(expected) = self.static_line_coord(&spec.line)
            && expected != spec.coord
        {
            let got = match spec.coord {
                LineCoord::X => "x",
                LineCoord::Y => "y",
            };
            let want = match expected {
                LineCoord::X => "x",
                LineCoord::Y => "y",
            };
            let dir = match expected {
                LineCoord::X => "vertical",
                LineCoord::Y => "horizontal",
            };
            self.fail(
                spec.range,
                format!("`line_at` sets `{got}`, but this line is {dir} and takes `{want}`"),
            );
        }
    }

    /// Check `align_lines(...)` statements: multi-frame only, no mixing with
    /// `align_axes`, no statically vertical lines, no cross-frame midpoints,
    /// distinct frames per statement, and a connected group of aligned frames.
    fn check_align_lines(&mut self) {
        let mut statements: Vec<(Span, &[LineExpr])> = Vec::new();
        let has_align_axes = self
            .v
            .statements
            .iter()
            .any(|s| matches!(s.kind, StatementKind::AlignAxes { .. }));
        for s in &self.v.statements {
            if let StatementKind::AlignLines { lines } = &s.kind {
                statements.push((s.range, lines.as_slice()));
            }
        }
        if statements.is_empty() {
            return;
        }
        if has_align_axes {
            for &(range, _) in &statements {
                self.fail(
                    range,
                    "cannot use both `align_lines` and legacy `align_axes` in the same layout",
                );
            }
            return;
        }
        if self.v.frames.len() < 2 {
            for &(range, _) in &statements {
                self.fail(
                    range,
                    "this `align_lines` aligns frames side by side, but the layout has only one \
                     frame",
                );
            }
            return;
        }
        let mut groups: Vec<(BTreeSet<usize>, Span)> = Vec::new();
        for (range, lines) in statements {
            let mut own: BTreeSet<usize> = BTreeSet::new();
            let mut ok = true;
            for line in lines {
                if self.static_line_coord(line) == Some(LineCoord::X) {
                    self.fail(
                        line.range(),
                        "`align_lines` aligns horizontal lines vertically across frames, not a \
                         vertical line",
                    );
                    ok = false;
                    continue;
                }
                // Check for wires or straps still to be routed.
                let unfixed_conductors: Vec<(Span, Id)> = {
                    let resolved = match line {
                        LineExpr::Landmark { .. } => self.resolve_local_landmark(line),
                        other => Some(other),
                    };
                    if let Some(LineExpr::Midline { first, second, .. }) = resolved {
                        std::iter::once(first.as_ref())
                            .chain(second.as_deref())
                            .filter_map(|src| match src {
                                MidlineSource::Conductor(id, src_range)
                                    if matches!(
                                        self.v.thing(*id).def,
                                        Def::Wire(_) | Def::Strap(_)
                                    ) =>
                                {
                                    Some((*src_range, *id))
                                }
                                _ => None,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    }
                };
                for (src_range, id) in unfixed_conductors {
                    self.fail(
                        src_range,
                        format!(
                            "`align_lines` requires a line fixed during row placement, not {} \
                             which is routed after frames are placed",
                            self.name(id)
                        ),
                    );
                    ok = false;
                }
                let frame_res = self.align_line_frame(line);
                match frame_res {
                    Ok(Some(f)) => {
                        if !own.insert(f) {
                            let frame_desc =
                                self.v.thing(self.v.frames[f]).label.as_ref().map_or_else(
                                    || "the same frame".to_string(),
                                    |label| format!("frame `{label}`"),
                                );
                            self.fail(
                                line.range(),
                                format!(
                                    "more than one line in this `align_lines` belongs to \
                                     {frame_desc}: give at most one horizontal line per frame"
                                ),
                            );
                            ok = false;
                        }
                    }
                    Ok(None) => {
                        ok = false;
                    }
                    Err(msg) => {
                        self.fail(line.range(), msg);
                        ok = false;
                    }
                }
            }
            if !ok || own.len() < 2 {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(g, _)| own.iter().any(|f| g.contains(f)));
            let mut merged = own;
            for (g, _) in meeting {
                merged.extend(g);
            }
            groups = apart;
            groups.push((merged, range));
        }
        if groups.len() > 1 {
            for &(_, range) in &groups[1..] {
                self.fail(
                    range,
                    "these `align_lines` statements align separate groups of frames: connect them \
                     through a shared frame or combine them into one group",
                );
            }
        }
        if let Some((group, range)) = groups.first()
            && group.len() == self.v.frames.len()
            && self.v.align.is_some()
        {
            self.fail(
                *range,
                "`align_lines` already aligns every frame, so `layout(align = ...)` is redundant \
                 and conflicts with it: remove `align` from `layout`",
            );
        }
    }

    /// Determine the single frame index of a line expression used in
    /// `align_lines`, returning `Err` if a `midline(a, b)` spans two frames.
    fn align_line_frame(&self, expr: &LineExpr) -> Result<Option<usize>, String> {
        let source_frame = |src: &MidlineSource| -> Option<usize> {
            match src {
                MidlineSource::Conductor(id, _) => self.v.thing(*id).frame,
                MidlineSource::Site { pin, .. } => {
                    let rows = self.placed_cell_instance_rows(&pin.device);
                    (rows.len() == 1).then(|| rows[0].1)
                }
                MidlineSource::ContactSet(set) => self.v.thing(set.of.band).frame,
            }
        };
        let resolved = match expr {
            LineExpr::Landmark { .. } => match self.resolve_local_landmark(expr) {
                Some(inner) => inner,
                None => return Ok(None),
            },
            other => other,
        };
        match resolved {
            LineExpr::Axis { mirror, .. } => Ok(Some(self.v.mirror_of(*mirror).0)),
            LineExpr::LandmarkOf { target, .. } => match target {
                LandmarkTarget::Instance(inst, _) => {
                    let rows = self.placed_cell_instance_rows(inst);
                    Ok((rows.len() == 1).then(|| rows[0].1))
                }
                LandmarkTarget::Row(row_id, _) => Ok(self.v.thing(*row_id).frame),
            },
            LineExpr::Midline { first, second, .. } => match second {
                None => Ok(source_frame(first)),
                Some(second) => {
                    let fa = source_frame(first);
                    let fb = source_frame(second);
                    match (fa, fb) {
                        (Some(a), Some(b)) if a != b => Err(
                            "`align_lines` cannot align a `midline` that spans two different \
                             frames: pass a line fixed within a single frame"
                                .to_string(),
                        ),
                        (Some(a), Some(_)) => Ok(Some(a)),
                        _ => Ok(None),
                    }
                }
            },
            LineExpr::Landmark { .. } => Ok(None),
        }
    }

    /// Check an explicit `interface = interface(...)` declaration: active port
    /// coverage, whole-pin/group forwards, access expressions, landmark
    /// acyclicity, guarantees, optional_sites, and multi-site connection
    /// policies.
    fn check_interface(&mut self) {
        let Some(iface) = self.v.interface.as_ref() else {
            return;
        };

        // 1. Check declared ports against the active boundary (schematic ports
        //    at block scope, crossing nets `part.ports` at private cut scope).
        let mut seen_ports: BTreeMap<&str, &PortDecl> = BTreeMap::new();
        for port in &iface.ports {
            if let Some(&first) = seen_ports.get(port.name.as_str()) {
                self.fail(
                    port.range,
                    format!(
                        "port {:?} is declared more than once in `interface`: {} collides with \
                         earlier {} (at byte {})",
                        port.name,
                        port.source_desc(),
                        first.source_desc(),
                        first.range.start
                    ),
                );
            } else {
                seen_ports.insert(port.name.as_str(), port);
            }
            let port_allowed = self.facts.ports.contains_key(&port.name)
                || (!self.facts.cut
                    && !self.facts.check_ports_pinned
                    && self.facts.net_problem(&port.name).is_none());
            if !port_allowed {
                match &port.body {
                    PortBody::Forward {
                        instance,
                        child_port,
                        from_group,
                    } => {
                        let without_hint = if from_group.is_some() {
                            format!(": exclude it with `without = [{child_port:?}]`")
                        } else {
                            String::new()
                        };
                        if self.facts.cut {
                            self.fail(
                                port.range,
                                format!(
                                    "{} forwards `{instance}.{child_port}` to internal net {:?}, \
                                     which does not cross this private subcell's cut{without_hint}",
                                    port.source_desc(),
                                    port.name
                                ),
                            );
                        } else {
                            self.fail(
                                port.range,
                                format!(
                                    "{} forwards `{instance}.{child_port}` to internal net {:?}, \
                                     which is not a port of schematic module {:?}{without_hint}",
                                    port.source_desc(),
                                    port.name,
                                    self.facts.module.name
                                ),
                            );
                        }
                    }
                    _ => {
                        if self.facts.cut {
                            self.fail(
                                port.range,
                                format!(
                                    "port {:?} in `interface` does not cross this private \
                                     subcell's cut",
                                    port.name
                                ),
                            );
                        } else {
                            self.fail(
                                port.range,
                                format!(
                                    "port {:?} in `interface` is not a port of the schematic \
                                     module {:?}",
                                    port.name, self.facts.module.name
                                ),
                            );
                        }
                    }
                }
                continue;
            }
            match &port.body {
                PortBody::Single(access) => {
                    self.check_access_expr(&port.name, access);
                }
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        self.check_access_expr(&port.name, &site.access);
                    }
                }
                PortBody::Forward {
                    instance,
                    child_port,
                    from_group,
                } => {
                    self.check_forward_placement(
                        &port.name,
                        &port.source_desc(),
                        instance,
                        child_port,
                        from_group.as_deref(),
                        port.range,
                    );
                }
            }
        }
        if self.facts.cut || self.facts.check_ports_pinned {
            for name in self.facts.ports.keys() {
                if !seen_ports.contains_key(name.as_str()) {
                    if self.facts.cut {
                        self.fail(
                            iface.range,
                            format!(
                                "crossing net {name:?} of this private subcell has no active \
                                 `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                    } else {
                        self.fail(
                            iface.range,
                            format!(
                                "schematic port {name:?} has no active `port(...)` or \
                                 `forward(...)` declaration in `interface`"
                            ),
                        );
                    }
                }
            }
        }

        // 2. Check landmarks: validate referenced lines and detect cycles.
        let landmark_map: BTreeMap<&str, &LandmarkDecl> = iface
            .landmarks
            .iter()
            .map(|l| (l.name.as_str(), l))
            .collect();
        for lm in &iface.landmarks {
            self.check_line_expr(&lm.line);
        }
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        for lm in &iface.landmarks {
            if visited.contains(lm.name.as_str()) {
                continue;
            }
            let mut chain: Vec<&str> = Vec::new();
            let mut cur_name = lm.name.as_str();
            loop {
                if let Some(pos) = chain.iter().position(|&n| n == cur_name) {
                    let mut cycle: Vec<&str> = chain[pos..].to_vec();
                    cycle.push(cur_name);
                    self.fail(
                        lm.name_range,
                        format!("cyclic landmark definition: {}", cycle.join(" -> ")),
                    );
                    break;
                }
                if visited.contains(cur_name) {
                    break;
                }
                chain.push(cur_name);
                if let Some(decl) = landmark_map.get(cur_name)
                    && let LineExpr::Landmark { name: next, .. } = &decl.line
                {
                    cur_name = next.as_str();
                    continue;
                }
                break;
            }
            for name in chain {
                visited.insert(name);
            }
        }

        // 3. Check guarantees (`abut`, `line_at`, `continuable`, and `reaches`).
        let mut abut_edges: BTreeMap<Edge, Span> = BTreeMap::new();
        let mut guaranteed_landmarks: BTreeMap<&str, Span> = BTreeMap::new();
        let mut continuable_sites: BTreeMap<(&str, Option<&str>), Span> = BTreeMap::new();
        let mut reaches_offers: BTreeMap<(&str, Option<&str>, Edge), (Span, String)> =
            BTreeMap::new();
        for g in &iface.guarantees {
            match &g.kind {
                GuaranteeKind::Abut { edges } => {
                    for &edge in edges {
                        if let Some(&first) = abut_edges.get(&edge) {
                            self.fail(
                                g.range,
                                format!(
                                    "`abut` names edge {edge:?} more than once in `guarantees` \
                                     (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            abut_edges.insert(edge, g.range);
                        }
                    }
                }
                GuaranteeKind::LineAt(spec) => {
                    self.check_line_at(spec);
                    if let LineExpr::Landmark { name, .. } = &spec.line {
                        if let Some(&first) = guaranteed_landmarks.get(name.as_str()) {
                            self.fail(
                                spec.range,
                                format!(
                                    "`guarantees` sets `line_at` on landmark {name:?} more than \
                                     once (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            guaranteed_landmarks.insert(name.as_str(), spec.range);
                        }
                    }
                }
                GuaranteeKind::Continuable {
                    port,
                    site,
                    along,
                    to: _,
                } => {
                    if let Some(key) = site.as_deref()
                        && key.is_empty()
                    {
                        self.fail(
                            g.range,
                            format!(
                                "`continuable({port:?})` passed an empty `site` key; omit `site` \
                                 to select a port's sole site"
                            ),
                        );
                        continue;
                    }
                    let Some(&port_decl) = seen_ports.get(port.as_str()) else {
                        self.fail(
                            g.range,
                            format!(
                                "`continuable({port:?})` references port {port:?}, which has no \
                                 active `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                        continue;
                    };
                    let resolved_site: Option<Option<&str>> = match &port_decl.body {
                        PortBody::Single(_) => {
                            if let Some(key) = site.as_deref() {
                                self.fail(
                                    g.range,
                                    format!(
                                        "`continuable({port:?}, site = {key:?})`: port {port:?} \
                                         has a single unnamed site; omit `site`"
                                    ),
                                );
                                None
                            } else {
                                Some(Some(""))
                            }
                        }
                        PortBody::Sites { sites, .. } => {
                            if let Some(key) = site.as_deref() {
                                if sites.iter().any(|s| s.key == key) {
                                    Some(Some(key))
                                } else {
                                    let available: Vec<String> =
                                        sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable({port:?}, site = {key:?})` names unknown \
                                             site {key:?} (available sites: {})",
                                            available.join(", ")
                                        ),
                                    );
                                    None
                                }
                            } else if sites.len() == 1 {
                                Some(Some(sites[0].key.as_str()))
                            } else {
                                let available: Vec<String> =
                                    sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                self.fail(
                                    g.range,
                                    format!(
                                        "`continuable({port:?})` omits `site`, which is ambiguous \
                                         because port {port:?} declares {} sites ({})",
                                        sites.len(),
                                        available.join(", ")
                                    ),
                                );
                                None
                            }
                        }
                        PortBody::Forward { .. } => {
                            // Forwarded port site keys are resolved against placed child
                            // interfaces during expansion.
                            Some(site.as_deref())
                        }
                    };
                    if let Some(resolved_key) = resolved_site {
                        if let Some(&first) = continuable_sites.get(&(port.as_str(), resolved_key))
                        {
                            let site_desc = match resolved_key {
                                Some("") | None => String::new(),
                                Some(k) => format!(" site {k:?}"),
                            };
                            self.fail(
                                g.range,
                                format!(
                                    "`guarantees` declares a second active `continuable` on port \
                                     {port:?}{site_desc} (first at byte {}): each site accepts at \
                                     most one active `continuable` guarantee",
                                    first.start
                                ),
                            );
                        } else {
                            continuable_sites.insert((port.as_str(), resolved_key), g.range);
                        }
                    }
                    if let Some(access) = along {
                        if matches!(access.as_ref(), AccessExpr::Union { .. }) {
                            self.fail(
                                access.range(),
                                "`continuable`'s `along` must name a single straight run, piece, \
                                 or placed site, not `union(...)`",
                            );
                        } else {
                            self.check_access_expr(port, access);
                        }
                    }
                }
                GuaranteeKind::Reaches {
                    port,
                    to,
                    site,
                    along,
                    from_group,
                } => {
                    let decl_label = match (from_group.as_deref(), site.as_deref()) {
                        (Some(group), _) => {
                            format!("`reaches_group({group:?})` (member {port:?})")
                        }
                        (None, Some(k)) => format!("`reaches({port:?}, site = {k:?})`"),
                        (None, None) => format!("`reaches({port:?})`"),
                    };
                    if let Some(key) = site.as_deref()
                        && key.is_empty()
                    {
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label} passed an empty `site` key; omit `site` to select a \
                                 port's sole site"
                            ),
                        );
                        continue;
                    }
                    let has_h = to.iter().any(|e| matches!(e, Edge::Left | Edge::Right));
                    let has_v = to.iter().any(|e| matches!(e, Edge::Top | Edge::Bottom));
                    if has_h && has_v {
                        let listed: Vec<String> =
                            to.iter().map(|e| format!("{:?}", e.as_str())).collect();
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label}: `to = [{}]` mixes horizontal and vertical outline \
                                 edges: one site's designated strip can only run normal to \
                                 opposite sides along a single axis",
                                listed.join(", ")
                            ),
                        );
                        continue;
                    }
                    let Some(&port_decl) = seen_ports.get(port.as_str()) else {
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label} references port {port:?}, which has no active \
                                 `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                        continue;
                    };
                    let resolved_site: Option<Option<&str>> = match &port_decl.body {
                        PortBody::Single(_) => {
                            if site.is_some() {
                                self.fail(
                                    g.range,
                                    format!(
                                        "{decl_label}: port {port:?} has a single unnamed site; \
                                         omit `site`"
                                    ),
                                );
                                None
                            } else {
                                Some(Some(""))
                            }
                        }
                        PortBody::Sites { sites, .. } => {
                            if let Some(key) = site.as_deref() {
                                if sites.iter().any(|s| s.key == key) {
                                    Some(Some(key))
                                } else {
                                    let available: Vec<String> =
                                        sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "{decl_label} names unknown site {key:?} (available \
                                             sites: {})",
                                            available.join(", ")
                                        ),
                                    );
                                    None
                                }
                            } else if sites.len() == 1 {
                                Some(Some(sites[0].key.as_str()))
                            } else {
                                let available: Vec<String> =
                                    sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                if let Some(group) = from_group.as_deref() {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`reaches_group({group:?})` member {port:?} declares \
                                             {} sites ({}): `reaches_group` requires exactly one \
                                             site on each member port; declare individual \
                                             `reaches({port:?}, site = ..., to = ...)` guarantees \
                                             instead",
                                            sites.len(),
                                            available.join(", ")
                                        ),
                                    );
                                } else {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "{decl_label} omits `site`, which is ambiguous because \
                                             port {port:?} declares {} sites ({})",
                                            sites.len(),
                                            available.join(", ")
                                        ),
                                    );
                                }
                                None
                            }
                        }
                        PortBody::Forward { .. } => {
                            // Forwarded port site keys (and `reaches_group` single-site
                            // requirement) are resolved against placed child interfaces during
                            // expansion.
                            Some(site.as_deref())
                        }
                    };
                    if let Some(resolved_key) = resolved_site {
                        for &edge in to {
                            if let Some((first_span, first_label)) =
                                reaches_offers.get(&(port.as_str(), resolved_key, edge))
                            {
                                let site_desc = match resolved_key {
                                    Some("") | None => String::new(),
                                    Some(k) => format!(" site {k:?}"),
                                };
                                self.fail(
                                    g.range,
                                    format!(
                                        "duplicate explicit mating offer on port {port:?}{site_desc} \
                                         side {:?}: {decl_label} conflicts with earlier \
                                         {first_label} (at byte {})",
                                        edge.as_str(),
                                        first_span.start
                                    ),
                                );
                            } else {
                                reaches_offers.insert(
                                    (port.as_str(), resolved_key, edge),
                                    (g.range, decl_label.clone()),
                                );
                            }
                        }
                    }
                    if let Some(access) = along {
                        if matches!(access.as_ref(), AccessExpr::Union { .. }) {
                            self.fail(
                                access.range(),
                                "`reaches`'s `along` must name a single straight run, piece, or \
                                 placed site, not `union(...)`",
                            );
                        } else {
                            self.check_access_expr(port, access);
                        }
                    }
                }
            }
        }

        // 4. Private subcells cannot author `requires_from_parent`, and check
        //    explicit `optional_sites` rules directly.
        if self.facts.cut {
            for req in &iface.requires_from_parent {
                self.fail(
                    req.range,
                    "private subcell `interface` cannot declare `requires_from_parent`: only \
                     blocks author parent wiring requirements",
                );
            }
            for port in &iface.ports {
                if let PortBody::Sites {
                    sites,
                    optional_sites,
                    range,
                } = &port.body
                {
                    let site_keys: Vec<String> = sites.iter().map(|s| s.key.clone()).collect();
                    for (span, msg) in physical_interface::check_private_port_optional_sites(
                        &port.name,
                        *range,
                        &site_keys,
                        optional_sites,
                    ) {
                        self.fail(span, msg);
                    }
                }
            }
            return;
        }

        // 5. Block scope: check `requires_from_parent` (`connect` policies),
        //    rejecting local `connect(...)` attached to whole-forwarded ports.
        let mut connects_by_port: BTreeMap<&str, Vec<&ConnectDecl>> = BTreeMap::new();
        for req in &iface.requires_from_parent {
            let Some(&port_decl) = seen_ports.get(req.port.as_str()) else {
                self.fail(
                    req.range,
                    format!(
                        "`connect` names port {:?}, which has no active `port(...)` declaration \
                         in `interface`",
                        req.port
                    ),
                );
                continue;
            };
            if matches!(port_decl.body, PortBody::Forward { .. }) {
                self.fail(
                    req.range,
                    format!(
                        "cannot attach local `connect(...)` requirement to whole-forwarded port \
                         {:?} (from {}): whole-forwarded ports inherit child requirements \
                         unchanged",
                        req.port,
                        port_decl.source_desc()
                    ),
                );
                continue;
            }
            connects_by_port
                .entry(req.port.as_str())
                .or_default()
                .push(req);
        }
        for port in &iface.ports {
            if matches!(port.body, PortBody::Forward { .. }) {
                continue;
            }
            let named_sites_owned: Option<(Vec<String>, Vec<String>)> = match &port.body {
                PortBody::Single(_) | PortBody::Forward { .. } => None,
                PortBody::Sites {
                    sites,
                    optional_sites,
                    ..
                } => Some((
                    sites.iter().map(|s| s.key.clone()).collect(),
                    optional_sites.clone(),
                )),
            };
            let connects: Vec<physical_interface::AuthoredConnect<Span>> = connects_by_port
                .get(port.name.as_str())
                .map(|list| {
                    list.iter()
                        .map(|c| physical_interface::AuthoredConnect {
                            kind: match &c.kind {
                                ConnectKind::AllOf(s) => {
                                    physical_interface::AuthoredConnectKind::AllOf(s.clone())
                                }
                                ConnectKind::AnyOf(s) => {
                                    physical_interface::AuthoredConnectKind::AnyOf(s.clone())
                                }
                                ConnectKind::AllSites => {
                                    physical_interface::AuthoredConnectKind::AllSites
                                }
                            },
                            display: c.display_call(),
                            location: format!("byte {}", c.range.start),
                            source: c.range,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let input = physical_interface::AuthoredPortPolicyInput {
                port: &port.name,
                port_source: port.range,
                named_sites: named_sites_owned
                    .as_ref()
                    .map(|(s, o)| (s.as_slice(), o.as_slice())),
                connects: &connects,
            };
            for (span, msg) in physical_interface::check_authored_port_policy(&input) {
                self.fail(span, msg);
            }
        }
    }

    /// Validates that a whole-pin forward (`forward` or `forward_group` member)
    /// finds its schematic instance either in an immediate `cells` row or
    /// through an unbroken chain of whole forwards across every intervening
    /// private subcell cut.
    fn check_forward_placement(
        &mut self,
        dest_net: &str,
        source_desc: &str,
        instance: &str,
        child_port: &str,
        from_group: Option<&str>,
        range: Span,
    ) {
        let rows = self.placed_cell_instance_rows(instance);
        if rows.len() == 1 {
            return;
        }
        if rows.len() > 1 {
            self.fail(
                range,
                format!(
                    "{source_desc} names instance {instance:?}, which appears in more than one \
                     active row of cells"
                ),
            );
            return;
        }
        let Some((row_id, sub)) = self.intervening_subcell_for_instance(instance) else {
            self.fail(
                range,
                format!(
                    "{source_desc} names instance {instance:?}, which is not placed in any active \
                     row of cells or private subcell in this scope"
                ),
            );
            return;
        };
        let row_name = self.name(row_id);
        let Some(info) = self.subcell_interfaces.get(sub) else {
            // Derived source mode: full chain verification runs during expansion
            // against the placed subcell's `PhysicalInterface`.
            return;
        };
        if !info.has_interface {
            self.fail(
                range,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub}` placed in {row_name}: `{sub}` does not declare an explicit \
                     `interface(...)` that whole-forwards `{instance}.{child_port}`"
                ),
            );
            return;
        }
        match info.ports.get(dest_net) {
            Some(SubcellPortInfo::WholeForward {
                instance: wf_inst,
                child_port: wf_port,
            }) if wf_inst == instance && wf_port == child_port => {}
            Some(SubcellPortInfo::Explicit { site_keys }) => {
                let keys_desc = if site_keys.is_empty() {
                    "<single unnamed site>".to_string()
                } else {
                    site_keys
                        .iter()
                        .map(|k| format!("{k:?}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let suggest = if let Some(group) = from_group {
                    format!(
                        "exclude rewritten member `{instance}.{child_port}` with \
                         `forward_group({instance:?}, {group:?}, without = [{child_port:?}])` and \
                         declare `port({dest_net:?}, contact_set({row_name}, {dest_net:?}, ...))`"
                    )
                } else {
                    format!(
                        "use `port({dest_net:?}, contact_set({row_name}, {dest_net:?}, ...))` \
                         instead"
                    )
                };
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` declares an \
                         explicit `port({dest_net:?}, ...)` (site keys: {keys_desc}), which \
                         breaks the whole-forward chain; {suggest}"
                    ),
                );
            }
            Some(SubcellPortInfo::WholeForward {
                instance: wf_inst,
                child_port: wf_port,
            }) => {
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` whole-forwards \
                         {dest_net:?} from `{wf_inst}.{wf_port}`, not `{instance}.{child_port}`"
                    ),
                );
            }
            None => {
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` does not expose \
                         crossing net {dest_net:?}"
                    ),
                );
            }
        }
    }
}

/// The pairs that the written order binds in `variant` ([`Bound`]), as the
/// checks of `left_of` and `above` judge them: of each frame, each two of
/// its columns whose metal overlaps in height on one layer, each two of its
/// tracks, a row's own among them, on each layer where both have wires, and
/// each column against each band whose height it reaches but those that its
/// `unordered` names, against which `columns` orders it on neither side.
pub(crate) fn bound(variant: &Variant, facts: &Facts) -> Vec<Bound> {
    let ix = Index::new(variant, facts);
    let mut found = Vec::new();
    for f in 0..variant.frames.len() {
        for (left, right, layers) in &ix.column_pairs {
            if ix.column[left].0 == f {
                found.push(Bound::Columns {
                    left: *left,
                    right: *right,
                    layers: layers.clone(),
                });
            }
        }
        let tracks: Vec<Id> = ix.lines[f]
            .iter()
            .copied()
            .filter(|&line| matches!(variant.thing(line).def, Def::Track(_)))
            .collect();
        for (i, &upper) in tracks.iter().enumerate() {
            for &lower in &tracks[i + 1..] {
                let wires = ix.sharing(upper, lower, None);
                if !wires.is_empty() {
                    found.push(Bound::Tracks {
                        upper,
                        lower,
                        wires,
                    });
                }
            }
        }
        for &(column, band, against) in &ix.end_pairs {
            if ix.column[&column].0 == f {
                found.push(Bound::End {
                    column,
                    band,
                    against,
                });
            }
        }
    }
    found
}

/// A wire's join on a set: its parts, none where it takes the set whole,
/// and its place.
type PartJoin<'v> = (&'v [Part], Span);

/// Whether `joins`, each a wire's join on parts of one set, the words from
/// `depth` on, cover what the words before `depth` leave exactly once: one
/// join with no word left, or two groups, by their word at `depth`, of a
/// part and its complement, `inner(S, n)` and `outer(S, -n)`, each of which
/// covers its part. Else where and why not.
fn cover(joins: &[PartJoin], depth: usize) -> Result<(), (Span, String)> {
    if let [(parts, _)] = joins
        && parts.len() == depth
    {
        return Ok(());
    }
    if let Some((_, range)) = joins.iter().find(|(parts, _)| parts.len() == depth) {
        return Err((
            *range,
            "this join takes what another part beside it takes too".to_string(),
        ));
    }
    let mut groups: BTreeMap<(PartEnd, i64), Vec<PartJoin>> = BTreeMap::new();
    for &(parts, range) in joins {
        let part = parts[depth];
        groups
            .entry((part.end, part.n))
            .or_default()
            .push((parts, range));
    }
    let keys: Vec<(PartEnd, i64)> = groups.keys().copied().collect();
    let complement = |(end, n): (PartEnd, i64)| n.checked_neg().map(|n| (end.other(), n));
    match keys.as_slice() {
        [key] => {
            let part = groups[key][0].0[depth];
            let rest = match complement(*key) {
                Some((end, n)) => format!("`{}(..., {n})`", end.word()),
                None => "which no count can name".to_string(),
            };
            Err((
                part.range,
                format!(
                    "`{}` takes {} of what it is given, and no join of this wire takes the \
                     rest, {rest}",
                    part.end.word(),
                    part.words()
                ),
            ))
        }
        [a, b] if complement(*a) == Some(*b) => {
            for group in groups.values() {
                cover(group, depth + 1)?;
            }
            Ok(())
        }
        _ => {
            let part = groups[&keys[1]][0].0[depth];
            Err((
                part.range,
                format!(
                    "`{}` takes {} of what it is given, which is no complement of another \
                     part beside it, so the parts overlap or leave contacts out",
                    part.end.word(),
                    part.words()
                ),
            ))
        }
    }
}
