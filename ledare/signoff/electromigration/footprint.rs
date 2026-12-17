// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact cut-array footprinting before meshing: spatial indexing, exact
//! `u128` rectilinear union area, and the four soundness checks verifying that
//! replacing a compact cut array's individual cuts with its bounding-box
//! footprint on a wire layer preserves piece containment, obstacle
//! disjointness, exact doubled-integer closed pin-exit exclusion, and `L_∞`
//! distance cover.

use geometry::Rect;
use static_bvh::{StaticBvh, world_rect_sym_key};

use crate::mesh::LocalIRect;
use crate::{PAST_64_BITS, Raised, Sets};

/// A planned cut or compact cut array recorded in exact `Builder::cuts()`
/// (`by_layer` / cluster / `compact`) order before meshing.
#[derive(Clone, Debug)]
pub(crate) struct PlannedCutArray<'a> {
    pub(crate) cut_layer: &'a str,
    pub(crate) below_layer: &'a str,
    pub(crate) above_layer: &'a str,
    pub(crate) below_region: Option<usize>,
    pub(crate) shapes: Vec<usize>,
    pub(crate) bound: Rect,
    pub(crate) gap: i64,
    pub(crate) footprinted_below: bool,
    pub(crate) footprinted_above: bool,
}

impl<'a> PlannedCutArray<'a> {
    /// Whether this planned array attaches to wire layer `layer` on its lower
    /// side (`below_region.is_none() && below_layer == layer`).
    pub(crate) fn attaches_below(&self, layer: &str) -> bool {
        self.below_region.is_none() && self.below_layer == layer
    }

    /// Whether this planned array attaches to wire layer `layer` on its upper
    /// side (`above_layer == layer`).
    pub(crate) fn attaches_above(&self, layer: &str) -> bool {
        self.above_layer == layer
    }

    /// Whether this planned array attaches to wire layer `layer` on either
    /// side.
    pub(crate) fn attaches_to(&self, layer: &str) -> bool {
        self.attaches_below(layer) || self.attaches_above(layer)
    }

    /// Marks this planned array as footprinted on wire layer `layer` on every
    /// attached side matching `layer`.
    pub(crate) fn mark_footprinted_on(&mut self, layer: &str) {
        if self.attaches_below(layer) {
            self.footprinted_below = true;
        }
        if self.attaches_above(layer) {
            self.footprinted_above = true;
        }
    }
}

/// Exact `i64` intersection of two rectangles, returning `None` if they do not
/// share positive interior area.
pub(crate) fn rect_intersection(a: &Rect, b: &Rect) -> Option<Rect> {
    let x0 = a.x0.max(b.x0);
    let y0 = a.y0.max(b.y0);
    let x1 = a.x1.min(b.x1);
    let y1 = a.y1.min(b.y1);
    (x0 < x1 && y0 < y1).then_some(Rect { x0, y0, x1, y1 })
}

/// Conservative orientation-independent upper bound on elementary work of
/// `exact_union_area_u128` over `m` rectangles (input copy/growth, coordinate
/// extraction, two sorts of length `2m`, `2m` binary searches, segment-tree
/// initialization over `4 * 2m` nodes, and `2m` segment-tree updates visiting
/// at most `4 * binary_search_steps(2m)` nodes each).
pub(crate) fn union_area_sweep_steps(m: usize) -> usize {
    if m == 0 {
        return 0;
    }
    let two_m = m.saturating_mul(2);
    let bs = crate::exact::binary_search_steps(two_m);
    let sort_2m = crate::exact::sort_step_cost(two_m);
    m.saturating_mul(24)
        .saturating_add(sort_2m.saturating_mul(2))
        .saturating_add(m.saturating_mul(bs.saturating_mul(10)))
}

