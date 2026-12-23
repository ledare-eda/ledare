// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The vertical relations that a diagram states across its frames
//! ([`VerticalOrder`]): a graph of the heights of its bands, tracks, runs
//! and landings, and what it proves above what.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::variant::*;

use super::all_straps;
use super::index::Index;

#[cfg(test)]
#[path = "vertical_order_tests.rs"]
mod tests;

/// A node of the authored vertical relation graph ([`VerticalOrder`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum VNode {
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

/// Authored vertical relations across frames (`top_to_bottom`, horizontal and vertical
/// run membership, within-frame band/track orders, and cell edges).
///
/// Built lazily only when a cross-frame height query requires it, with linear
/// same-frame track-layer chains and lazy anchor-memoized forward/reverse BFS
/// reachability so querying a foreign column against `T` local lines or
/// columns takes `O(V + E)` once per foreign station rather than `O(T^2)` or
/// `O(V * (V + E))`.
pub(super) struct VerticalOrder {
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

    /// Stands `n` within the physical band `band`.
    fn add_within(&mut self, band: Id, n: VNode) {
        self.add_weak(VNode::BandTop(band), n);
        self.add_weak(n, VNode::BandBot(band));
    }
}

/// The straight runs of a wire or a strap, in its order: its items share a
/// run up to one on a row of cells' pins, where each via has a run of its
/// own, at its pin's height, which only the placed rows give.
struct Runs<F> {
    /// The node of the run at each place among them.
    node: F,
    nodes: Vec<VNode>,
    /// The run that the next items share, once one of them has made it.
    shared: Option<VNode>,
}

impl<F: Fn(usize) -> VNode> Runs<F> {
    fn new(node: F) -> Runs<F> {
        Runs {
            node,
            nodes: Vec::new(),
            shared: None,
        }
    }

    /// A run of its own.
    fn apart(&mut self) -> VNode {
        let run = (self.node)(self.nodes.len());
        self.nodes.push(run);
        run
    }

    /// The run of the items since the last cell's pins.
    fn shared(&mut self) -> VNode {
        if let Some(run) = self.shared {
            return run;
        }
        let run = self.apart();
        self.shared = Some(run);
        run
    }

    /// Ends the shared run, at an item on a cell's pins.
    fn end_shared(&mut self) {
        self.shared = None;
    }
}

/// Builds the graph of a [`VerticalOrder`] from what a diagram states of
/// heights.
struct Builder<'i> {
    ix: &'i Index<'i>,
    /// Mapping from passive-row body rails to their parent row band.
    body_parent: BTreeMap<Id, Id>,
    /// Straight horizontal run nodes of each wire.
    wire_runs: BTreeMap<Id, Vec<VNode>>,
    graph: VGraph,
}

/// A frame's physical bands, top to bottom, each with its place in the
/// frame's `rows`.
struct Bands(Vec<(usize, Id)>);

impl Bands {
    /// The nearest band above place `row_pos`.
    fn before(&self, row_pos: usize) -> Option<Id> {
        let idx = self.0.partition_point(|&(p, _)| p < row_pos);
        idx.checked_sub(1).map(|i| self.0[i].1)
    }

    /// The nearest band below place `row_pos`.
    fn after(&self, row_pos: usize) -> Option<Id> {
        let idx = self.0.partition_point(|&(p, _)| p <= row_pos);
        self.0.get(idx).map(|&(_, id)| id)
    }
}

impl<'i> Builder<'i> {
    fn new(ix: &'i Index<'i>) -> Builder<'i> {
        let mut body_parent: BTreeMap<Id, Id> = BTreeMap::new();
        for (idx, thing) in ix.variant.things.iter().enumerate() {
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
        Builder {
            ix,
            body_parent,
            wire_runs: BTreeMap::new(),
            graph: VGraph::new(),
        }
    }

    /// The physical band of `band`: a passive row's body rail's is the row.
    fn physical(&self, band: Id) -> Id {
        self.body_parent.get(&band).copied().unwrap_or(band)
    }

