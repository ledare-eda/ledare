// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact cut-array footprinting before meshing: spatial indexing, exact
//! `u128` rectilinear union area, and the four soundness checks verifying that
//! replacing a compact cut array's individual cuts with its bounding-box
//! footprint on a wire layer preserves piece containment, obstacle
//! disjointness, exact doubled-integer closed pin-exit exclusion, and `L_∞`
//! distance cover.

use geometry::Rect;

use crate::mesh::{partition_symmetric_i128, world_rect_sym_key};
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
fn charge_step(budget: &mut usize) -> bool {
    if *budget == 0 {
        false
    } else {
        *budget -= 1;
        true
    }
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

/// Compact static `D_4`-symmetric 2D BVH over exact `i64` rectangles
/// (`(Rect, item, tag)`), storing each subtree's uniform `tag` (`usize::MAX`
/// when mixed), `min_item`, and `max_min_span` so level-by-level BFS queries
/// keep visit counts and refusal thresholds invariant across rotations and
/// reflections.
pub(crate) struct RectBvh {
    nodes: Vec<RectBvhNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<(Rect, usize, usize)>,
}

enum RectBvhKind {
    Leaf { start: u32, len: u32 },
    Branch { child_start: u32, child_len: u32 },
}

enum PointBvhKind {
    Leaf(#[allow(dead_code)] usize),
    Branch { left: usize, right: usize },
}

struct RectBvhNode {
    bbox: Rect,
    uniform_tag: usize,
    min_item: usize,
    max_min_span: u64,
    kind: RectBvhKind,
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

    pub(crate) fn build_tagged(mut items: Vec<(Rect, usize, usize)>) -> Self {
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, &mut child_pool, &mut leaf_items);
        }
        Self {
            nodes,
            child_pool,
            leaf_items,
        }
    }

    fn build_slice(
        items: &mut [(Rect, usize, usize)],
        nodes: &mut Vec<RectBvhNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<(Rect, usize, usize)>,
    ) -> usize {
        let mut bbox = items[0].0;
        let first_tag = items[0].2;
        let mut uniform_tag = first_tag;
        let mut min_item = items[0].1;
        let mut max_min_span = rect_min_span_u64(&items[0].0);
        for &(r, item, tag) in &items[1..] {
            bbox = bbox.union(&r);
            if tag != first_tag {
                uniform_tag = usize::MAX;
            }
            min_item = min_item.min(item);
            max_min_span = max_min_span.max(rect_min_span_u64(&r));
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| world_rect_sym_key(&it.0))
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            leaf_items.extend_from_slice(items);
            let idx = nodes.len();
            nodes.push(RectBvhNode {
                bbox,
                uniform_tag,
                min_item,
                max_min_span,
                kind: RectBvhKind::Leaf {
                    start,
                    len: items.len() as u32,
                },
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(RectBvhNode {
            bbox,
            uniform_tag,
            min_item,
            max_min_span,
            kind: RectBvhKind::Branch {
                child_start: 0,
                child_len: 0,
            },
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let child_start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].kind = RectBvhKind::Branch {
            child_start,
            child_len: n_ranges as u32,
        };
        idx
    }

    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_stamped_node(
        &self,
        idx: usize,
        query: &Rect,
        stamp: usize,
        node_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        if !charge_step(visits_left) {
            return Err(OverlapBudgetExceeded::Visits);
        }
        if node_stamped[idx] == stamp {
            return Ok(());
        }
        let node = &self.nodes[idx];
        if !node.bbox.overlaps(query) {
            return Ok(());
        }
        match node.kind {
            RectBvhKind::Leaf { start, len } => {
                let slice = &self.leaf_items[start as usize..(start + len) as usize];
                if !charge_steps(visits_left, slice.len().saturating_sub(1)) {
                    return Err(OverlapBudgetExceeded::Visits);
                }
                for &(_, item, _) in slice {
                    if !charge_step(pairs_left) {
                        return Err(OverlapBudgetExceeded::Pairs);
                    }
                    out.push(item);
                }
                node_stamped[idx] = stamp;
            }
            RectBvhKind::Branch {
                child_start,
                child_len,
            } => {
                let children =
                    &self.child_pool[child_start as usize..(child_start + child_len) as usize];
                let mut all_stamped = true;
                for &child in children {
                    self.collect_stamped_node(
                        child,
                        query,
                        stamp,
                        node_stamped,
                        visits_left,
                        pairs_left,
                        out,
                    )?;
                    if node_stamped[child] != stamp {
                        all_stamped = false;
                    }
                }
                if all_stamped {
                    node_stamped[idx] = stamp;
                }
            }
        }
        Ok(())
    }

    /// Collects every stored `item` whose rectangle strictly overlaps `query`
    /// without duplicates for `stamp`, pruning any subtree already completely
    /// collected for `stamp` in `O(1)` and propagating `stamp` upward once all
    /// children are collected. Charges every visited node to `visits_left` and
    /// every emitted item to `pairs_left`.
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
        if self.nodes.is_empty() {
            return Ok(());
        }
        debug_assert_eq!(node_stamped.len(), self.nodes.len());
        self.collect_stamped_node(0, query, stamp, node_stamped, visits_left, pairs_left, out)
    }

    /// Visits stored `(rect, item, tag)` strictly overlapping `query` via
    /// level-by-level BFS, charging every node in a depth level together and
    /// stopping only at the end of a level when `visit` returns `Ok(false)` so
    /// visit budgets remain invariant across rotations and reflections.
    pub(crate) fn for_each_overlapping_budgeted<C>(
        &self,
        query: &Rect,
        budget: &mut usize,
        ctx: &mut C,
        mut prune_tag: impl FnMut(&mut C, usize) -> bool,
        mut visit: impl FnMut(&mut C, Rect, usize, usize, &mut usize) -> Result<bool, ()>,
    ) -> Result<(), ()> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            if !charge_steps(budget, level.len()) {
                return Err(());
            }
            next.clear();
            let mut stop = false;
            for &idx in &level {
                let node = &self.nodes[idx];
                if (node.uniform_tag != usize::MAX && prune_tag(ctx, node.uniform_tag))
                    || !node.bbox.overlaps(query)
                {
                    continue;
                }
                match node.kind {
                    RectBvhKind::Leaf { start, len } => {
                        let slice = &self.leaf_items[start as usize..(start + len) as usize];
                        if !charge_steps(budget, slice.len().saturating_sub(1)) {
                            return Err(());
                        }
                        for &(r, item, tag) in slice {
                            if !visit(ctx, r, item, tag, budget)? {
                                stop = true;
                            }
                        }
                    }
                    RectBvhKind::Branch {
                        child_start,
                        child_len,
                    } => {
                        next.extend_from_slice(
                            &self.child_pool
                                [child_start as usize..(child_start + child_len) as usize],
                        );
                    }
                }
            }
            if stop {
                return Ok(());
            }
            std::mem::swap(&mut level, &mut next);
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
    /// `query` via level-by-level BFS, tightening `level_best` only at depth
    /// boundaries so visit counts remain invariant under child permutation and
    /// reflection.
    pub(crate) fn min_overlapping_item_budgeted(
        &self,
        query: &Rect,
        budget: &mut usize,
    ) -> Result<Option<usize>, ()> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let mut level_best = usize::MAX;
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            if !charge_steps(budget, level.len()) {
                return Err(());
            }
            next.clear();
            let mut next_best = level_best;
            for &idx in &level {
                let node = &self.nodes[idx];
                if node.min_item >= level_best || !node.bbox.overlaps(query) {
                    continue;
                }
                match node.kind {
                    RectBvhKind::Leaf { len, .. } => {
                        if !charge_steps(budget, (len as usize).saturating_sub(1)) {
                            return Err(());
                        }
                        next_best = next_best.min(node.min_item);
                    }
                    RectBvhKind::Branch {
                        child_start,
                        child_len,
                    } => {
                        next.extend_from_slice(
                            &self.child_pool
                                [child_start as usize..(child_start + child_len) as usize],
                        );
                    }
                }
            }
            level_best = next_best;
            std::mem::swap(&mut level, &mut next);
        }
        Ok((level_best != usize::MAX).then_some(level_best))
    }

    /// Returns `Ok(true)` iff any stored rectangle strictly overlapping `query`
    /// has minimum side length (`min(width, height)`) `>= min_span`, using
    /// level-by-level BFS so visit counts remain invariant across rotations and
    /// reflections.
    pub(crate) fn any_overlapping_with_min_span_budgeted(
        &self,
        query: &Rect,
        min_span: u64,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            if !charge_steps(budget, level.len()) {
                return Err(());
            }
            next.clear();
            let mut found = false;
            for &idx in &level {
                let node = &self.nodes[idx];
                if node.max_min_span < min_span || !node.bbox.overlaps(query) {
                    continue;
                }
                match node.kind {
                    RectBvhKind::Leaf { .. } => {
                        found = true;
                    }
                    RectBvhKind::Branch {
                        child_start,
                        child_len,
                    } => {
                        next.extend_from_slice(
                            &self.child_pool
                                [child_start as usize..(child_start + child_len) as usize],
                        );
                    }
                }
            }
            if found {
                return Ok(true);
            }
            std::mem::swap(&mut level, &mut next);
        }
        Ok(false)
    }
}