/// Exact `O(m log m)` rectilinear union area in `u128` via a segment-tree
/// sweep-line over compressed `x` coordinates. Never overflows `i64` or `u128`
/// for any collection of rectangles inside any `i64` `Rect` (since total area
/// is bounded by `(2^64 - 1)^2 < 2^128`).
pub(crate) fn exact_union_area_u128(rects: &[Rect]) -> u128 {
    let mut xs: Vec<i64> = Vec::with_capacity(rects.len().saturating_mul(2));
    let mut non_empty = 0usize;
    for r in rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            xs.push(r.x0);
            xs.push(r.x1);
            non_empty += 1;
        }
    }
    if non_empty == 0 {
        return 0;
    }
    xs.sort_unstable();
    xs.dedup();
    let nx = xs.len().saturating_sub(1);
    if nx == 0 {
        return 0;
    }

    let mut events: Vec<(i64, i32, usize, usize)> = Vec::with_capacity(non_empty.saturating_mul(2));
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        let i0 = xs.binary_search(&r.x0).expect("x0 in xs");
        let i1 = xs.binary_search(&r.x1).expect("x1 in xs");
        events.push((r.y0, 1, i0, i1));
        events.push((r.y1, -1, i0, i1));
    }
    events.sort_unstable_by_key(|e| e.0);

    let tree_len = nx.saturating_mul(4).max(4);
    let mut count = vec![0u32; tree_len];
    let mut covered = vec![0u128; tree_len];

    #[allow(clippy::too_many_arguments)]
    fn update(
        node: usize,
        l: usize,
        r: usize,
        ql: usize,
        qr: usize,
        delta: i32,
        xs: &[i64],
        count: &mut [u32],
        covered: &mut [u128],
    ) {
        if ql <= l && r <= qr {
            if delta > 0 {
                count[node] += 1;
            } else {
                count[node] -= 1;
            }
        } else {
            let mid = l + (r - l) / 2;
            if ql < mid {
                update(node * 2, l, mid, ql, qr, delta, xs, count, covered);
            }
            if qr > mid {
                update(node * 2 + 1, mid, r, ql, qr, delta, xs, count, covered);
            }
        }
        covered[node] = if count[node] > 0 {
            (i128::from(xs[r]) - i128::from(xs[l])) as u128
        } else if r - l == 1 {
            0
        } else {
            covered[node * 2] + covered[node * 2 + 1]
        };
    }

    let mut area = 0u128;
    let mut prev_y = events[0].0;
    let mut idx = 0usize;
    while idx < events.len() {
        let y = events[idx].0;
        if y > prev_y && covered[1] > 0 {
            let dy = (i128::from(y) - i128::from(prev_y)) as u128;
            area += dy * covered[1];
        }
        while idx < events.len() && events[idx].0 == y {
            let (_, delta, i0, i1) = events[idx];
            update(1, 0, nx, i0, i1, delta, &xs, &mut count, &mut covered);
            idx += 1;
        }
        prev_y = y;
    }
    area
}

#[inline]
fn charge_steps(budget: &mut usize, cost: usize) -> bool {
    if cost > *budget {
        *budget = 0;
        false
    } else {
        *budget -= cost;
        true
    }
}

/// Reason a budgeted stamped overlap query stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlapBudgetExceeded {
    Visits,
    Pairs,
}

#[derive(Clone, Copy)]
struct RectSummary {
    bbox: Rect,
    uniform_tag: usize,
    min_item: usize,
    max_min_span: u64,
}

/// Compact static `D_4`-symmetric 2D BVH over exact `i64` rectangles
/// (`(Rect, item, tag)`), storing each subtree's uniform `tag` (`usize::MAX`
/// when mixed), `min_item`, and `max_min_span`.
pub(crate) struct RectBvh {
    tree: StaticBvh<RectSummary, (Rect, usize, usize)>,
}

#[inline]
fn rect_min_span_u64(r: &Rect) -> u64 {
    if r.x0 >= r.x1 || r.y0 >= r.y1 {
        return 0;
    }
    let (w, h) = r.spans();
    w.min(h) as u64
}

impl RectBvh {
    pub(crate) fn build(items: Vec<(Rect, usize)>) -> Self {
        Self::build_tagged(
            items
                .into_iter()
                .map(|(rect, item)| (rect, item, item))
                .collect(),
        )
    }

    pub(crate) fn build_tagged(items: Vec<(Rect, usize, usize)>) -> Self {
        let tree = StaticBvh::build_i128(
            items,
            |slice| {
                let mut bbox = slice[0].0;
                let first_tag = slice[0].2;
                let mut uniform_tag = first_tag;
                let mut min_item = slice[0].1;
                let mut max_min_span = rect_min_span_u64(&slice[0].0);
                for &(r, item, tag) in &slice[1..] {
                    bbox = bbox.union(&r);
                    if tag != first_tag {
                        uniform_tag = usize::MAX;
                    }
                    min_item = min_item.min(item);
                    max_min_span = max_min_span.max(rect_min_span_u64(&r));
                }
                RectSummary {
                    bbox,
                    uniform_tag,
                    min_item,
                    max_min_span,
                }
            },
            |it| world_rect_sym_key(&it.0),
            |it| it,
        );
        Self { tree }
    }

    pub(crate) fn node_count(&self) -> usize {
        self.tree.node_count()
    }

