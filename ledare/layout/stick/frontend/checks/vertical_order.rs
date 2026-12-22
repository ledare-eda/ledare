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

/// Authored vertical relations across frames (`above`, horizontal and vertical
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
}

impl VerticalOrder {
    pub(super) fn build(ix: &Index<'_>) -> VerticalOrder {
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
