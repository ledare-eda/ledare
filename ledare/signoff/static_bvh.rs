// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A static `D_4`-symmetric 2D rank-partition bounding volume hierarchy,
//! [`StaticBvh`], with caller-defined node summaries and leaf payloads: the
//! electromigration check's meshing and drawn-shape indices (the crate
//! `em_network`) and the matching check's measures share it, so that a tree's
//! shape, and the order in which a query meets its leaves, are the same under
//! every rotation and reflection of the items it holds; and a tree of a
//! list's rectangles that is built once its queries pay for it
//! ([`LazyRectBvh`]), which both checks' shape lists keep.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use geometry::Rect;

#[cfg(test)]
#[path = "static_bvh_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
enum Split1dI128 {
    ExactMid(i128),
    TwoWay { lo: i128 },
}

impl Split1dI128 {
    fn from_vals(vals: &mut [i128]) -> Self {
        let n = vals.len();
        let k = n / 2;
        if n % 2 == 1 {
            let (_, m, _) = vals.select_nth_unstable(k);
            Self::ExactMid(*m)
        } else {
            let (left, hi_ref, _) = vals.select_nth_unstable(k);
            let hi = *hi_ref;
            let lo = left.iter().copied().max().expect("non-empty left half");
            if lo < hi {
                Self::TwoWay { lo }
            } else {
                Self::ExactMid(lo)
            }
        }
    }