    /// Collects every stored `item` whose rectangle strictly overlaps `query`
    /// without duplicates for `stamp` via level-by-level BFS, pruning any
    /// subtree already completely collected for `stamp` in `O(1)` and
    /// propagating `stamp` upward bottom-up once all children are collected.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_overlapping_items_stamped_budgeted(
        &self,
        query: &Rect,
        stamp: usize,
        node_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        if self.tree.is_empty() {
            return Ok(());
        }
        debug_assert_eq!(node_stamped.len(), self.tree.node_count());
        let mut level = vec![0usize];
        let mut visited_branches = Vec::new();
        if !charge_steps(visits_left, 1) {
            return Err(OverlapBudgetExceeded::Visits);
        }
        while !level.is_empty() {
            let mut extra_leaf_visits = 0usize;
            let mut level_pairs = 0usize;
            let mut next_count = 0usize;
            for &idx in &level {
                let node = self.tree.node(idx);
                if node_stamped[idx] == stamp || !node.summary.bbox.overlaps(query) {
                    continue;
                }
                if node.is_leaf {
                    let n = node.len as usize;
                    extra_leaf_visits = extra_leaf_visits.saturating_add(n.saturating_sub(1));
                    level_pairs = level_pairs.saturating_add(n);
                } else {
                    next_count = next_count.saturating_add(node.len as usize);
                }
            }
            if !charge_steps(visits_left, extra_leaf_visits) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            if !charge_steps(pairs_left, level_pairs) {
                return Err(OverlapBudgetExceeded::Pairs);
            }
            for &idx in &level {
                let node = self.tree.node(idx);
                if node_stamped[idx] == stamp || !node.summary.bbox.overlaps(query) {
                    continue;
                }
                if node.is_leaf {
                    for &(_, item, _) in self.tree.leaf_items(node) {
                        out.push(item);
                    }
                    node_stamped[idx] = stamp;
                }
            }
            if next_count == 0 {
                break;
            }
            if !charge_steps(visits_left, next_count) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            let mut next = Vec::with_capacity(next_count);
            for &idx in &level {
                let node = self.tree.node(idx);
                if node_stamped[idx] == stamp || !node.summary.bbox.overlaps(query) {
                    continue;
                }
                if !node.is_leaf {
                    visited_branches.push(idx);
                    next.extend_from_slice(self.tree.children(node));
                }
            }
            level = next;
        }
        for &idx in visited_branches.iter().rev() {
            let node = self.tree.node(idx);
            if !node.is_leaf
                && self
                    .tree
                    .children(node)
                    .iter()
                    .all(|&c| node_stamped[c] == stamp)
            {
                node_stamped[idx] = stamp;
            }
        }
        Ok(())
    }

    /// Visits stored `(rect, item, tag)` strictly overlapping `query` via
    /// level-by-level BFS, charging every node and multi-item leaf in a depth
    /// level together and stopping only at the end of a level when `visit`
    /// returns `Ok(false)`.
    pub(crate) fn for_each_overlapping_budgeted<C>(
        &self,
        query: &Rect,
        budget: &mut usize,
        ctx: &mut C,
        mut prune_tag: impl FnMut(&mut C, usize) -> bool,
        mut visit: impl FnMut(&mut C, Rect, usize, usize, &mut usize) -> Result<bool, ()>,
    ) -> Result<(), ()> {
        if self.tree.is_empty() {
            return Ok(());
        }
        if !charge_steps(budget, 1) {
            return Err(());
        }
        let mut level = vec![0usize];
        while !level.is_empty() {
            let mut extra_leaf_visits = 0usize;
            let mut next_count = 0usize;
            for &idx in &level {
                let node = self.tree.node(idx);
                let s = node.summary;
                if (s.uniform_tag != usize::MAX && prune_tag(ctx, s.uniform_tag))
                    || !s.bbox.overlaps(query)
                {
                    continue;
                }
                if node.is_leaf {
                    extra_leaf_visits =
                        extra_leaf_visits.saturating_add((node.len as usize).saturating_sub(1));
                } else {
                    next_count = next_count.saturating_add(node.len as usize);
                }
            }
            if !charge_steps(budget, extra_leaf_visits) {
                return Err(());
            }
            let mut stop = false;
            for &idx in &level {
                let node = self.tree.node(idx);
                let s = node.summary;
                if (s.uniform_tag != usize::MAX && prune_tag(ctx, s.uniform_tag))
                    || !s.bbox.overlaps(query)
                {
                    continue;
                }
                if node.is_leaf {
                    for &(r, item, tag) in self.tree.leaf_items(node) {
                        if !visit(ctx, r, item, tag, budget)? {
                            stop = true;
                        }
                    }
                }
            }
            if stop || next_count == 0 {
                return Ok(());
            }
            if !charge_steps(budget, next_count) {
                return Err(());
            }
            let mut next = Vec::with_capacity(next_count);
            for &idx in &level {
                let node = self.tree.node(idx);
                let s = node.summary;
                if (s.uniform_tag != usize::MAX && prune_tag(ctx, s.uniform_tag))
                    || !s.bbox.overlaps(query)
                {
                    continue;
                }
                if !node.is_leaf {
                    next.extend_from_slice(self.tree.children(node));
                }
            }
            level = next;
        }
        Ok(())
    }

    /// Returns `Ok(true)` if any stored `(rect, item, tag)` strictly overlaps
    /// `query` and satisfies `pred`, charging every visited BVH node to
    /// `budget` via level-by-level BFS and pruning any subtree whose uniform
    /// tag satisfies `prune_tag`. Returns `Err(())` iff `budget` is exhausted.
    pub(crate) fn any_overlapping_budgeted(
        &self,
        query: &Rect,
        budget: &mut usize,
        mut prune_tag: impl FnMut(usize) -> bool,
        mut pred: impl FnMut(Rect, usize, usize) -> bool,
    ) -> Result<bool, ()> {
        let mut found = false;
        self.for_each_overlapping_budgeted(
            query,
            budget,
            &mut found,
            |_, tag| prune_tag(tag),
            |found, r, item, tag, _| {
                if pred(r, item, tag) {
                    *found = true;
                    Ok(false)
                } else {
                    Ok(true)
                }
            },
        )?;
        Ok(found)
    }

    /// Returns the smallest stored `item` whose rectangle strictly overlaps
    /// `query` via level-by-level BFS.
    pub(crate) fn min_overlapping_item_budgeted(
        &self,
        query: &Rect,
        budget: &mut usize,
    ) -> Result<Option<usize>, ()> {
        if self.tree.is_empty() {
            return Ok(None);
        }
        if !charge_steps(budget, 1) {
            return Err(());
        }
        let mut level_best = usize::MAX;
        let mut level = vec![0usize];
        while !level.is_empty() {
            let mut extra_leaf_visits = 0usize;
            let mut next_count = 0usize;
            let mut next_best = level_best;
            for &idx in &level {
                let node = self.tree.node(idx);
                let s = node.summary;
                if s.min_item >= level_best || !s.bbox.overlaps(query) {
                    continue;
                }
                if node.is_leaf {
                    extra_leaf_visits =
                        extra_leaf_visits.saturating_add((node.len as usize).saturating_sub(1));
                    next_best = next_best.min(s.min_item);
                } else {
                    next_count = next_count.saturating_add(node.len as usize);
                }
            }
            if !charge_steps(budget, extra_leaf_visits) {
                return Err(());
            }
            if next_count == 0 {
                level_best = next_best;
                break;
            }
            if !charge_steps(budget, next_count) {
                return Err(());
            }
            let mut next = Vec::with_capacity(next_count);
            for &idx in &level {
                let node = self.tree.node(idx);
                let s = node.summary;
                if s.min_item >= level_best || !s.bbox.overlaps(query) {
                    continue;
                }
                if !node.is_leaf {
                    next.extend_from_slice(self.tree.children(node));
                }
            }
            level_best = next_best;
            level = next;
        }
        Ok((level_best != usize::MAX).then_some(level_best))
    }

    /// Returns `Ok(true)` iff any stored rectangle strictly overlapping `query`
    /// has minimum side length (`min(width, height)`) `>= min_span`.
    pub(crate) fn any_overlapping_with_min_span_budgeted(
        &self,
        query: &Rect,
        min_span: u64,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        self.tree.any_bfs_budgeted(
            |s, _| s.max_min_span >= min_span && s.bbox.overlaps(query),
            budget,
        )
    }
}