/// Compact static 2D BVH over exact doubled-integer pin-exit points `(x2, y2)`
/// for `O(log P)` closed-box pin exclusion and per-piece pin collection.
pub(crate) struct ExactPointBvh {
    nodes: Vec<ExactPointNode>,
}

struct ExactPointNode {
    x0: i128,
    y0: i128,
    x1: i128,
    y1: i128,
    kind: PointBvhKind,
}

impl ExactPointBvh {
    pub(crate) fn build(points: &[(i128, i128)]) -> Self {
        let mut items: Vec<((i128, i128), usize)> = points
            .iter()
            .copied()
            .enumerate()
            .map(|(i, pt)| (pt, i))
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [((i128, i128), usize)],
        nodes: &mut Vec<ExactPointNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (px, py) = items[0].0;
            let idx = nodes.len();
            nodes.push(ExactPointNode {
                x0: px,
                y0: py,
                x1: px,
                y1: py,
                kind: PointBvhKind::Leaf(items[0].1),
            });
            return idx;
        }
        let (mut x0, mut y0, mut x1, mut y1) =
            (items[0].0.0, items[0].0.1, items[0].0.0, items[0].0.1);
        for &((px, py), _) in &items[1..] {
            x0 = x0.min(px);
            y0 = y0.min(py);
            x1 = x1.max(px);
            y1 = y1.max(py);
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x { a.0.0 } else { a.0.1 };
            let kb = if split_x { b.0.0 } else { b.0.1 };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(ExactPointNode {
            x0,
            y0,
            x1,
            y1,
            kind: PointBvhKind::Branch { left: 0, right: 0 },
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].kind = PointBvhKind::Branch { left, right };
        idx
    }

    fn touches_rect(n: &ExactPointNode, r: &Rect) -> bool {
        let rx0 = 2 * i128::from(r.x0);
        let ry0 = 2 * i128::from(r.y0);
        let rx1 = 2 * i128::from(r.x1);
        let ry1 = 2 * i128::from(r.y1);
        n.x0 <= rx1 && rx0 <= n.x1 && n.y0 <= ry1 && ry0 <= n.y1
    }

    /// Returns `Ok(true)` if any stored doubled-integer point lies in exact
    /// closed `Rect` `r`, charging every visited node to `budget`.
    pub(crate) fn any_in_closed_rect_budgeted(
        &self,
        r: &Rect,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_step(budget) {
                return Err(());
            }
            let node = &self.nodes[idx];
            if !Self::touches_rect(node, r) {
                continue;
            }
            match node.kind {
                PointBvhKind::Leaf(_) => return Ok(true),
                PointBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(false)
    }

    /// Collects all item indices whose doubled-integer point lies in exact
    /// closed `Rect` `r`.
    #[cfg(test)]
    pub(crate) fn collect_in_closed_rect(&self, r: &Rect, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if !Self::touches_rect(node, r) {
                continue;
            }
            match node.kind {
                PointBvhKind::Leaf(item) => out.push(item),
                PointBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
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
}

impl DualTreeClusterer<'_> {
    fn join_nodes(
        &mut self,
        a: usize,
        b: usize,
        da: usize,
        db: usize,
        visit_budget: &mut usize,
    ) -> Result<(), ()> {
        if !charge_step(visit_budget) {
            return Err(());
        }
        let ra = resolve_cluster_root(&mut self.arrays, &mut self.node_root, a);
        let rb = resolve_cluster_root(&mut self.arrays, &mut self.node_root, b);
        if ra != usize::MAX && ra == rb {
            return Ok(());
        }
        if !self.bvh.nodes[a]
            .bbox
            .distance(&self.bvh.nodes[b].bbox)
            .is_some_and(|d| d <= self.gap_f64)
        {
            return Ok(());
        }
        match (&self.bvh.nodes[a].kind, &self.bvh.nodes[b].kind) {
            (&RectBvhKind::Leaf { start: sa, .. }, &RectBvhKind::Leaf { start: sb, .. }) => {
                let u = self.bvh.leaf_items[sa as usize].1;
                let v = self.bvh.leaf_items[sb as usize].1;
                self.arrays.union(u, v);
                let r = self.arrays.find(u);
                self.node_root[a] = r;
                self.node_root[b] = r;
            }
            (
                &RectBvhKind::Branch {
                    child_start,
                    child_len,
                },
                &RectBvhKind::Leaf { .. },
            ) => {
                let children =
                    &self.bvh.child_pool[child_start as usize..(child_start + child_len) as usize];
                for &c in children {
                    self.join_nodes(c, b, da + 1, db, visit_budget)?;
                }
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, a, children);
            }
            (
                &RectBvhKind::Leaf { .. },
                &RectBvhKind::Branch {
                    child_start,
                    child_len,
                },
            ) => {
                let children =
                    &self.bvh.child_pool[child_start as usize..(child_start + child_len) as usize];
                for &c in children {
                    self.join_nodes(a, c, da, db + 1, visit_budget)?;
                }
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, b, children);
            }
            (
                &RectBvhKind::Branch {
                    child_start: sa,
                    child_len: la,
                },
                &RectBvhKind::Branch {
                    child_start: sb,
                    child_len: lb,
                },
            ) => {
                let ca = &self.bvh.child_pool[sa as usize..(sa + la) as usize];
                let cb = &self.bvh.child_pool[sb as usize..(sb + lb) as usize];
                match da.cmp(&db) {
                    std::cmp::Ordering::Less => {
                        for &c in ca {
                            self.join_nodes(c, b, da + 1, db, visit_budget)?;
                        }
                        update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, a, ca);
                    }
                    std::cmp::Ordering::Greater => {
                        for &c in cb {
                            self.join_nodes(a, c, da, db + 1, visit_budget)?;
                        }
                        update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, b, cb);
                    }
                    std::cmp::Ordering::Equal => {
                        for &xa in ca {
                            for &xb in cb {
                                self.join_nodes(xa, xb, da + 1, db + 1, visit_budget)?;
                            }
                        }
                        update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, a, ca);
                        update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, b, cb);
                    }
                }
            }
        }
        Ok(())
    }

    fn cluster_node(
        &mut self,
        idx: usize,
        depth: usize,
        visit_budget: &mut usize,
    ) -> Result<(), ()> {
        match self.bvh.nodes[idx].kind {
            RectBvhKind::Leaf { start, len } => {
                let slice = &self.bvh.leaf_items[start as usize..(start + len) as usize];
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
            }
            RectBvhKind::Branch {
                child_start,
                child_len,
            } => {
                let children =
                    &self.bvh.child_pool[child_start as usize..(child_start + child_len) as usize];
                for &c in children {
                    self.cluster_node(c, depth + 1, visit_budget)?;
                }
                for i in 0..children.len() {
                    for j in (i + 1)..children.len() {
                        self.join_nodes(
                            children[i],
                            children[j],
                            depth + 1,
                            depth + 1,
                            visit_budget,
                        )?;
                    }
                }
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, idx, children);
                Ok(())
            }
        }
    }
}