    fn bucket(self, v: i128) -> usize {
        match self {
            Self::ExactMid(m) => {
                if v < m {
                    0
                } else if v == m {
                    1
                } else {
                    2
                }
            }
            Self::TwoWay { lo } => {
                if v <= lo {
                    0
                } else {
                    2
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Split1dF64 {
    ExactMid(f64),
    TwoWay { lo: f64 },
}

fn norm_f64_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

impl Split1dF64 {
    fn from_vals(vals: &mut [f64]) -> Self {
        let n = vals.len();
        let k = n / 2;
        if n % 2 == 1 {
            let (_, m, _) = vals.select_nth_unstable_by(k, f64::total_cmp);
            Self::ExactMid(*m)
        } else {
            let (left, hi_ref, _) = vals.select_nth_unstable_by(k, f64::total_cmp);
            let hi = *hi_ref;
            let lo = left
                .iter()
                .copied()
                .max_by(f64::total_cmp)
                .expect("non-empty left half");
            if lo.total_cmp(&hi).is_lt() {
                Self::TwoWay { lo }
            } else {
                Self::ExactMid(lo)
            }
        }
    }

    fn bucket(self, v: f64) -> usize {
        match self {
            Self::ExactMid(m) => match v.total_cmp(&m) {
                std::cmp::Ordering::Less => 0,
                std::cmp::Ordering::Equal => 1,
                std::cmp::Ordering::Greater => 2,
            },
            Self::TwoWay { lo } => {
                if !v.total_cmp(&lo).is_gt() {
                    0
                } else {
                    2
                }
            }
        }
    }
}

fn group_by_bucket<T: Copy>(
    items: &mut [T],
    bucket_of: impl Fn(&T) -> usize,
) -> ([(usize, usize); 9], usize) {
    let mut counts = [0usize; 9];
    for item in items.iter() {
        counts[bucket_of(item)] += 1;
    }
    let mut offsets = [0usize; 9];
    let mut pos = 0usize;
    let mut ranges = [(0usize, 0usize); 9];
    let mut n_ranges = 0usize;
    for b in 0..9 {
        offsets[b] = pos;
        if counts[b] > 0 {
            ranges[n_ranges] = (pos, pos + counts[b]);
            n_ranges += 1;
        }
        pos += counts[b];
    }
    let scratch: Vec<T> = items.to_vec();
    for item in scratch {
        let b = bucket_of(&item);
        items[offsets[b]] = item;
        offsets[b] += 1;
    }
    (ranges, n_ranges)
}

/// Partitions `items` by exact `D_4`-symmetric rank splits on `[cx, cy, wx, wy]`:
/// chooses the centroid axis with larger spread, splits simultaneously along
/// both axes into `<= 9` buckets on an exact spread tie (`sx == sy > 0`),
/// falls back to `[wx, wy]` when all centroids coincide, and returns `1` range
/// only when every item has an identical bounding box.
fn partition_symmetric_i128<T: Copy>(
    items: &mut [T],
    key: impl Fn(&T) -> [i128; 4],
) -> ([(usize, usize); 9], usize) {
    let k0 = key(&items[0]);
    let (mut min_cx, mut max_cx) = (k0[0], k0[0]);
    let (mut min_cy, mut max_cy) = (k0[1], k0[1]);
    let (mut min_wx, mut max_wx) = (k0[2], k0[2]);
    let (mut min_wy, mut max_wy) = (k0[3], k0[3]);
    for item in &items[1..] {
        let k = key(item);
        min_cx = min_cx.min(k[0]);
        max_cx = max_cx.max(k[0]);
        min_cy = min_cy.min(k[1]);
        max_cy = max_cy.max(k[1]);
        min_wx = min_wx.min(k[2]);
        max_wx = max_wx.max(k[2]);
        min_wy = min_wy.min(k[3]);
        max_wy = max_wy.max(k[3]);
    }
    let sx = max_cx - min_cx;
    let sy = max_cy - min_cy;
    let (ax, ay, spread_x, spread_y) = if sx > 0 || sy > 0 {
        (0usize, 1usize, sx, sy)
    } else {
        let swx = max_wx - min_wx;
        let swy = max_wy - min_wy;
        if swx == 0 && swy == 0 {
            let mut ranges = [(0usize, 0usize); 9];
            ranges[0] = (0, items.len());
            return (ranges, 1);
        }
        (2usize, 3usize, swx, swy)
    };
    if spread_x > spread_y {
        let mut vals: Vec<i128> = items.iter().map(|it| key(it)[ax]).collect();
        let split = Split1dI128::from_vals(&mut vals);
        group_by_bucket(items, |it| split.bucket(key(it)[ax]))
    } else if spread_y > spread_x {
        let mut vals: Vec<i128> = items.iter().map(|it| key(it)[ay]).collect();
        let split = Split1dI128::from_vals(&mut vals);
        group_by_bucket(items, |it| split.bucket(key(it)[ay]))
    } else {
        let mut vx: Vec<i128> = items.iter().map(|it| key(it)[ax]).collect();
        let mut vy: Vec<i128> = items.iter().map(|it| key(it)[ay]).collect();
        let split_x = Split1dI128::from_vals(&mut vx);
        let split_y = Split1dI128::from_vals(&mut vy);
        group_by_bucket(items, |it| {
            let k = key(it);
            split_x.bucket(k[ax]) * 3 + split_y.bucket(k[ay])
        })
    }
}

/// Centered `f64` analogue of [`partition_symmetric_i128`]: callers supply
/// centered coordinates `[cx, cy, wx, wy]` so reflection negates `cx`/`cy`
/// bit-for-bit identically after normalizing `-0.0` to `+0.0`.
fn partition_symmetric_f64<T: Copy>(
    items: &mut [T],
    key: impl Fn(&T) -> [f64; 4],
) -> ([(usize, usize); 9], usize) {
    let norm = |it: &T| -> [f64; 4] {
        let k = key(it);
        [
            norm_f64_zero(k[0]),
            norm_f64_zero(k[1]),
            norm_f64_zero(k[2]),
            norm_f64_zero(k[3]),
        ]
    };
    let k0 = norm(&items[0]);
    let (mut min_cx, mut max_cx) = (k0[0], k0[0]);
    let (mut min_cy, mut max_cy) = (k0[1], k0[1]);
    let (mut min_wx, mut max_wx) = (k0[2], k0[2]);
    let (mut min_wy, mut max_wy) = (k0[3], k0[3]);
    for item in &items[1..] {
        let k = norm(item);
        min_cx = min_cx.min(k[0]);
        max_cx = max_cx.max(k[0]);
        min_cy = min_cy.min(k[1]);
        max_cy = max_cy.max(k[1]);
        min_wx = min_wx.min(k[2]);
        max_wx = max_wx.max(k[2]);
        min_wy = min_wy.min(k[3]);
        max_wy = max_wy.max(k[3]);
    }
    let sx = max_cx - min_cx;
    let sy = max_cy - min_cy;
    let (ax, ay, spread_x, spread_y) = if sx > 0.0 || sy > 0.0 {
        (0usize, 1usize, sx, sy)
    } else {
        let swx = max_wx - min_wx;
        let swy = max_wy - min_wy;
        if swx == 0.0 && swy == 0.0 {
            let mut ranges = [(0usize, 0usize); 9];
            ranges[0] = (0, items.len());
            return (ranges, 1);
        }
        (2usize, 3usize, swx, swy)
    };
    if spread_x > spread_y {
        let mut vals: Vec<f64> = items.iter().map(|it| norm(it)[ax]).collect();
        let split = Split1dF64::from_vals(&mut vals);
        group_by_bucket(items, |it| split.bucket(norm(it)[ax]))
    } else if spread_y > spread_x {
        let mut vals: Vec<f64> = items.iter().map(|it| norm(it)[ay]).collect();
        let split = Split1dF64::from_vals(&mut vals);
        group_by_bucket(items, |it| split.bucket(norm(it)[ay]))
    } else {
        let mut vx: Vec<f64> = items.iter().map(|it| norm(it)[ax]).collect();
        let mut vy: Vec<f64> = items.iter().map(|it| norm(it)[ay]).collect();
        let split_x = Split1dF64::from_vals(&mut vx);
        let split_y = Split1dF64::from_vals(&mut vy);
        group_by_bucket(items, |it| {
            let k = norm(it);
            split_x.bucket(k[ax]) * 3 + split_y.bucket(k[ay])
        })
    }
}

/// Charges `cost` against `work_left`, emptying it and returning `false`
/// when `cost` is more than is left.
pub fn charge_budget(work_left: &mut usize, cost: usize) -> bool {
    if cost > *work_left {
        *work_left = 0;
        false
    } else {
        *work_left -= cost;
        true
    }
}

/// Node of a [`StaticBvh`]: stores a caller-defined subtree summary plus either
/// a range in `leaf_items` (`is_leaf == true`) or in `child_pool` (`is_leaf == false`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticBvhNode<S> {
    pub summary: S,
    pub start: u32,
    pub len: u32,
    pub is_leaf: bool,
}

/// Generic static `D_4`-symmetric 2D rank-partition BVH storing per-node
/// summaries `S` and leaf payloads `I`. Parent nodes are stored strictly before
/// their descendants in `nodes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaticBvh<S, I> {
    nodes: Vec<StaticBvhNode<S>>,
    child_pool: Vec<usize>,
    leaf_items: Vec<I>,
}

impl<S, I> Default for StaticBvh<S, I> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            child_pool: Vec::new(),
            leaf_items: Vec::new(),
        }
    }
}