    /// The order of `frame`'s bands, and its rails and tracks between them.
    fn frame(&mut self, frame: &Frame) {
        let v = self.ix.variant;
        let bands = self.bands(frame);
        self.rails(frame);
        for (row_pos, &id) in frame.rows.iter().enumerate() {
            match &v.thing(id).def {
                Def::Track(_) => self.track(id, row_pos, None, &bands),
                Def::Row(Row { above, below, .. }) | Def::Cells(Cells { above, below, .. }) => {
                    for &t in above.iter().chain(below) {
                        self.track(t, row_pos, Some(id), &bands);
                    }
                }
                _ => {}
            }
        }
    }

    /// Orders `frame`'s physical bands top to bottom.
    fn bands(&mut self, frame: &Frame) -> Bands {
        let mut bands: Vec<(usize, Id)> = Vec::new();
        for (row_pos, &id) in frame.rows.iter().enumerate() {
            if matches!(self.ix.variant.thing(id).def, Def::Track(_))
                || self.body_parent.contains_key(&id)
            {
                continue;
            }
            self.graph.add_weak(VNode::BandTop(id), VNode::BandBot(id));
            bands.push((row_pos, id));
        }
        for pair in bands.windows(2) {
            self.graph
                .add_strict(VNode::BandBot(pair[0].1), VNode::BandTop(pair[1].1));
        }
        Bands(bands)
    }

    /// Stands each rail of `frame`, standalone or a passive row's body, in
    /// its band, and its columns' vias on it.
    fn rails(&mut self, frame: &Frame) {
        for &id in &frame.rows {
            if let Def::Rail(rail) = &self.ix.variant.thing(id).def {
                let p = self.physical(id);
                self.graph.add_within(p, VNode::RailY(id));
                for join in &rail.joins {
                    if let RailJoin::Via(via) = join {
                        self.graph.add_equal(VNode::Via(*via), VNode::RailY(id));
                    }
                }
            }
        }
    }

    /// Orders the runs of `track_id`'s wires, or an empty track, between
    /// the nearest of `bands`: the track stands at `row_pos` in its frame's
    /// `rows`, or is `own_row`'s, which does.
    fn track(&mut self, track_id: Id, row_pos: usize, own_row: Option<Id>, bands: &Bands) {
        let v = self.ix.variant;
        let Def::Track(track) = &v.thing(track_id).def else {
            return;
        };
        let prev_band = bands.before(row_pos);
        let next_band = bands.after(row_pos);
        if track.wires.is_empty() {
            let et = VNode::EmptyTrack(track_id);
            self.graph.intern(et);
            if let Some(pb) = prev_band {
                self.graph.add_strict(VNode::BandBot(pb), et);
            }
            if let Some(nb) = next_band {
                self.graph.add_strict(et, VNode::BandTop(nb));
            }
            return;
        }
        let own_is_cells = own_row.is_some_and(|r| matches!(v.thing(r).def, Def::Cells(_)));
        for &wire_id in &track.wires {
            let wire = v.wire(wire_id);
            let runs = self.wire(wire_id, wire);
            let wire_lands_on_cells = |band: Id| -> bool {
                own_is_cells
                    && matches!(v.thing(band).def, Def::Cells(_))
                    && wire
                        .joins
                        .iter()
                        .flat_map(Item::joins)
                        .any(|j| matches!(j, Join::Contacts(c) if c.of.band == band))
            };
            for &run in &runs {
                if let Some(pb) = prev_band {
                    if wire_lands_on_cells(pb) {
                        self.graph.add_weak(VNode::BandTop(pb), run);
                    } else {
                        self.graph.add_strict(VNode::BandBot(pb), run);
                    }
                }
                if let Some(nb) = next_band {
                    if wire_lands_on_cells(nb) {
                        self.graph.add_weak(run, VNode::BandBot(nb));
                    } else {
                        self.graph.add_strict(run, VNode::BandTop(nb));
                    }
                }
            }
            self.wire_runs.insert(wire_id, runs);
        }
    }

