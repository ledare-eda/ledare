// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact cut-array footprinting before meshing: spatial indexing, exact
//! `u128` rectilinear union area, and the four soundness checks verifying that
//! replacing a compact cut array's individual cuts with its bounding-box
//! footprint on a wire layer preserves piece containment, obstacle
//! disjointness, `L_∞` distance cover, and the exact terminal equivalence
//! partition on the piece mesh without allocating a 2D raw `inside` grid.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use geometry::Rect;

use crate::mesh::{self, PreparedGrid};
use crate::{PAST_64_BITS, Raised, Sets};

/// Coordinate threshold (`2^52 nm`) at or beyond which half-integer pin-exit
/// coordinates can round in `f64`, causing cut-array footprinting to
/// conservatively decline footprinting.
pub(crate) const FOOTPRINT_F64_LIMIT: u64 = 1u64 << 52;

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

/// Whether `r` has any coordinate with magnitude `>= 2^52 nm`.
pub(crate) fn is_near_footprint_f64_limit_rect(r: &Rect) -> bool {
    r.x0.unsigned_abs() >= FOOTPRINT_F64_LIMIT
        || r.x1.unsigned_abs() >= FOOTPRINT_F64_LIMIT
        || r.y0.unsigned_abs() >= FOOTPRINT_F64_LIMIT
        || r.y1.unsigned_abs() >= FOOTPRINT_F64_LIMIT
}

/// Whether a pin exit point `(rounded, exact_doubled)` reaches `>= 2^52 nm`
/// (equivalently `|2 * coord| >= 2^53`) or is non-finite.
pub(crate) fn is_near_footprint_f64_limit_point(
    rounded: (f64, f64),
    exact_doubled: (i128, i128),
) -> bool {
    const DOUBLED_LIMIT: u128 = (FOOTPRINT_F64_LIMIT as u128) << 1;
    let limit_f64 = FOOTPRINT_F64_LIMIT as f64;
    !rounded.0.is_finite()
        || !rounded.1.is_finite()
        || rounded.0.abs() >= limit_f64
        || rounded.1.abs() >= limit_f64
        || exact_doubled.0.unsigned_abs() >= DOUBLED_LIMIT
        || exact_doubled.1.unsigned_abs() >= DOUBLED_LIMIT
}