/// Clusters `rects` into connected components under Euclidean rectangle
/// distance `<= gap as f64` using a bottom-up dual-tree self-join over a
/// balanced 2D `RectBvh` with lazy union-find root propagation:
/// - subtrees whose bounding boxes have Euclidean distance `> gap as f64` are
///   pruned in `O(1)` (exact for all `i64` `gap >= 0` because `Rect::distance`
///   is monotone under rectangle containment);
/// - subtrees whose leaves already share a single cluster root prune any
///   cross-join against a subtree with the same root in `O(1)`.
///
/// Validates `rect.checked_grown(gap, gap)` on every rectangle up front
/// (preserving `Overflow` / `Value` errors) and charges every dual-tree node
/// pair visit to `visit_budget`, returning `Ok(None)` iff `visit_budget` is
/// exhausted.
pub(crate) fn cluster_rects_within_gap(
    rects: &[Rect],
    gap: i64,
    visit_budget: &mut usize,
) -> Result<Option<Sets>, Raised> {
    cluster_rects_within_gap_with_builder(rects, gap, visit_budget, RectBvh::build)
}

fn cluster_rects_within_gap_with_builder(
    rects: &[Rect],
    gap: i64,
    visit_budget: &mut usize,
    build_bvh: impl FnOnce(Vec<(Rect, usize)>) -> RectBvh,
) -> Result<Option<Sets>, Raised> {
    let mut arrays = Sets::default();
    for _ in rects {
        arrays.add();
    }
    if rects.is_empty() {
        return Ok(Some(arrays));
    }
    for rect in rects {
        rect.checked_grown(gap, gap)
            .ok_or_else(|| Raised::Overflow(PAST_64_BITS.to_string()))?
            .map_err(|empty| Raised::Value(empty.to_string()))?;
    }
    if gap < 0 || rects.len() == 1 {
        return Ok(Some(arrays));
    }
    // Every internal node of the `n`-leaf BVH initiates one charged sibling
    // join, so clustering requires at least `n - 1` visits.
    if *visit_budget < rects.len() - 1 {
        *visit_budget = 0;
        return Ok(None);
    }
    let bvh = build_bvh(
        rects
            .iter()
            .copied()
            .enumerate()
            .map(|(i, r)| (r, i))
            .collect(),
    );
    let node_root: Vec<usize> = bvh
        .nodes
        .iter()
        .map(|node| match node.kind {
            RectBvhKind::Leaf { start, len: 1 } => bvh.leaf_items[start as usize].1,
            RectBvhKind::Leaf { .. } | RectBvhKind::Branch { .. } => usize::MAX,
        })
        .collect();
    let mut clusterer = DualTreeClusterer {
        bvh: &bvh,
        gap_f64: gap as f64,
        arrays,
        node_root,
    };
    if clusterer.cluster_node(0, 0, visit_budget).is_err() {
        return Ok(None);
    }
    Ok(Some(clusterer.arrays))
}

/// Exact `u128` piece-union containment check: returns `Ok(Some(piece_idx))`
/// iff `bound` lies wholly inside the exact rectilinear union of a single
/// connected metal piece `piece_idx` on the layer (never bridging across empty
/// space, a notch, a hole, or a second piece), charging BVH node visits to
/// `visit_budget` and returning `Err(())` iff `visit_budget` is exhausted.
pub(crate) fn single_piece_containment_budgeted(
    bound: Rect,
    layer_shape_bvh: &RectBvh,
    shape_to_piece: &[usize],
    visit_budget: &mut usize,
) -> Result<Option<usize>, ()> {
    struct State {
        target_piece: Option<usize>,
        multi_piece: bool,
        whole_single_shape: bool,
        clipped: Vec<Rect>,
    }
    let mut state = State {
        target_piece: None,
        multi_piece: false,
        whole_single_shape: false,
        clipped: Vec::new(),
    };
    layer_shape_bvh.for_each_overlapping_budgeted(
        &bound,
        visit_budget,
        &mut state,
        |_, _| false,
        |state, shape_rect, shape_idx, _, _| {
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
                state.clipped.push(inter);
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