/// Compact static `D_4`-symmetric 2D BVH over exact doubled-integer pin-exit
/// points `(x2, y2)` for `O(log P)` closed-box pin exclusion.
pub(crate) struct ExactPointBvh {
    tree: StaticBvh<LocalIRect, usize>,
}

impl ExactPointBvh {
    pub(crate) fn build(points: &[(i128, i128)]) -> Self {
        let items: Vec<((i128, i128), usize)> = points
            .iter()
            .copied()
            .enumerate()
            .map(|(i, pt)| (pt, i))
            .collect();
        let tree = StaticBvh::build_i128(
            items,
            |slice| {
                let (mut x0, mut y0, mut x1, mut y1) =
                    (slice[0].0.0, slice[0].0.1, slice[0].0.0, slice[0].0.1);
                for &((px, py), _) in &slice[1..] {
                    x0 = x0.min(px);
                    y0 = y0.min(py);
                    x1 = x1.max(px);
                    y1 = y1.max(py);
                }
                LocalIRect { x0, y0, x1, y1 }
            },
            |&(pt, _)| [pt.0, pt.1, 0, 0],
            |(_, item)| item,
        );
        Self { tree }
    }

    fn touches_rect(b: &LocalIRect, r: &Rect) -> bool {
        let rx0 = 2 * i128::from(r.x0);
        let ry0 = 2 * i128::from(r.y0);
        let rx1 = 2 * i128::from(r.x1);
        let ry1 = 2 * i128::from(r.y1);
        b.x0 <= rx1 && rx0 <= b.x1 && b.y0 <= ry1 && ry0 <= b.y1
    }

