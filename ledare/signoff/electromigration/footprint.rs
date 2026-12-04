// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact cut-array footprinting before meshing: spatial indexing, exact
//! `u128` rectilinear union area, and the four soundness checks verifying that
//! replacing a compact cut array's individual cuts with its bounding-box
//! footprint on a wire layer preserves piece containment, obstacle
//! disjointness, exact doubled-integer closed pin-exit exclusion, and `L_∞`
//! distance cover.

use geometry::Rect;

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

/// Reason a budgeted stamped overlap query stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlapBudgetExceeded {
    Visits,
    Pairs,
}

/// Compact static 2D BVH over exact `i64` rectangles (`(Rect, item, tag)`),
/// storing each subtree's uniform `tag` (`usize::MAX` when mixed) so queries
/// can prune already-visited pieces or already-merged terminals in `O(1)`,
/// using `i128` midpoints to avoid overflow and explicit heap stacks in queries
/// so queries never recurse.
pub(crate) struct RectBvh {
    nodes: Vec<RectBvhNode>,
}

enum RectBvhKind {
    Leaf { item: usize, tag: usize },
    Branch { left: usize, right: usize },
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
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [(Rect, usize, usize)],
        nodes: &mut Vec<RectBvhNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, item, tag) = items[0];
            let idx = nodes.len();
            nodes.push(RectBvhNode {
                bbox,
                uniform_tag: tag,
                min_item: item,
                max_min_span: rect_min_span_u64(&bbox),
                kind: RectBvhKind::Leaf { item, tag },
            });
            return idx;
        }
        let mut bbox = items[0].0;
        for &(r, _, _) in &items[1..] {
            bbox = bbox.union(&r);
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                i128::from(a.0.x0) + i128::from(a.0.x1)
            } else {
                i128::from(a.0.y0) + i128::from(a.0.y1)
            };
            let kb = if split_x {
                i128::from(b.0.x0) + i128::from(b.0.x1)
            } else {
                i128::from(b.0.y0) + i128::from(b.0.y1)
            };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(RectBvhNode {
            bbox,
            uniform_tag: usize::MAX,
            min_item: usize::MAX,
            max_min_span: 0,
            kind: RectBvhKind::Branch { left: 0, right: 0 },
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        let lt = nodes[left].uniform_tag;
        let rt = nodes[right].uniform_tag;
        nodes[idx].uniform_tag = if lt != usize::MAX && lt == rt {
            lt
        } else {
            usize::MAX
        };
        nodes[idx].min_item = nodes[left].min_item.min(nodes[right].min_item);
        nodes[idx].max_min_span = nodes[left].max_min_span.max(nodes[right].max_min_span);
        nodes[idx].kind = RectBvhKind::Branch { left, right };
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
            RectBvhKind::Leaf { item, .. } => {
                if !charge_step(pairs_left) {
                    return Err(OverlapBudgetExceeded::Pairs);
                }
                node_stamped[idx] = stamp;
                out.push(item);
            }
            RectBvhKind::Branch { left, right } => {
                self.collect_stamped_node(
                    left,
                    query,
                    stamp,
                    node_stamped,
                    visits_left,
                    pairs_left,
                    out,
                )?;
                self.collect_stamped_node(
                    right,
                    query,
                    stamp,
                    node_stamped,
                    visits_left,
                    pairs_left,
                    out,
                )?;
                if node_stamped[left] == stamp && node_stamped[right] == stamp {
                    node_stamped[idx] = stamp;
                }
            }
        }
        Ok(())
    }

    /// Collects every stored `item` whose rectangle strictly overlaps `query`
    /// without duplicates for `stamp`, pruning any subtree already completely
    /// collected for `stamp` in `O(1)` and propagating `stamp` upward once both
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

    /// Visits stored `(rect, item, tag)` strictly overlapping `query` while
    /// charging every visited BVH node to `budget`, pruning any subtree whose
    /// uniform tag satisfies `prune_tag`. Returns `Err(())` iff `budget` is
    /// exhausted.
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
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_step(budget) {
                return Err(());
            }
            let node = &self.nodes[idx];
            if node.uniform_tag != usize::MAX && prune_tag(ctx, node.uniform_tag) {
                continue;
            }
            if !node.bbox.overlaps(query) {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { item, tag } => {
                    if !visit(ctx, node.bbox, item, tag, budget)? {
                        return Ok(());
                    }
                }
                RectBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(())
    }

    /// Returns `Ok(true)` if any stored `(rect, item, tag)` strictly overlaps
    /// `query` and satisfies `pred`, charging every visited BVH node to
    /// `budget` and pruning any subtree whose uniform tag satisfies
    /// `prune_tag`. Returns `Err(())` iff `budget` is exhausted.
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
    /// `query`, pruning any subtree whose `min_item` is not strictly less than
    /// the best match found so far and charging every visited node to `budget`.
    pub(crate) fn min_overlapping_item_budgeted(
        &self,
        query: &Rect,
        budget: &mut usize,
    ) -> Result<Option<usize>, ()> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let mut best = usize::MAX;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_step(budget) {
                return Err(());
            }
            let node = &self.nodes[idx];
            if node.min_item >= best || !node.bbox.overlaps(query) {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { item, .. } => {
                    best = best.min(item);
                }
                RectBvhKind::Branch { left, right } => {
                    // Visit the child with the smaller `min_item` first so
                    // `best` tightens immediately.
                    if self.nodes[left].min_item <= self.nodes[right].min_item {
                        stack.push(right);
                        stack.push(left);
                    } else {
                        stack.push(left);
                        stack.push(right);
                    }
                }
            }
        }
        Ok((best != usize::MAX).then_some(best))
    }

    /// Returns `Ok(true)` iff any stored rectangle strictly overlapping `query`
    /// has minimum side length (`min(width, height)`) `>= min_span`, pruning
    /// any subtree whose `max_min_span < min_span` in `O(1)` and charging every
    /// visited node to `budget`.
    pub(crate) fn any_overlapping_with_min_span_budgeted(
        &self,
        query: &Rect,
        min_span: u64,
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
            if node.max_min_span < min_span || !node.bbox.overlaps(query) {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { .. } => return Ok(true),
                RectBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(false)
    }

    /// Collects distinct piece/owner tags (`tag`) whose stored rectangle
    /// strictly overlaps `query`, skipping any subtree whose `uniform_tag` is
    /// already stamped with `stamp` and charging every visited node and emitted
    /// tag to `visits_left` and `pairs_left`.
    pub(crate) fn collect_distinct_tags_overlapping_budgeted(
        &self,
        query: &Rect,
        stamp: usize,
        tag_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_step(visits_left) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            let node = &self.nodes[idx];
            if node.uniform_tag != usize::MAX && tag_stamped[node.uniform_tag] == stamp {
                continue;
            }
            if !node.bbox.overlaps(query) {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { tag, .. } => {
                    if tag_stamped[tag] != stamp {
                        tag_stamped[tag] = stamp;
                        if !charge_step(pairs_left) {
                            return Err(OverlapBudgetExceeded::Pairs);
                        }
                        out.push(tag);
                    }
                }
                RectBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(())
    }

    /// Collects distinct piece/owner tags (`tag`) whose stored rectangle
    /// contains doubled-integer point `(x2, y2)` in its closed box, skipping
    /// any subtree whose `uniform_tag` is already stamped with `stamp` and
    /// charging every visited node and emitted tag to `visits_left` and
    /// `pairs_left`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_distinct_tags_closed_containing_doubled_budgeted(
        &self,
        x2: i128,
        y2: i128,
        stamp: usize,
        tag_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_step(visits_left) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            let node = &self.nodes[idx];
            if node.uniform_tag != usize::MAX && tag_stamped[node.uniform_tag] == stamp {
                continue;
            }
            let b = node.bbox;
            if !(2 * i128::from(b.x0) <= x2
                && x2 <= 2 * i128::from(b.x1)
                && 2 * i128::from(b.y0) <= y2
                && y2 <= 2 * i128::from(b.y1))
            {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { tag, .. } => {
                    if tag_stamped[tag] != stamp {
                        tag_stamped[tag] = stamp;
                        if !charge_step(pairs_left) {
                            return Err(OverlapBudgetExceeded::Pairs);
                        }
                        out.push(tag);
                    }
                }
                RectBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(())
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
    left: usize,
    right: usize,
) {
    let lr = resolve_cluster_root(arrays, node_root, left);
    if lr != usize::MAX {
        let rr = resolve_cluster_root(arrays, node_root, right);
        if lr == rr {
            node_root[idx] = lr;
        }
    }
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
            (&RectBvhKind::Leaf { item: u, .. }, &RectBvhKind::Leaf { item: v, .. }) => {
                self.arrays.union(u, v);
                let r = self.arrays.find(u);
                self.node_root[a] = r;
                self.node_root[b] = r;
            }
            (&RectBvhKind::Branch { left, right }, &RectBvhKind::Leaf { .. }) => {
                self.join_nodes(left, b, da + 1, db, visit_budget)?;
                self.join_nodes(right, b, da + 1, db, visit_budget)?;
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, a, left, right);
            }
            (&RectBvhKind::Leaf { .. }, &RectBvhKind::Branch { left, right }) => {
                self.join_nodes(a, left, da, db + 1, visit_budget)?;
                self.join_nodes(a, right, da, db + 1, visit_budget)?;
                update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, b, left, right);
            }
            (
                &RectBvhKind::Branch {
                    left: al,
                    right: ar,
                },
                &RectBvhKind::Branch {
                    left: bl,
                    right: br,
                },
            ) => {
                if da <= db {
                    self.join_nodes(al, b, da + 1, db, visit_budget)?;
                    self.join_nodes(ar, b, da + 1, db, visit_budget)?;
                    update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, a, al, ar);
                } else {
                    self.join_nodes(a, bl, da, db + 1, visit_budget)?;
                    self.join_nodes(a, br, da, db + 1, visit_budget)?;
                    update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, b, bl, br);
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
        let RectBvhKind::Branch { left, right } = self.bvh.nodes[idx].kind else {
            return Ok(());
        };
        self.cluster_node(left, depth + 1, visit_budget)?;
        self.cluster_node(right, depth + 1, visit_budget)?;
        self.join_nodes(left, right, depth + 1, depth + 1, visit_budget)?;
        update_uniform_cluster_root(&mut self.arrays, &mut self.node_root, idx, left, right);
        Ok(())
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
            RectBvhKind::Leaf { item, .. } => item,
            RectBvhKind::Branch { .. } => usize::MAX,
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