    /// The straight runs of `wire`, with its columns' vias on them.
    fn wire(&mut self, wire_id: Id, wire: &Wire) -> Vec<VNode> {
        let mut runs = Runs::new(|n| VNode::WireRun(wire_id, n));
        for item in &wire.joins {
            let has_cells = item.joins().iter().any(|j| match j {
                Join::Contacts(c) => self.ix.cells(c.of),
                Join::Gate(g) => self.ix.cells(g.of),
                _ => false,
            });
            if has_cells {
                runs.end_shared();
                for join in item.joins() {
                    if let Join::Via(via) = join {
                        self.graph.add_equal(VNode::Via(*via), runs.apart());
                    }
                }
            } else {
                let run = runs.shared();
                self.graph.intern(run);
                for join in item.joins() {
                    if let Join::Via(via) = join {
                        self.graph.add_equal(VNode::Via(*via), run);
                    }
                }
            }
        }
        if runs.nodes.is_empty() {
            let run = runs.apart();
            self.graph.intern(run);
        }
        runs.nodes
    }

    /// Same-frame `Bound::Tracks`: two tracks of a frame on each layer where
    /// both have wires strictly order every run of the upper wire above
    /// every run of the lower wire. Encode this in `O(T * |layers| + W)`
    /// edges via per-(track, layer) entry/exit hubs rather than `O(T^2)`
    /// pairwise edges: `run -> Out(t_i, L) ≻ In(t_{i+1}, L) -> run`, with
    /// `In(t_i, L) ≽ Out(t_i, L)` for transitive chaining across gaps while
    /// keeping runs on the same track unrelated to each other.
    fn tracks_by_layer(&mut self) {
        let v = self.ix.variant;
        let g = &mut self.graph;
        let mut layer_ids: BTreeMap<String, usize> = BTreeMap::new();
        for f_lines in &self.ix.lines {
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
                        if let Some(runs) = self.wire_runs.get(&w) {
                            for &run in runs {
                                g.add_weak(run, out_node);
                                g.add_weak(in_node, run);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The straight runs of the side-by-side strap `strap`, a frame's or the
    /// layout's, the `si`-th of [`all_straps`]: on its rails and vias, and
    /// within the bands of its contacts and its line.
    fn strap(&mut self, si: usize, strap: &Strap) {
        let band_line = self.ix.strap_line(strap).map(|line| self.physical(line));
        let mut runs = Runs::new(|n| VNode::StrapRun(si, n));
        for item in &strap.joins {
            let has_cells = item.joins().iter().any(|j| match j {
                StrapJoin::Contacts(c) => self.ix.cells(c.of),
                StrapJoin::Gate(g) => self.ix.cells(g.of),
                _ => false,
            });
            if has_cells {
                runs.end_shared();
                self.strap_on_cells(item, &mut runs);
                continue;
            }
            let run = runs.shared();
            self.graph.intern(run);
            for join in item.joins() {
                match join {
                    StrapJoin::Via(via) => {
                        self.graph.add_equal(VNode::Via(*via), run);
                    }
                    StrapJoin::Rail(Landing { rail, .. }) => {
                        self.graph.add_equal(VNode::RailY(*rail), run);
                    }
                    StrapJoin::Contacts(Contacts { of, .. }) | StrapJoin::Gate(Gate { of, .. }) => {
                        let p = self.physical(of.band);
                        self.graph.add_within(p, run);
                    }
                }
            }
        }
        if let Some(p) = band_line {
            for run in runs.nodes {
                self.graph.add_within(p, run);
            }
        }
    }

    /// The runs of `item`, a strap's joins on a cell's pins: one for each
    /// via, within the bands of the item's contacts, and one for each rail.
    fn strap_on_cells(&mut self, item: &Item<StrapJoin>, runs: &mut Runs<impl Fn(usize) -> VNode>) {
        for join in item.joins() {
            match join {
                StrapJoin::Via(via) => {
                    let run = runs.apart();
                    self.graph.add_equal(VNode::Via(*via), run);
                    for j2 in item.joins() {
                        if let StrapJoin::Contacts(c) = j2 {
                            let p = self.physical(c.of.band);
                            self.graph.add_within(p, run);
                        }
                    }
                }
                StrapJoin::Rail(Landing { rail, .. }) => {
                    self.graph.add_equal(VNode::RailY(*rail), runs.apart());
                }
                _ => {}
            }
        }
    }

    /// Cross-frame rail alignment (`align_axes` and inter-frame rail
    /// straps without `layout(align = ...)`).
    fn aligned_rails(&mut self) {
        for group in &self.ix.aligned_groups {
            for pair in group.rails.windows(2) {
                self.graph
                    .add_equal(VNode::RailY(pair[0]), VNode::RailY(pair[1]));
            }
        }
    }

    /// Same-column stations and within-frame vertical chains, in `O(K log K)`
    /// with `O(K)` edges per column by chaining adjacent sorted landings.
    fn landings(&mut self) {
        for landings in self.ix.landings.values() {
            let mut by_frame: BTreeMap<usize, Vec<(usize, Id)>> = BTreeMap::new();
            for &(line, via, _) in landings {
                self.graph.intern(VNode::Via(via));
                if let Some(&(f, at)) = self.ix.line.get(&line) {
                    by_frame.entry(f).or_default().push((at, via));
                }
            }
            for mut stations in by_frame.into_values() {
                stations.sort_by_key(|&(at, via)| (at, via));
                for pair in stations.windows(2) {
                    let ((at1, v1), (at2, v2)) = (pair[0], pair[1]);
                    if at1 == at2 {
                        self.graph.add_equal(VNode::Via(v1), VNode::Via(v2));
                    } else {
                        self.graph.add_strict(VNode::Via(v1), VNode::Via(v2));
                    }
                }
            }
        }
    }

    /// Two items of a `top_to_bottom` on `layers`, `a` the earlier, which
    /// the list holds above `b` whether or not they are neighbours in it.
    fn stated(&mut self, a: Id, b: Id, layers: Option<&[String]>) {
        let v = self.ix.variant;
        // Two joins of one column in two frames order the column's vertical
        // run directly regardless of `layers` (`stations.rs::column_order`),
        // except when both land on aligned rails held at one height (which
        // `ordered` refuses as contradictory).
        if let (Def::Via(va), Def::Via(vb)) = (&v.thing(a).def, &v.thing(b).def)
            && va.column == vb.column
            && let (Some(fa), Some(fb)) = (self.via_frame(a), self.via_frame(b))
            && fa != fb
        {
            if let (Some(la), Some(lb)) = (self.via_line(a), self.via_line(b))
                && self.ix.same_station_height(la, lb)
            {
                return;
            }
            self.graph.add_strict(VNode::Via(a), VNode::Via(b));
            return;
        }
        let selected: &[String] = layers.unwrap_or(&self.ix.metals);
        for layer in selected {
            let ups = self.nodes_on(a, layer, true);
            if ups.is_empty() {
                continue;
            }
            let dns = self.nodes_on(b, layer, false);
            if dns.is_empty() {
                continue;
            }
            for &u in &ups {
                for &d in &dns {
                    self.graph.add_strict(u, d);
                }
            }
        }
    }

    /// The line that `via` joins its column to.
    fn via_line(&self, via: Id) -> Option<Id> {
        self.ix
            .landings
            .get(&self.ix.variant.via(via).column)?
            .iter()
            .find_map(|&(line, landed, _)| (landed == via).then_some(line))
    }

    /// The frame of the line that `via` joins its column to.
    fn via_frame(&self, via: Id) -> Option<usize> {
        self.ix.line.get(&self.via_line(via)?).map(|&(f, _)| f)
    }

    /// Whether `via`'s station has metal on `layer` that isn't a flush
    /// cell pin's.
    fn via_has_layer(&self, via: Id, layer: &str) -> bool {
        if self.ix.flush_cell_vias.contains(&via) {
            return false;
        }
        let Some(line) = self.via_line(via) else {
            return false;
        };
        let col = self.ix.variant.via(via).column;
        self.ix.station_spans_layer(col, line, layer)
    }

    /// The nodes of `id`'s metal on `layer` that a `top_to_bottom` orders: its runs
    /// on that layer, else its vias whose stations have it. None of a column
    /// that runs on that layer to the edge on the other thing's side, the
    /// bottom where the column is the upper (`as_upper`), else the top.
    fn nodes_on(&self, id: Id, layer: &str, as_upper: bool) -> Vec<VNode> {
        let v = self.ix.variant;
        match &v.thing(id).def {
            Def::Via(_) => self
                .via_has_layer(id, layer)
                .then_some(VNode::Via(id))
                .into_iter()
                .collect(),
            Def::Wire(_) => self.wire_nodes_on(id, layer),
            Def::Track(track) => track
                .wires
                .iter()
                .flat_map(|&w| self.wire_nodes_on(w, layer))
                .collect(),
            Def::Column(c) => {
                let landings = self.ix.landings.get(&id).into_iter().flatten();
                if c.layer == layer && self.ix.column_has_vertical_segment(id) {
                    if (as_upper && c.to.contains(&Edge::Bottom))
                        || (!as_upper && c.to.contains(&Edge::Top))
                    {
                        return Vec::new();
                    }
                    landings.map(|(_, via, _)| VNode::Via(*via)).collect()
                } else {
                    landings
                        .filter(|(_, via, _)| self.via_has_layer(*via, layer))
                        .map(|(_, via, _)| VNode::Via(*via))
                        .collect()
                }
            }
            _ => Vec::new(),
        }
    }

    /// The nodes of wire `id`'s metal on `layer`: its runs on its own layer,
    /// else its columns' vias whose stations have it.
    fn wire_nodes_on(&self, id: Id, layer: &str) -> Vec<VNode> {
        let wire = self.ix.variant.wire(id);
        if wire.layer == layer {
            return self.wire_runs.get(&id).cloned().unwrap_or_default();
        }
        wire.joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|j| match j {
                Join::Via(via) if self.via_has_layer(*via, layer) => Some(VNode::Via(*via)),
                _ => None,
            })
            .collect()
    }
}

impl VerticalOrder {
    pub(super) fn build(ix: &Index<'_>) -> VerticalOrder {
        let mut builder = Builder::new(ix);
        for &frame in &ix.variant.frames {
            builder.frame(ix.variant.frame(frame));
        }
        builder.tracks_by_layer();
        for (si, strap) in all_straps(ix.variant).enumerate() {
            if !Index::vertical(strap) {
                builder.strap(si, strap);
            }
        }
        builder.aligned_rails();
        builder.landings();
        for s in &ix.variant.statements {
            if let StatementKind::TopToBottom { items, layers } = &s.kind {
                for (a, b) in pairs(items) {
                    builder.stated(a, b, layers.as_deref());
                }
            }
        }
        let Builder {
            body_parent,
            wire_runs,
            graph: g,
            ..
        } = builder;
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
    pub(super) fn strictly_above_anchored(&self, a: VNode, b: VNode, anchor_is_a: bool) -> bool {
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
    pub(super) fn disjoint(&self, sa: &[VNode], sb: &[VNode], anchor_a: bool) -> bool {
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
    pub(super) fn disjoint_from_line(&self, v: &Variant, stations: &[VNode], line: Id) -> bool {
        self.strictly_above_line(v, stations, line) || self.strictly_below_line(v, stations, line)
    }

    /// Whether a vertical extent `stations` is proven entirely above, or
    /// entirely below, the entire contiguous interval `lines` (never sitting
    /// between or straddling lines inside it).
    pub(super) fn disjoint_from_interval(
        &self,
        v: &Variant,
        stations: &[VNode],
        lines: &[Id],
    ) -> bool {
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
    pub(super) fn edge_count(&self) -> usize {
        self.weak_adj.iter().map(Vec::len).sum::<usize>()
            + self.strict_adj.iter().map(Vec::len).sum::<usize>()
    }

    #[cfg(test)]
    pub(super) fn cached_anchors(&self) -> usize {
        self.reach_cache.borrow().len()
    }
}