    /// Returns `Ok(true)` if any stored doubled-integer point lies in exact
    /// closed `Rect` `r`.
    pub(crate) fn any_in_closed_rect_budgeted(
        &self,
        r: &Rect,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        self.tree
            .any_bfs_budgeted(|b, _| Self::touches_rect(b, r), budget)
    }

    /// Collects all item indices whose doubled-integer point lies in exact
    /// closed `Rect` `r`.
    #[cfg(test)]
    pub(crate) fn collect_in_closed_rect(&self, r: &Rect, out: &mut Vec<usize>) {
        let _ = self
            .tree
            .collect_dfs_with_charge(|b| Self::touches_rect(b, r), out, &mut |_| Ok::<(), ()>(()));
    }
}

#[inline]
fn resolve_cluster_root(arrays: &mut Sets, node_root: &mut [usize], idx: usize) -> usize {
    let cur = node_root[idx];
    if cur != usize::MAX {
        let root = arrays.find(cur);
        node_root[idx] = root;
        root
    } else {
        usize::MAX
    }
}

#[inline]
fn update_uniform_cluster_root(
    arrays: &mut Sets,
    node_root: &mut [usize],
    idx: usize,
    children: &[usize],
) {
    let Some((&first, rest)) = children.split_first() else {
        return;
    };
    let fr = resolve_cluster_root(arrays, node_root, first);
    if fr == usize::MAX {
        return;
    }
    for &c in rest {
        if resolve_cluster_root(arrays, node_root, c) != fr {
            return;
        }
    }
    node_root[idx] = fr;
}

struct DualTreeClusterer<'a> {
    bvh: &'a RectBvh,
    gap_f64: f64,
    arrays: Sets,
    node_root: Vec<usize>,
    parent: Vec<usize>,
    ancestor_stamp: Vec<u32>,
    wave_id: u32,
}