/// Whether `closed(r)` in `f64` contains `(px, py)`.
pub(crate) fn closed_contains_f64(r: &Rect, px: f64, py: f64) -> bool {
    r.x0 as f64 <= px && px <= r.x1 as f64 && r.y0 as f64 <= py && py <= r.y1 as f64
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

/// Maximum BVH/overlap operations permitted inside one `partition_on_grid` call
/// before terminal-partition verification conservatively falls back to raw
/// meshing.
pub(crate) const MAX_PARTITION_STEPS: usize = 2_000_000;

/// Canonical terminal equivalence partition over `T_P`:
/// - `roots[t]` is the minimum terminal index in `t`'s equivalence class;
/// - `present[t]` is whether terminal `t` hits at least one mesh cell (so a
///   missing pin exit never compares equal to a present singleton exit).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TerminalPartition {
    pub(crate) roots: Vec<usize>,
    pub(crate) present: Vec<bool>,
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
    Leaf(usize),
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

    /// Returns `Ok(true)` if any stored `(rect, item)` contains `(px, py)` in
    /// closed `f64` coordinates (`closed_contains_f64`) and satisfies `pred`,
    /// pruning any subtree whose uniform tag satisfies `prune_tag` and charging
    /// every visited node to `budget`.
    pub(crate) fn any_closed_contains_f64_budgeted(
        &self,
        px: f64,
        py: f64,
        budget: &mut usize,
        mut prune_tag: impl FnMut(usize) -> bool,
        mut pred: impl FnMut(Rect, usize) -> bool,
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
            if node.uniform_tag != usize::MAX && prune_tag(node.uniform_tag) {
                continue;
            }
            if !closed_contains_f64(&node.bbox, px, py) {
                continue;
            }
            match node.kind {
                RectBvhKind::Leaf { item, .. } => {
                    if pred(node.bbox, item) {
                        return Ok(true);
                    }
                }
                RectBvhKind::Branch { left, right } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        Ok(false)
    }
}

/// Compact static 2D BVH over `f64` pin-exit points `(px, py)` for `O(log P)`
/// closed-box pin exclusion and per-piece pin collection.
pub(crate) struct PointBvh {
    nodes: Vec<PointBvhNode>,
}

struct PointBvhNode {
    bbox: [f64; 4],
    kind: PointBvhKind,
}

impl PointBvh {
    pub(crate) fn build(points: &[(f64, f64)]) -> Self {
        let mut items: Vec<((f64, f64), usize)> = points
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
        items: &mut [((f64, f64), usize)],
        nodes: &mut Vec<PointBvhNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (px, py) = items[0].0;
            let idx = nodes.len();
            nodes.push(PointBvhNode {
                bbox: [px, py, px, py],
                kind: PointBvhKind::Leaf(items[0].1),
            });
            return idx;
        }
        let mut bbox = [items[0].0.0, items[0].0.1, items[0].0.0, items[0].0.1];
        for &((px, py), _) in &items[1..] {
            bbox[0] = bbox[0].min(px);
            bbox[1] = bbox[1].min(py);
            bbox[2] = bbox[2].max(px);
            bbox[3] = bbox[3].max(py);
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x { a.0.0 } else { a.0.1 };
            let kb = if split_x { b.0.0 } else { b.0.1 };
            ka.total_cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(PointBvhNode {
            bbox,
            kind: PointBvhKind::Branch { left: 0, right: 0 },
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].kind = PointBvhKind::Branch { left, right };
        idx
    }

    fn touches(a: &[f64; 4], b: &[f64; 4]) -> bool {
        a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
    }

    /// Returns `Ok(true)` if any stored point lies in closed `f64` box
    /// `[x0, y0, x1, y1]`, charging every visited node to `budget`.
    pub(crate) fn any_in_closed_box_budgeted(
        &self,
        query: &[f64; 4],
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
            if !Self::touches(&node.bbox, query) {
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

    /// Collects all item indices whose point lies in closed `f64` box
    /// `[x0, y0, x1, y1]`, charging every visited node to `budget`.
    pub(crate) fn collect_in_closed_box_budgeted(
        &self,
        query: &[f64; 4],
        budget: &mut usize,
        out: &mut Vec<usize>,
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
            if !Self::touches(&node.bbox, query) {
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
        Ok(())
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

/// Exact cell edge formula matching `mesh::emit_block_cells_and_internal_faces`.
#[inline]
fn sub_edge(base: f64, span: f64, idx: usize, count: usize) -> f64 {
    base + span * idx as f64 / count as f64
}

/// Exact range of sub-cell indices `s in 0..count` such that
/// `sub_edge(base, span, s, count) <= val && val <= sub_edge(base, span, s + 1, count)`.
fn cell_range_closed(base: f64, span: f64, count: usize, val: f64) -> Range<usize> {
    let mut lo = 0usize;
    let mut hi = count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if sub_edge(base, span, mid + 1, count) < val {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let start = lo;
    let mut end = start;
    let mut hi = count;
    while end < hi {
        let mid = end + (hi - end) / 2;
        if sub_edge(base, span, mid, count) <= val {
            end = mid + 1;
        } else {
            hi = mid;
        }
    }
    start..end
}

/// Exact range of sub-cell indices `s in 0..count` such that
/// `sub_edge(base, span, s, count) < v1 && v0 < sub_edge(base, span, s + 1, count)`.
fn cell_range_open(base: f64, span: f64, count: usize, v0: f64, v1: f64) -> Range<usize> {
    let mut lo = 0usize;
    let mut hi = count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if sub_edge(base, span, mid + 1, count) <= v0 {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let start = lo;
    let mut end = start;
    let mut hi = count;
    while end < hi {
        let mid = end + (hi - end) / 2;
        if sub_edge(base, span, mid, count) < v1 {
            end = mid + 1;
        } else {
            hi = mid;
        }
    }
    start..end
}

/// How block membership (`inside(i, j)`) is queried for `partition_on_grid`:
/// directly from `PreparedGrid::inside` for `M_fp`, or on-demand via
/// `RectBvh` (without ever allocating a 2D `inside` grid) for `M_raw`.
enum InsideLookup<'a> {
    Prepared(&'a PreparedGrid),
    PieceBvh {
        layer_shape_bvh: &'a RectBvh,
        shape_to_piece: &'a [usize],
        piece_idx: usize,
    },
}

impl InsideLookup<'_> {
    fn is_inside_budgeted(
        &self,
        i: usize,
        j: usize,
        xs: &[f64],
        ys: &[f64],
        step_budget: &mut usize,
    ) -> Result<bool, ()> {
        match *self {
            Self::Prepared(prepared) => {
                if !charge_step(step_budget) {
                    return Err(());
                }
                Ok(prepared.inside[i * prepared.rows + j])
            }
            Self::PieceBvh {
                layer_shape_bvh,
                shape_to_piece,
                piece_idx,
            } => {
                let (x0, x1) = (xs[i], xs[i + 1]);
                let (y0, y1) = (ys[j], ys[j + 1]);
                let query = Rect {
                    x0: x0.floor() as i64,
                    y0: y0.floor() as i64,
                    x1: x1.ceil() as i64,
                    y1: y1.ceil() as i64,
                };
                let columns = xs.len() - 1;
                let rows = ys.len() - 1;
                layer_shape_bvh.any_overlapping_budgeted(
                    &query,
                    step_budget,
                    |tag| tag != piece_idx,
                    |r, si, _| {
                        if shape_to_piece[si] != piece_idx {
                            return false;
                        }
                        let i0 = mesh::searchsorted(xs, r.x0 as f64, false);
                        let i1 = mesh::searchsorted(xs, r.x1 as f64, false).min(columns);
                        let j0 = mesh::searchsorted(ys, r.y0 as f64, false);
                        let j1 = mesh::searchsorted(ys, r.y1 as f64, false).min(rows);
                        i0 <= i && i < i1 && j0 <= j && j < j1
                    },
                )
            }
        }
    }

    fn overlaps_piece_budgeted(
        &self,
        rect: &Rect,
        layer_shape_bvh: &RectBvh,
        shape_to_piece: &[usize],
        piece_idx: usize,
        step_budget: &mut usize,
    ) -> Result<bool, ()> {
        let _ = self;
        layer_shape_bvh.any_overlapping_budgeted(
            rect,
            step_budget,
            |tag| tag != piece_idx,
            |_, si, _| shape_to_piece[si] == piece_idx,
        )
    }
}

/// One attached cut array on a piece passed to terminal-partition verification.
///
/// When `proven_disjoint` is `true` (the array already passed whole-piece
/// containment and symmetric obstacle disjointness against every other cut and
/// candidate footprint on the layer), it is guaranteed to overlap the piece and
/// cannot overlap any other attached array: the cut-to-cut pass skips it
/// completely, while the pin-to-cut pass still retains it (indexing its single
/// `bound` and checking its exact `rects` whenever a pin block overlaps
/// `bound`).
pub(crate) struct AttachedTerminal {
    pub(crate) rects: Vec<Rect>,
    pub(crate) bound: Rect,
    pub(crate) proven_disjoint: bool,
}

impl AttachedTerminal {
    pub(crate) fn from_rects(rects: Vec<Rect>, proven_disjoint: bool) -> Self {
        let bound = Rect::bounding(rects.iter().copied()).expect("attached terminal has cuts");
        Self {
            rects,
            bound,
            proven_disjoint,
        }
    }
}

/// Exact unconditional lower bound on the budget steps `partition_on_grid`
/// must charge for `pins` and `attached_cuts` alone (terminal collection,
/// cut-to-cut pass, and outer pin scan), independent of grid lines.
fn min_partition_steps(num_pins: usize, attached_cuts: &[AttachedTerminal]) -> usize {
    attached_cuts
        .iter()
        .map(|t| {
            if t.proven_disjoint {
                1
            } else {
                t.rects.len().saturating_mul(3)
            }
        })
        .fold(num_pins, usize::saturating_add)
}

#[allow(clippy::too_many_arguments)]
fn partition_cut_to_cut(
    num_pins: usize,
    attached_cuts: &[AttachedTerminal],
    cut_cut_items: Vec<(Rect, usize, usize)>,
    inside: &InsideLookup<'_>,
    layer_shape_bvh: &RectBvh,
    shape_to_piece: &[usize],
    piece_idx: usize,
    uf: &mut Sets,
    step_budget: &mut usize,
) -> Option<()> {
    if cut_cut_items.is_empty() {
        return Some(());
    }
    if *step_budget < cut_cut_items.len().saturating_mul(2) {
        *step_budget = 0;
        return None;
    }
    let cut_cut_bvh = RectBvh::build_tagged(cut_cut_items);
    for (ai, attached) in attached_cuts.iter().enumerate() {
        if attached.proven_disjoint {
            continue;
        }
        let term_a = num_pins + ai;
        for &ra in &attached.rects {
            if !charge_step(step_budget) {
                return None;
            }
            cut_cut_bvh
                .for_each_overlapping_budgeted(
                    &ra,
                    step_budget,
                    uf,
                    |uf, tag| tag <= term_a || uf.find(tag) == uf.find(term_a),
                    |uf, rb, term_b, _, budget| {
                        if term_b > term_a
                            && uf.find(term_a) != uf.find(term_b)
                            && let Some(inter) = rect_intersection(&ra, &rb)
                            && inside.overlaps_piece_budgeted(
                                &inter,
                                layer_shape_bvh,
                                shape_to_piece,
                                piece_idx,
                                budget,
                            )?
                        {
                            uf.union(term_a, term_b);
                        }
                        Ok(true)
                    },
                )
                .ok()?;
        }
    }
    Some(())
}

type PinBox = (usize, usize, usize, usize);

struct BlockPinsPartition {
    dedup_boxes: Vec<(PinBox, usize)>,
    pin_box_bvh: Option<RectBvh>,
}

#[allow(clippy::too_many_arguments)]
fn partition_block_pins(
    pins: &[(f64, f64)],
    block_pins: &[usize],
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    p: usize,
    q: usize,
    uf: &mut Sets,
    present: &mut [bool],
    step_budget: &mut usize,
) -> Option<BlockPinsPartition> {
    let mut box_rep: HashMap<PinBox, usize> = HashMap::new();
    let mut dedup_boxes: Vec<(PinBox, usize)> = Vec::new();
    let mut max_box_cells = 0usize;
    for &pi in block_pins {
        if !charge_step(step_budget) {
            return None;
        }
        let (px, py) = pins[pi];
        let sr = cell_range_closed(x, w, p, px);
        let tr = cell_range_closed(y, h, q, py);
        if sr.is_empty() || tr.is_empty() {
            continue;
        }
        present[pi] = true;
        let key = (sr.start, sr.end, tr.start, tr.end);
        if let Some(&rep) = box_rep.get(&key) {
            uf.union(rep, pi);
        } else {
            box_rep.insert(key, pi);
            dedup_boxes.push((key, pi));
            let cells = (sr.end - sr.start).saturating_mul(tr.end - tr.start);
            max_box_cells = max_box_cells.max(cells);
        }
    }
    let mut pin_box_bvh: Option<RectBvh> = None;
    if dedup_boxes.len() > 1 {
        if max_box_cells <= 16 {
            let mut cell_owner: HashMap<(usize, usize), usize> = HashMap::new();
            for &((s0, s1, t0, t1), rep) in &dedup_boxes {
                for s in s0..s1 {
                    for t in t0..t1 {
                        if !charge_step(step_budget) {
                            return None;
                        }
                        if let Some(&prev) = cell_owner.get(&(s, t)) {
                            uf.union(prev, rep);
                        } else {
                            cell_owner.insert((s, t), rep);
                        }
                    }
                }
            }
        } else {
            if *step_budget < dedup_boxes.len() {
                *step_budget = 0;
                return None;
            }
            let items: Vec<(Rect, usize, usize)> = dedup_boxes
                .iter()
                .map(|&((s0, s1, t0, t1), rep)| {
                    (
                        Rect::new(s0 as i64, t0 as i64, s1 as i64, t1 as i64),
                        rep,
                        rep,
                    )
                })
                .collect();
            let bvh = RectBvh::build_tagged(items);
            for &((s0, s1, t0, t1), rep_a) in &dedup_boxes {
                let qr = Rect::new(s0 as i64, t0 as i64, s1 as i64, t1 as i64);
                bvh.for_each_overlapping_budgeted(
                    &qr,
                    step_budget,
                    uf,
                    |uf, rep_b| rep_b <= rep_a || uf.find(rep_b) == uf.find(rep_a),
                    |uf, _, rep_b, _, _| {
                        if rep_b > rep_a {
                            uf.union(rep_a, rep_b);
                        }
                        Ok(true)
                    },
                )
                .ok()?;
            }
            pin_box_bvh = Some(bvh);
        }
    }
    Some(BlockPinsPartition {
        dedup_boxes,
        pin_box_bvh,
    })
}

#[allow(clippy::too_many_arguments)]
fn partition_block_pin_cuts(
    attached_cuts: &[AttachedTerminal],
    pin_cut_bvh: &RectBvh,
    x: f64,
    x_hi: f64,
    y: f64,
    y_hi: f64,
    p: usize,
    q: usize,
    dedup_boxes: &[(PinBox, usize)],
    pin_box_bvh: &mut Option<RectBvh>,
    uf: &mut Sets,
    step_budget: &mut usize,
) -> Option<()> {
    let (w, h) = (x_hi - x, y_hi - y);
    let block_query = Rect {
        x0: x.floor() as i64,
        y0: y.floor() as i64,
        x1: x_hi.ceil() as i64,
        y1: y_hi.ceil() as i64,
    };
    let mut full_block_cut_rep: Option<usize> = None;
    let mut partial_cuts: Vec<(Rect, usize)> = Vec::new();
    let mut cut_state = (&mut *uf, &mut full_block_cut_rep, &mut partial_cuts);
    let record_cut_in_block = |uf: &mut Sets,
                               full_rep: &mut Option<usize>,
                               partial: &mut Vec<(Rect, usize)>,
                               cut_rect: Rect,
                               cut_term: usize| {
        let (cx0, cy0, cx1, cy1) = (
            cut_rect.x0 as f64,
            cut_rect.y0 as f64,
            cut_rect.x1 as f64,
            cut_rect.y1 as f64,
        );
        if !(x < cx1 && cx0 < x_hi && y < cy1 && cy0 < y_hi) {
            return;
        }
        let cs = cell_range_open(x, w, p, cx0, cx1);
        let ct = cell_range_open(y, h, q, cy0, cy1);
        if cs.is_empty() || ct.is_empty() {
            return;
        }
        if cs.start == 0 && cs.end == p && ct.start == 0 && ct.end == q {
            match *full_rep {
                None => *full_rep = Some(cut_term),
                Some(rep) => uf.union(rep, cut_term),
            }
        } else {
            partial.push((
                Rect::new(
                    cs.start as i64,
                    ct.start as i64,
                    cs.end as i64,
                    ct.end as i64,
                ),
                cut_term,
            ));
        }
    };
    pin_cut_bvh
        .for_each_overlapping_budgeted(
            &block_query,
            step_budget,
            &mut cut_state,
            |(uf, full_rep, _), tag| full_rep.is_some_and(|rep| uf.find(rep) == uf.find(tag)),
            |(uf, full_rep, partial), leaf_rect, item, cut_term, budget| {
                if item == usize::MAX {
                    record_cut_in_block(uf, full_rep, partial, leaf_rect, cut_term);
                } else {
                    for &r in &attached_cuts[item].rects {
                        if !charge_step(budget) {
                            return Err(());
                        }
                        if r.overlaps(&block_query) {
                            record_cut_in_block(uf, full_rep, partial, r, cut_term);
                        }
                    }
                }
                Ok(true)
            },
        )
        .ok()?;

    if let Some(cut_rep) = full_block_cut_rep {
        for &(_, pin_rep) in dedup_boxes {
            if !charge_step(step_budget) {
                return None;
            }
            uf.union(cut_rep, pin_rep);
        }
    }
    if partial_cuts.is_empty() {
        return Some(());
    }
    if dedup_boxes.len() <= 16 {
        for (cr, cut_term) in partial_cuts {
            for &((s0, s1, t0, t1), pin_rep) in dedup_boxes {
                if !charge_step(step_budget) {
                    return None;
                }
                let pr = Rect::new(s0 as i64, t0 as i64, s1 as i64, t1 as i64);
                if cr.overlaps(&pr) {
                    uf.union(cut_term, pin_rep);
                }
            }
        }
    } else {
        if *step_budget < partial_cuts.len() {
            *step_budget = 0;
            return None;
        }
        let bvh = pin_box_bvh.get_or_insert_with(|| {
            let items: Vec<(Rect, usize, usize)> = dedup_boxes
                .iter()
                .map(|&((s0, s1, t0, t1), rep)| {
                    (
                        Rect::new(s0 as i64, t0 as i64, s1 as i64, t1 as i64),
                        rep,
                        rep,
                    )
                })
                .collect();
            RectBvh::build_tagged(items)
        });
        for (cr, cut_term) in partial_cuts {
            bvh.for_each_overlapping_budgeted(
                &cr,
                step_budget,
                uf,
                |uf, pin_rep| uf.find(pin_rep) == uf.find(cut_term),
                |uf, _, pin_rep, _, _| {
                    uf.union(cut_term, pin_rep);
                    Ok(true)
                },
            )
            .ok()?;
        }
    }
    Some(())
}

/// Computes the canonical terminal equivalence partition (and per-terminal
/// mesh presence) over `T_P` (indices `0..pins.len()` for pin exits, followed
/// by `pins.len()..pins.len() + attached_cuts.len()` for attached cut arrays)
/// on grid `(xs, ys)` at `aspect`, without ever allocating a 2D `inside` grid
/// or iterating `p * q` cells.
///
/// Charges all overlap/BVH work to `step_budget` and returns `None` if
/// `xs`/`ys` are non-strictly-increasing, any touched block fails
/// `block_divisions`, or `step_budget` is exhausted.
#[allow(clippy::too_many_arguments)]
fn partition_on_grid(
    pins: &[(f64, f64)],
    attached_cuts: &[AttachedTerminal],
    xs: &[f64],
    ys: &[f64],
    aspect: f64,
    inside: InsideLookup<'_>,
    layer_shape_bvh: &RectBvh,
    shape_to_piece: &[usize],
    piece_idx: usize,
    step_budget: &mut usize,
) -> Option<TerminalPartition> {
    if xs.len() < 2
        || ys.len() < 2
        || xs.windows(2).any(|p| p[1] <= p[0])
        || ys.windows(2).any(|p| p[1] <= p[0])
    {
        return None;
    }
    let num_pins = pins.len();
    if *step_budget < min_partition_steps(num_pins, attached_cuts) {
        *step_budget = 0;
        return None;
    }
    let num_terms = num_pins + attached_cuts.len();
    let mut uf = Sets::default();
    for _ in 0..num_terms {
        uf.add();
    }
    let mut present = vec![false; num_terms];

    let mut cut_cut_items: Vec<(Rect, usize, usize)> = Vec::new();
    let mut pin_cut_items: Vec<(Rect, usize, usize)> = Vec::with_capacity(attached_cuts.len());
    for (ai, attached) in attached_cuts.iter().enumerate() {
        let term = num_pins + ai;
        if attached.proven_disjoint {
            if !charge_step(step_budget) {
                return None;
            }
            present[term] = true;
            pin_cut_items.push((attached.bound, ai, term));
            continue;
        }
        for &r in &attached.rects {
            if !charge_step(step_budget) {
                return None;
            }
            cut_cut_items.push((r, term, term));
            pin_cut_items.push((r, usize::MAX, term));
            if !present[term]
                && inside
                    .overlaps_piece_budgeted(
                        &r,
                        layer_shape_bvh,
                        shape_to_piece,
                        piece_idx,
                        step_budget,
                    )
                    .ok()?
            {
                present[term] = true;
            }
        }
    }

    partition_cut_to_cut(
        num_pins,
        attached_cuts,
        cut_cut_items,
        &inside,
        layer_shape_bvh,
        shape_to_piece,
        piece_idx,
        &mut uf,
        step_budget,
    )?;

    let mut pins_by_block: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (pi, &(px, py)) in pins.iter().enumerate() {
        if !charge_step(step_budget) {
            return None;
        }
        for i in mesh::mesh_ranges(px, px, xs, true) {
            for j in mesh::mesh_ranges(py, py, ys, true) {
                if inside.is_inside_budgeted(i, j, xs, ys, step_budget).ok()? {
                    pins_by_block.entry((i, j)).or_default().push(pi);
                }
            }
        }
    }

    let mut pin_cut_bvh: Option<RectBvh> = None;
    for ((i, j), block_pins) in pins_by_block {
        let (x, y) = (xs[i], ys[j]);
        let (w, h) = (xs[i + 1] - x, ys[j + 1] - y);
        let (p, q) = mesh::block_divisions(w, h, aspect)?;
        let BlockPinsPartition {
            dedup_boxes,
            mut pin_box_bvh,
        } = partition_block_pins(
            pins,
            &block_pins,
            x,
            y,
            w,
            h,
            p,
            q,
            &mut uf,
            &mut present,
            step_budget,
        )?;
        if dedup_boxes.is_empty() || (pin_cut_bvh.is_none() && pin_cut_items.is_empty()) {
            continue;
        }
        if *step_budget == 0 {
            return None;
        }
        let bvh = pin_cut_bvh
            .get_or_insert_with(|| RectBvh::build_tagged(std::mem::take(&mut pin_cut_items)));
        partition_block_pin_cuts(
            attached_cuts,
            bvh,
            x,
            xs[i + 1],
            y,
            ys[j + 1],
            p,
            q,
            &dedup_boxes,
            &mut pin_box_bvh,
            &mut uf,
            step_budget,
        )?;
    }

    Some(TerminalPartition {
        roots: (0..num_terms).map(|t| uf.find(t)).collect(),
        present,
    })
}

/// Bidirectional combined final-mesh terminal-partition equality check:
/// verifies `Π_fp == Π_raw` (both equivalence roots and per-terminal presence)
/// over all terminals `T_P` on piece `piece_idx` (every pin exit in `pins_p`
/// plus every attached cut array on `piece_idx`).
///
/// Computes `Π_fp` from `prepared_fp` first and only invokes `build_raw` and
/// `mesh::build_1d_grid_lines` to compute `Π_raw` (using local block
/// subdivisions around `pins_p` without allocating a 2D raw `inside` grid) if
/// `Π_fp` completes with at least the minimum `step_budget` required for the
/// raw pass (`build_raw` must preserve `attached_fp`'s `proven_disjoint` flags
/// and unfootprinted rectangle counts). Charges all work to the caller's shared
/// layer-wide `step_budget` and returns `false` conservatively if `MOST_LINES`
/// is exceeded, `step_budget` is exhausted, or any raw grid or block-division
/// check fails.
#[allow(clippy::too_many_arguments)]
pub(crate) fn verify_piece_terminal_partition(
    piece: &[Rect],
    pins_p: &[(f64, f64)],
    attached_fp: &[AttachedTerminal],
    build_raw: impl FnOnce() -> (Vec<AttachedTerminal>, Vec<Rect>),
    prepared_fp: &PreparedGrid,
    cell_size: f64,
    aspect: f64,
    layer_shape_bvh: &RectBvh,
    shape_to_piece: &[usize],
    piece_idx: usize,
    step_budget: &mut usize,
) -> bool {
    if pins_p.is_empty() {
        return true;
    }
    let min_pass_steps = min_partition_steps(pins_p.len(), attached_fp);
    if *step_budget < min_pass_steps.saturating_mul(2) {
        *step_budget = 0;
        return false;
    }
    let Some(pi_fp) = partition_on_grid(
        pins_p,
        attached_fp,
        &prepared_fp.xs,
        &prepared_fp.ys,
        aspect,
        InsideLookup::Prepared(prepared_fp),
        layer_shape_bvh,
        shape_to_piece,
        piece_idx,
        step_budget,
    ) else {
        return false;
    };
    if *step_budget < min_pass_steps {
        *step_budget = 0;
        return false;
    }
    let (attached_raw, raw_cuts_p) = build_raw();
    debug_assert_eq!(attached_fp.len(), attached_raw.len());
    debug_assert_eq!(
        min_pass_steps,
        min_partition_steps(pins_p.len(), &attached_raw)
    );
    let Some((xs_raw, ys_raw)) = mesh::build_1d_grid_lines(piece, &raw_cuts_p, cell_size) else {
        return false;
    };
    let Some(pi_raw) = partition_on_grid(
        pins_p,
        &attached_raw,
        &xs_raw,
        &ys_raw,
        aspect,
        InsideLookup::PieceBvh {
            layer_shape_bvh,
            shape_to_piece,
            piece_idx,
        },
        layer_shape_bvh,
        shape_to_piece,
        piece_idx,
        step_budget,
    ) else {
        return false;
    };
    pi_fp == pi_raw
}

/// Test-only helper exposing `partition_on_grid` directly on 1D lines so unit
/// tests can verify 100% parity against a brute-force full `Mesh` oracle and
/// test budget-exhaustion fallback.
#[cfg(test)]
pub(crate) fn partition_1d_for_test(
    piece: &[Rect],
    pins_p: &[(f64, f64)],
    attached_cuts: &[Vec<Rect>],
    grid_cuts: &[Rect],
    cell_size: f64,
    aspect: f64,
) -> Option<TerminalPartition> {
    partition_1d_with_budget_for_test(
        piece,
        pins_p,
        attached_cuts,
        grid_cuts,
        cell_size,
        aspect,
        MAX_PARTITION_STEPS,
    )
}

#[cfg(test)]
pub(crate) fn partition_1d_with_budget_for_test(
    piece: &[Rect],
    pins_p: &[(f64, f64)],
    attached_cuts: &[Vec<Rect>],
    grid_cuts: &[Rect],
    cell_size: f64,
    aspect: f64,
    mut step_budget: usize,
) -> Option<TerminalPartition> {
    let attached: Vec<AttachedTerminal> = attached_cuts
        .iter()
        .map(|rects| AttachedTerminal::from_rects(rects.clone(), false))
        .collect();
    let (xs, ys) = mesh::build_1d_grid_lines(piece, grid_cuts, cell_size)?;
    let layer_shape_bvh = RectBvh::build_tagged(
        piece
            .iter()
            .copied()
            .enumerate()
            .map(|(i, r)| (r, i, 0))
            .collect(),
    );
    let shape_to_piece = vec![0usize; piece.len()];
    partition_on_grid(
        pins_p,
        &attached,
        &xs,
        &ys,
        aspect,
        InsideLookup::PieceBvh {
            layer_shape_bvh: &layer_shape_bvh,
            shape_to_piece: &shape_to_piece,
            piece_idx: 0,
        },
        &layer_shape_bvh,
        &shape_to_piece,
        0,
        &mut step_budget,
    )
}

#[cfg(test)]
#[path = "footprint_tests.rs"]
mod tests;