impl<S: Copy, I> StaticBvh<S, I> {
    pub fn build_i128<T: Copy>(
        mut items: Vec<T>,
        summary: impl Fn(&[T]) -> S,
        key: impl Fn(&T) -> [i128; 4],
        leaf_item: impl Fn(T) -> I,
    ) -> Self {
        Self::build_with(
            &mut items,
            &summary,
            &|slice| partition_symmetric_i128(slice, &key),
            &leaf_item,
        )
    }

    pub fn build_f64<T: Copy>(
        mut items: Vec<T>,
        summary: impl Fn(&[T]) -> S,
        key: impl Fn(&T) -> [f64; 4],
        leaf_item: impl Fn(T) -> I,
    ) -> Self {
        Self::build_with(
            &mut items,
            &summary,
            &|slice| partition_symmetric_f64(slice, &key),
            &leaf_item,
        )
    }

    fn build_with<T: Copy>(
        items: &mut [T],
        summary: &impl Fn(&[T]) -> S,
        partition: &impl Fn(&mut [T]) -> ([(usize, usize); 9], usize),
        leaf_item: &impl Fn(T) -> I,
    ) -> Self {
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(
                items,
                summary,
                partition,
                leaf_item,
                &mut nodes,
                &mut child_pool,
                &mut leaf_items,
            );
        }
        Self {
            nodes,
            child_pool,
            leaf_items,
        }
    }

    fn build_slice<T: Copy>(
        items: &mut [T],
        summary: &impl Fn(&[T]) -> S,
        partition: &impl Fn(&mut [T]) -> ([(usize, usize); 9], usize),
        leaf_item: &impl Fn(T) -> I,
        nodes: &mut Vec<StaticBvhNode<S>>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<I>,
    ) -> usize {
        let node_summary = summary(items);
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition(items)
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &item in items.iter() {
                leaf_items.push(leaf_item(item));
            }
            let idx = nodes.len();
            nodes.push(StaticBvhNode {
                summary: node_summary,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(StaticBvhNode {
            summary: node_summary,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(
                &mut items[lo..hi],
                summary,
                partition,
                leaf_item,
                nodes,
                child_pool,
                leaf_items,
            );
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    pub fn node(&self, idx: usize) -> &StaticBvhNode<S> {
        &self.nodes[idx]
    }

    #[inline]
    pub fn nodes(&self) -> &[StaticBvhNode<S>] {
        &self.nodes
    }

    #[inline]
    pub fn children(&self, node: &StaticBvhNode<S>) -> &[usize] {
        &self.child_pool[node.start as usize..(node.start + node.len) as usize]
    }

    #[inline]
    pub fn leaf_items(&self, node: &StaticBvhNode<S>) -> &[I] {
        &self.leaf_items[node.start as usize..(node.start + node.len) as usize]
    }

    #[inline]
    pub fn push_children_rev(&self, node: &StaticBvhNode<S>, stack: &mut Vec<usize>) {
        for &child in self.children(node).iter().rev() {
            stack.push(child);
        }
    }

    /// Level-by-level BFS existence query: returns `Ok(true)` if any leaf's
    /// summary satisfies `pred(&summary, true)` along a matching branch path
    /// (`pred(&summary, false)`), charging each expanded level's child count
    /// together, and `Err(())` when `work_left` runs out, which the
    /// meshing's budgeted queries pass on as theirs.
    #[allow(clippy::result_unit_err)]
    pub fn any_bfs_budgeted(
        &self,
        pred: impl Fn(&S, bool) -> bool,
        work_left: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        if !charge_budget(work_left, 1) {
            return Err(());
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            let mut found = false;
            let mut next_count = 0usize;
            for &idx in &level {
                let node = &self.nodes[idx];
                if !pred(&node.summary, node.is_leaf) {
                    continue;
                }
                if node.is_leaf {
                    found = true;
                } else {
                    next_count = next_count.saturating_add(node.len as usize);
                }
            }
            if found {
                return Ok(true);
            }
            if next_count == 0 {
                return Ok(false);
            }
            if !charge_budget(work_left, next_count) {
                return Err(());
            }
            next.clear();
            next.reserve(next_count);
            for &idx in &level {
                let node = &self.nodes[idx];
                if !node.is_leaf && pred(&node.summary, false) {
                    next.extend_from_slice(self.children(node));
                }
            }
            std::mem::swap(&mut level, &mut next);
        }
        Ok(false)
    }

    /// Preorder DFS over nodes matching `pred`, charging `1` per popped node
    /// and invoking `on_leaf` on every matching leaf.
    pub fn for_each_leaf_dfs_with_charge<E, C: FnMut(usize) -> Result<(), E>>(
        &self,
        pred: impl Fn(&S) -> bool,
        charge: &mut C,
        mut on_leaf: impl FnMut(&S, &[I], &mut C) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            charge(1)?;
            let node = &self.nodes[idx];
            if !pred(&node.summary) {
                continue;
            }
            if node.is_leaf {
                on_leaf(&node.summary, self.leaf_items(node), charge)?;
            } else {
                self.push_children_rev(node, &mut stack);
            }
        }
        Ok(())
    }

    /// Preorder DFS collecting all leaf items under matching nodes, charging
    /// `1` per popped node plus `items.len() - 1` for multi-item leaves.
    pub fn collect_dfs_with_charge<E>(
        &self,
        pred: impl Fn(&S) -> bool,
        out: &mut Vec<I>,
        charge: &mut impl FnMut(usize) -> Result<(), E>,
    ) -> Result<(), E>
    where
        I: Copy,
    {
        self.for_each_leaf_dfs_with_charge(pred, charge, |_, items, charge| {
            let extra = items.len().saturating_sub(1);
            if extra > 0 {
                charge(extra)?;
            }
            out.extend_from_slice(items);
            Ok(())
        })
    }

    pub fn collect_dfs_budgeted(
        &self,
        pred: impl Fn(&S) -> bool,
        out: &mut Vec<I>,
        work_left: &mut usize,
    ) -> bool
    where
        I: Copy,
    {
        self.collect_dfs_with_charge(pred, out, &mut |cost| {
            if charge_budget(work_left, cost) {
                Ok(())
            } else {
                Err(())
            }
        })
        .is_ok()
    }

    /// Level-by-level BFS collecting leaf items under matching nodes, charging
    /// leaf hits and next-level child expansions per depth level before
    /// appending or materializing the next level.
    pub fn collect_bfs_with_charge<E>(
        &self,
        pred: impl Fn(&S) -> bool,
        charge_empty: bool,
        charge_all_leaf_items: bool,
        out: &mut Vec<I>,
        charge: &mut impl FnMut(usize) -> Result<(), E>,
    ) -> Result<(), E>
    where
        I: Copy,
    {
        if self.nodes.is_empty() {
            return if charge_empty { charge(1) } else { Ok(()) };
        }
        charge(1)?;
        let mut level = vec![0usize];
        while !level.is_empty() {
            let mut leaf_hits = 0usize;
            let mut leaf_charge = 0usize;
            let mut next_count = 0usize;
            for &idx in &level {
                let node = &self.nodes[idx];
                if !pred(&node.summary) {
                    continue;
                }
                if node.is_leaf {
                    let len = node.len as usize;
                    leaf_hits = leaf_hits.saturating_add(len);
                    let cost = if charge_all_leaf_items {
                        len
                    } else {
                        len.saturating_sub(1)
                    };
                    leaf_charge = leaf_charge.saturating_add(cost);
                } else {
                    next_count = next_count.saturating_add(node.len as usize);
                }
            }
            if leaf_charge > 0 {
                charge(leaf_charge)?;
            }
            if leaf_hits > 0 {
                out.reserve(leaf_hits);
                for &idx in &level {
                    let node = &self.nodes[idx];
                    if node.is_leaf && pred(&node.summary) {
                        out.extend_from_slice(self.leaf_items(node));
                    }
                }
            }
            if next_count == 0 {
                break;
            }
            charge(next_count)?;
            let mut next = Vec::with_capacity(next_count);
            for &idx in &level {
                let node = &self.nodes[idx];
                if !node.is_leaf && pred(&node.summary) {
                    self.push_children_rev(node, &mut next);
                }
            }
            level = next;
        }
        Ok(())
    }
}

/// The `[cx, cy, wx, wy]` key of a world rectangle for
/// [`StaticBvh::build_i128`]: doubled centre and extent, exact in `i128`.
pub fn world_rect_sym_key(r: &Rect) -> [i128; 4] {
    [
        i128::from(r.x0) + i128::from(r.x1),
        i128::from(r.y0) + i128::from(r.y1),
        i128::from(r.x1) - i128::from(r.x0),
        i128::from(r.y1) - i128::from(r.y0),
    ]
}

/// A [`StaticBvh`] over `items`' rectangles, each node summarized by the
/// bounding box of its rectangles and each leaf holding the items' indices.
pub fn rect_bvh(items: Vec<(Rect, usize)>) -> StaticBvh<Rect, usize> {
    StaticBvh::build_i128(
        items,
        |slice| {
            let mut bbox = slice[0].0;
            for &(r, _) in &slice[1..] {
                bbox = bbox.union(&r);
            }
            bbox
        },
        |it| world_rect_sym_key(&it.0),
        |it| it.1,
    )
}

/// The fewest rectangles of a list for which a [`LazyRectBvh`] builds a
/// tree: a scan of fewer is as fast as reading one.
pub const LAZY_MIN_ITEMS: usize = 32;

/// The fewest queries of a list of `items` rectangles after which a tree's
/// `O(n log n)` build and `O(n)` storage cost less than scanning the list at
/// each query, or None below [`LAZY_MIN_ITEMS`].
pub fn min_queries_for_tree(items: usize) -> Option<usize> {
    if items < LAZY_MIN_ITEMS {
        return None;
    }
    let log2_ceil = (usize::BITS - items.saturating_sub(1).leading_zeros()) as usize;
    Some((log2_ceil * 4).max(20))
}

/// A [`rect_bvh`] of a list's rectangles, built once enough queries of the
/// list have been asked that it pays for itself ([`min_queries_for_tree`]):
/// a list that is asked a few times is scanned instead. Which of the two
/// answers a query is a matter of speed alone, as each caller makes the
/// answer the same either way, sorting what the tree finds into the list's
/// order.
#[derive(Debug, Default)]
pub struct LazyRectBvh {
    queries: AtomicUsize,
    tree: OnceLock<StaticBvh<Rect, usize>>,
}

impl Clone for LazyRectBvh {
    fn clone(&self) -> Self {
        LazyRectBvh {
            queries: AtomicUsize::new(self.queries.load(Ordering::Relaxed)),
            tree: self.tree.clone(),
        }
    }
}

impl LazyRectBvh {
    /// The tree, built of `items` now where it isn't yet.
    pub fn get_or_build(
        &self,
        items: impl FnOnce() -> Vec<(Rect, usize)>,
    ) -> &StaticBvh<Rect, usize> {
        self.tree.get_or_init(|| rect_bvh(items()))
    }

    /// The tree, where it is built.
    pub fn get(&self) -> Option<&StaticBvh<Rect, usize>> {
        self.tree.get()
    }

    /// Counts a query of the list, of `len` rectangles, and returns the tree,
    /// built of `items` at the query that pays for it, or None where a scan
    /// of the list costs less.
    pub fn amortized(
        &self,
        len: usize,
        items: impl FnOnce() -> Vec<(Rect, usize)>,
    ) -> Option<&StaticBvh<Rect, usize>> {
        if let Some(tree) = self.tree.get() {
            return Some(tree);
        }
        let threshold = min_queries_for_tree(len)?;
        let seen = self.queries.fetch_add(1, Ordering::Relaxed) + 1;
        if seen < threshold {
            return None;
        }
        Some(self.get_or_build(items))
    }
}