impl DualTreeClusterer<'_> {
    fn apply_wave_unions(
        &mut self,
        scope_root: usize,
        wave_unions: &[(usize, usize)],
        visit_budget: &mut usize,
    ) -> Result<(), ()> {
        if wave_unions.is_empty() {
            return Ok(());
        }
        self.wave_id = self.wave_id.wrapping_add(1);
        if self.wave_id == 0 {
            self.ancestor_stamp.fill(0);
            self.wave_id = 1;
        }
        let stamp = self.wave_id;
        let mut touched_ancestors = Vec::new();
        let mut child_checks = 0usize;
        for &(a, b) in wave_unions {
            let na = self.bvh.tree.node(a);
            let nb = self.bvh.tree.node(b);
            if !na.is_leaf || !nb.is_leaf {
                continue;
            }
            let u = self.bvh.tree.leaf_items(na)[0].1;
            let v = self.bvh.tree.leaf_items(nb)[0].1;
            self.arrays.union(u, v);
        }
        for &(a, b) in wave_unions {
            for leaf in [a, b] {
                let n = self.bvh.tree.node(leaf);
                if n.is_leaf {
                    let first = self.bvh.tree.leaf_items(n)[0].1;
                    self.node_root[leaf] = self.arrays.find(first);
                }
                let mut cur = self.parent[leaf];
                while cur != usize::MAX && self.ancestor_stamp[cur] != stamp {
                    if !charge_steps(visit_budget, 1) {
                        return Err(());
                    }
                    self.ancestor_stamp[cur] = stamp;
                    touched_ancestors.push(cur);
                    let anc_node = self.bvh.tree.node(cur);
                    if !anc_node.is_leaf {
                        child_checks = child_checks.saturating_add(anc_node.len as usize);
                    }
                    if cur == scope_root {
                        break;
                    }
                    cur = self.parent[cur];
                }
            }
        }
        let sort_and_update =
            crate::exact::sort_step_cost(touched_ancestors.len()).saturating_add(child_checks);
        if !charge_steps(visit_budget, sort_and_update) {
            return Err(());
        }
        // `StaticBvh` pushes every parent before its children, so descending
        // node index updates children strictly before parents.
        touched_ancestors.sort_unstable_by(|x, y| y.cmp(x));
        for anc in touched_ancestors {
            let anc_node = self.bvh.tree.node(anc);
            if !anc_node.is_leaf {
                let children = self.bvh.tree.children(anc_node);
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, anc, children);
            }
        }
        Ok(())
    }

    fn expand_frontier_pairs(&self, to_expand: &[(usize, usize)], out: &mut Vec<(usize, usize)>) {
        for &(a, b) in to_expand {
            let na = self.bvh.tree.node(a);
            let nb = self.bvh.tree.node(b);
            match (na.is_leaf, nb.is_leaf) {
                (false, true) => {
                    for &c in self.bvh.tree.children(na) {
                        out.push((c, b));
                    }
                }
                (true, false) => {
                    for &c in self.bvh.tree.children(nb) {
                        out.push((a, c));
                    }
                }
                (false, false) => {
                    let ca = self.bvh.tree.children(na);
                    let cb = self.bvh.tree.children(nb);
                    for &xa in ca {
                        for &xb in cb {
                            out.push((xa, xb));
                        }
                    }
                }
                (true, true) => {}
            }
        }
    }

    /// Evaluates a frontier whose length has already been charged to
    /// `visit_budget`, counting and pre-charging each next wave before
    /// allocating `next_frontier`.
    fn join_frontier(
        &mut self,
        scope_root: usize,
        mut frontier: Vec<(usize, usize)>,
        visit_budget: &mut usize,
    ) -> Result<(), ()> {
        let mut wave_unions = Vec::new();
        let mut to_expand = Vec::new();
        while !frontier.is_empty() {
            wave_unions.clear();
            to_expand.clear();
            let mut next_count = 0usize;
            for &(a, b) in &frontier {
                let ra = resolve_cluster_root(&mut self.arrays, &mut self.node_root, a);
                let rb = resolve_cluster_root(&mut self.arrays, &mut self.node_root, b);
                if ra != usize::MAX && ra == rb {
                    continue;
                }
                let na = self.bvh.tree.node(a);
                let nb = self.bvh.tree.node(b);
                if !na
                    .summary
                    .bbox
                    .distance(&nb.summary.bbox)
                    .is_some_and(|d| d <= self.gap_f64)
                {
                    continue;
                }
                match (na.is_leaf, nb.is_leaf) {
                    (true, true) => wave_unions.push((a, b)),
                    (false, true) => {
                        next_count = next_count.saturating_add(na.len as usize);
                        to_expand.push((a, b));
                    }
                    (true, false) => {
                        next_count = next_count.saturating_add(nb.len as usize);
                        to_expand.push((a, b));
                    }
                    (false, false) => {
                        next_count = next_count
                            .saturating_add((na.len as usize).saturating_mul(nb.len as usize));
                        to_expand.push((a, b));
                    }
                }
            }
            self.apply_wave_unions(scope_root, &wave_unions, visit_budget)?;
            if next_count == 0 {
                break;
            }
            if !charge_steps(visit_budget, next_count) {
                return Err(());
            }
            let mut next_frontier = Vec::with_capacity(next_count);
            self.expand_frontier_pairs(&to_expand, &mut next_frontier);
            frontier = next_frontier;
        }
        Ok(())
    }

    fn cluster_node(&mut self, idx: usize, visit_budget: &mut usize) -> Result<(), ()> {
        let node = self.bvh.tree.node(idx);
        if node.is_leaf {
            let slice = self.bvh.tree.leaf_items(node);
            if slice.len() > 1 {
                if !charge_steps(visit_budget, slice.len() - 1) {
                    return Err(());
                }
                let first = slice[0].1;
                for &(_, item, _) in &slice[1..] {
                    self.arrays.union(first, item);
                }
                self.node_root[idx] = self.arrays.find(first);
            }
            Ok(())
        } else {
            let children = self.bvh.tree.children(node);
            for &c in children {
                self.cluster_node(c, visit_budget)?;
            }
            let initial_pairs = children.len() * (children.len() - 1) / 2;
            if !charge_steps(visit_budget, initial_pairs) {
                return Err(());
            }
            let mut frontier = Vec::with_capacity(initial_pairs);
            for i in 0..children.len() {
                for j in (i + 1)..children.len() {
                    frontier.push((children[i], children[j]));
                }
            }
            self.join_frontier(idx, frontier, visit_budget)?;
            update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, idx, children);
            Ok(())
        }
    }
}

/// Elementary BVH construction work allowed per spatial visit (`16` item ops
/// per visit, matching the `14×` per-level constant of
/// `exact::symmetric_bvh_build_steps` while giving `MOST_ENTRIES` visits a
/// `268,435,456`-step build budget, half of `mesh/clip.rs`'s `clip_work`).
pub(crate) const BVH_BUILD_WORK_PER_VISIT: usize = 16;

/// Which budget stopped `cluster_rects_within_gap_with_work_budget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClusterBudgetExceeded {
    Visits,
    BuildWork,
}

/// Validates `rect_at(i).checked_grown(gap, gap)` across `0..len` without
/// allocating (preserving `Overflow` / `Value` errors ahead of budgets),
/// precharges both visit and BVH build-work budgets before allocating `Sets` or
/// copying rectangles, and runs the dual-tree wavefront self-join.
pub(crate) fn cluster_indexed_rects_within_gap_with_work_budget(
    len: usize,
    rect_at: impl Fn(usize) -> Rect,
    gap: i64,
    visit_budget: &mut usize,
    build_work_budget: &mut usize,
) -> Result<Result<Sets, ClusterBudgetExceeded>, Raised> {
    cluster_indexed_rects_within_gap_with_builder(
        len,
        rect_at,
        gap,
        visit_budget,
        build_work_budget,
        RectBvh::build,
    )
}

