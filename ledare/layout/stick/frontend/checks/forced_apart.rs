// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What forces two columns of a frame apart across x, so that no `mirror_y`
//! can hold them at one ([`ForcedApart`]): the bound order and `left_to_right`,
//! but where a continued upright cell rail pin may split a column into runs,
//! which the expansion judges.

use std::collections::{BTreeMap, BTreeSet};

use crate::document::Span;
use crate::order::{Kind, Order};
use crate::variant::*;

use super::index::Index;

/// Why the written order forces two columns of one frame apart across x,
/// so that a `mirror_y` cannot pair them at one x.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ForcedApart {
    /// Metal on these layers overlaps in height, so `columns` orders the
    /// first left of the second directly.
    Overlap(Vec<String>),
    /// A `left_to_right` statement orders the first left of the second directly.
    LeftToRight,
    /// A chain of bound orders (through an intervening column, a shared band
    /// or `left_to_right`) forces the first left of the second.
    BoundChain,
}

impl<'v> Index<'v> {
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
    pub(super) fn column_has_vertical_segment(&self, column: Id) -> bool {
        self.column_station_count(column) >= 2
    }

    /// Whether `column` has a flush cell-pin landing and enough stations (`>= 3`,
    /// i.e. `>= 2` vertical pieces) that continuing an upright rail pin could
    /// split it into two or more separate vertical runs in expansion.
    pub(super) fn column_may_split_into_runs(&self, column: Id) -> bool {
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
    /// guaranteed to emit orderable metal in expansion's `left_to_right` handling
    /// (excluding flush cell pins whose `node_layers` are empty).
    pub(super) fn orderable_layers_of(&self, id: Id) -> BTreeSet<String> {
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
    pub(super) fn bound_columns_forced(&self, left: Id, right: Id) -> bool {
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
    /// orderable metal in expansion's `left_to_right` handling (excluding flush cell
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

    /// Strict column edges within one frame of each two items of a
    /// `left_to_right`, the earlier first, where both
    /// (columns or column vias) are guaranteed to emit orderable metal on at
    /// least one selected layer, and neither column may be split into separate
    /// runs by a continued upright cell rail pin. Flush cell-pin and split
    /// cases are left to the expansion's emitted-graph check.
    pub(crate) fn effective_left_to_right_edges(&self) -> Vec<(Id, Id)> {
        let col_of = |id: Id| match &self.variant.thing(id).def {
            Def::Column(_) => Some(id),
            Def::Via(via) => Some(via.column),
            _ => None,
        };
        let mut edges = Vec::new();
        for s in &self.variant.statements {
            let StatementKind::LeftToRight { items, layers } = &s.kind else {
                continue;
            };
            for (a, b) in pairs(items) {
                let (Some(cx), Some(cy)) = (col_of(a), col_of(b)) else {
                    continue;
                };
                if cx == cy
                    || self.column.get(&cx).map(|p| p.0) != self.column.get(&cy).map(|p| p.0)
                    || self.column_may_split_on_cells(cx)
                    || self.column_may_split_on_cells(cy)
                {
                    continue;
                }
                let lx = self.guaranteed_orderable_layers(a);
                let ly = self.guaranteed_orderable_layers(b);
                let shares_layer = lx.iter().any(|l| {
                    ly.contains(l) && layers.as_ref().is_none_or(|named| named.contains(l))
                });
                if shares_layer {
                    edges.push((cx, cy));
                }
            }
        }
        edges
    }

    /// Whether the written bound order or an effective `left_to_right` statement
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
        let stated_edges = self.effective_left_to_right_edges();
        for &(cx, cy) in &stated_edges {
            if (cx == a && cy == b) || (cx == b && cy == a) {
                return Some((cx, cy, ForcedApart::LeftToRight));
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
        edges.extend(stated_edges);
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
    /// `a == mid` and `mid == c` with `left_to_right(a, c)`, or multi-class cycles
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
        for (cx, cy) in self.effective_left_to_right_edges() {
            if self.column.get(&cx).is_some_and(|&(cf, _)| cf == frame) {
                let u = rep(&mut parent, Kind::Column(cx));
                let v = rep(&mut parent, Kind::Column(cy));
                adj.entry(u)
                    .or_default()
                    .push((v, Some((cx, cy, "a `left_to_right` statement"))));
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
}