#[cfg(test)]
pub(crate) fn cluster_rects_within_gap_with_work_budget(
    rects: &[Rect],
    gap: i64,
    visit_budget: &mut usize,
    build_work_budget: &mut usize,
) -> Result<Result<Sets, ClusterBudgetExceeded>, Raised> {
    cluster_indexed_rects_within_gap_with_work_budget(
        rects.len(),
        |i| rects[i],
        gap,
        visit_budget,
        build_work_budget,
    )
}

/// Convenience wrapper for callers with a single visit budget; derives a
/// proportional `BVH_BUILD_WORK_PER_VISIT * (*visit_budget)` build-work budget.
#[cfg(test)]
pub(crate) fn cluster_rects_within_gap(
    rects: &[Rect],
    gap: i64,
    visit_budget: &mut usize,
) -> Result<Option<Sets>, Raised> {
    let mut build_work = visit_budget.saturating_mul(BVH_BUILD_WORK_PER_VISIT);
    Ok(cluster_rects_within_gap_with_work_budget(rects, gap, visit_budget, &mut build_work)?.ok())
}

#[cfg(test)]
fn cluster_rects_within_gap_with_builder(
    rects: &[Rect],
    gap: i64,
    visit_budget: &mut usize,
    build_work_budget: &mut usize,
    build_bvh: impl FnOnce(Vec<(Rect, usize)>) -> RectBvh,
) -> Result<Result<Sets, ClusterBudgetExceeded>, Raised> {
    cluster_indexed_rects_within_gap_with_builder(
        rects.len(),
        |i| rects[i],
        gap,
        visit_budget,
        build_work_budget,
        build_bvh,
    )
}

fn cluster_indexed_rects_within_gap_with_builder(
    len: usize,
    rect_at: impl Fn(usize) -> Rect,
    gap: i64,
    visit_budget: &mut usize,
    build_work_budget: &mut usize,
    build_bvh: impl FnOnce(Vec<(Rect, usize)>) -> RectBvh,
) -> Result<Result<Sets, ClusterBudgetExceeded>, Raised> {
    for i in 0..len {
        rect_at(i)
            .checked_grown(gap, gap)
            .ok_or_else(|| Raised::Overflow(PAST_64_BITS.to_string()))?
            .map_err(|empty| Raised::Value(empty.to_string()))?;
    }
    if len == 0 {
        return Ok(Ok(Sets::default()));
    }
    if gap < 0 || len == 1 {
        let mut arrays = Sets::default();
        for _ in 0..len {
            arrays.add();
        }
        return Ok(Ok(arrays));
    }
    // Every internal node of the `n`-leaf BVH initiates one charged sibling
    // join, and constructing the BVH takes `symmetric_bvh_build_steps(n)` work.
    // Check both before allocating `Sets` or copying BVH input rectangles.
    if *visit_budget < len - 1 {
        *visit_budget = 0;
        return Ok(Err(ClusterBudgetExceeded::Visits));
    }
    let build_cost = crate::exact::symmetric_bvh_build_steps(len);
    if *build_work_budget < build_cost {
        *build_work_budget = 0;
        return Ok(Err(ClusterBudgetExceeded::BuildWork));
    }
    *build_work_budget -= build_cost;
    let mut arrays = Sets::default();
    for _ in 0..len {
        arrays.add();
    }
    let bvh = build_bvh((0..len).map(|i| (rect_at(i), i)).collect());
    let node_root: Vec<usize> = bvh
        .tree
        .nodes()
        .iter()
        .map(|node| {
            if node.is_leaf && node.len == 1 {
                bvh.tree.leaf_items(node)[0].1
            } else {
                usize::MAX
            }
        })
        .collect();
    let mut parent = vec![usize::MAX; bvh.node_count()];
    for (p, node) in bvh.tree.nodes().iter().enumerate() {
        if !node.is_leaf {
            for &c in bvh.tree.children(node) {
                parent[c] = p;
            }
        }
    }
    let ancestor_stamp = vec![0u32; bvh.node_count()];
    let mut clusterer = DualTreeClusterer {
        bvh: &bvh,
        gap_f64: gap as f64,
        arrays,
        node_root,
        parent,
        ancestor_stamp,
        wave_id: 0,
    };
    if clusterer.cluster_node(0, visit_budget).is_err() {
        return Ok(Err(ClusterBudgetExceeded::Visits));
    }
    Ok(Ok(clusterer.arrays))
}

/// Exact `u128` piece-union containment check: returns `Ok(Some(piece_idx))`
/// iff `bound` lies wholly inside the exact rectilinear union of a single
/// connected metal piece `piece_idx` on the layer (never bridging across empty
/// space, a notch, a hole, or a second piece), charging BVH node visits to
/// `visit_budget` and multi-rectangle union-sweep work to `sweep_work_budget`,
/// returning `Err(())` iff either budget is exhausted.
pub(crate) fn single_piece_containment_budgeted(
    bound: Rect,
    layer_shape_bvh: &RectBvh,
    shape_to_piece: &[usize],
    visit_budget: &mut usize,
    sweep_work_budget: &mut usize,
) -> Result<Option<usize>, ()> {
    struct State {
        target_piece: Option<usize>,
        multi_piece: bool,
        whole_single_shape: bool,
        clipped: Vec<Rect>,
        clip_count: usize,
        sweep_limit: usize,
        sweep_exhausted: bool,
    }
    let initial_sweep_limit =
        (*sweep_work_budget).min((*visit_budget).saturating_mul(BVH_BUILD_WORK_PER_VISIT));
    let mut state = State {
        target_piece: None,
        multi_piece: false,
        whole_single_shape: false,
        clipped: Vec::new(),
        clip_count: 0,
        sweep_limit: initial_sweep_limit,
        sweep_exhausted: false,
    };
    layer_shape_bvh.for_each_overlapping_budgeted(
        &bound,
        visit_budget,
        &mut state,
        |_, _| false,
        |state, shape_rect, shape_idx, _, rem_visits| {
            let piece_idx = shape_to_piece[shape_idx];
            match state.target_piece {
                None => state.target_piece = Some(piece_idx),
                Some(prev) if prev != piece_idx => {
                    state.multi_piece = true;
                    return Ok(false);
                }
                Some(_) => {}
            }
            if shape_rect.contains(&bound) {
                state.whole_single_shape = true;
                return Ok(false);
            }
            if let Some(inter) = rect_intersection(&shape_rect, &bound) {
                state.clip_count = state.clip_count.saturating_add(1);
                if !state.sweep_exhausted {
                    let cur_limit = state
                        .sweep_limit
                        .min((*rem_visits).saturating_mul(BVH_BUILD_WORK_PER_VISIT));
                    if union_area_sweep_steps(state.clip_count) > cur_limit {
                        state.sweep_exhausted = true;
                        state.clipped.clear();
                        state.clipped.shrink_to_fit();
                    } else {
                        state.clipped.push(inter);
                    }
                }
            }
            Ok(true)
        },
    )?;
    if state.multi_piece {
        return Ok(None);
    }
    let Some(piece_idx) = state.target_piece else {
        return Ok(None);
    };
    if state.whole_single_shape {
        return Ok(Some(piece_idx));
    }
    let sweep_cap = (*visit_budget).saturating_mul(BVH_BUILD_WORK_PER_VISIT);
    if *sweep_work_budget > sweep_cap {
        *sweep_work_budget = sweep_cap;
    }
    let sweep_cost = union_area_sweep_steps(state.clip_count);
    if state.sweep_exhausted || *visit_budget == 0 || sweep_cost > *sweep_work_budget {
        *sweep_work_budget = 0;
        return Err(());
    }
    *sweep_work_budget -= sweep_cost;
    Ok((exact_union_area_u128(&state.clipped) == bound.wide_area()).then_some(piece_idx))
}

/// Exact `i128`/`u128` `L_∞` distance cover check: grows each cut rect in
/// `cut_rects` by `±ceil(gap / 2)` in `i128`, clips to `bound`, and verifies
/// `exact_union_area_u128 == bound.wide_area()`.
pub(crate) fn distance_cover(bound: Rect, cut_rects: &[Rect], gap: i64) -> bool {
    if gap < 0 || cut_rects.is_empty() {
        return false;
    }
    let r = (i128::from(gap) + 1) / 2;
    let bx0 = i128::from(bound.x0);
    let by0 = i128::from(bound.y0);
    let bx1 = i128::from(bound.x1);
    let by1 = i128::from(bound.y1);
    let mut grown = Vec::with_capacity(cut_rects.len());
    for c in cut_rects {
        let x0 = (i128::from(c.x0) - r).max(bx0) as i64;
        let y0 = (i128::from(c.y0) - r).max(by0) as i64;
        let x1 = (i128::from(c.x1) + r).min(bx1) as i64;
        let y1 = (i128::from(c.y1) + r).min(by1) as i64;
        if x0 < x1 && y0 < y1 {
            grown.push(Rect { x0, y0, x1, y1 });
        }
    }
    exact_union_area_u128(&grown) == bound.wide_area()
}

#[cfg(test)]
#[path = "footprint_tests.rs"]
mod tests;
