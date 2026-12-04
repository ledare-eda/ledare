// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Static `D_4`-symmetric 2D rank-partition BVHs over exact piece-local maximal
//! strips (`StripBvh`), merged boundary segments (`BoundaryBvh`), exact integer
//! points (`Point2dBvh`), and feature rectangles (`LocalRectBvh`) supporting
//! width-adaptive quadtree refinement, 2:1 balance checks, budgeted leaf
//! clipping, range-filtered chord probes, and chord-wide `poly` clearances.

use geometry::Rect;

use super::coords::{CoordSpace, ExactCoord, LineKey};
use crate::Raised;
use crate::exact::S384;
use crate::footprint::OverlapBudgetExceeded;

/// Order-independent `O(n log n)` upper-bound step charge for sorting `n`
/// elements, ensuring budget exhaustion is invariant under input reflection or
/// rotation.
pub(crate) fn sort_step_cost(n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let bits = (usize::BITS - (n - 1).leading_zeros()) as usize;
    n.saturating_mul(bits)
}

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
pub(crate) fn partition_symmetric_i128<T: Copy>(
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
pub(crate) fn partition_symmetric_f64<T: Copy>(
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

/// Piece-local integer rectangle `[x0, y0, x1, y1]` relative to `origin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LocalIRect {
    pub(crate) x0: i128,
    pub(crate) y0: i128,
    pub(crate) x1: i128,
    pub(crate) y1: i128,
}

impl LocalIRect {
    pub(crate) fn from_world(r: &Rect, origin: (i64, i64)) -> Self {
        Self {
            x0: i128::from(r.x0) - i128::from(origin.0),
            y0: i128::from(r.y0) - i128::from(origin.1),
            x1: i128::from(r.x1) - i128::from(origin.0),
            y1: i128::from(r.y1) - i128::from(origin.1),
        }
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub(crate) fn sym_key(self) -> [i128; 4] {
        [
            self.x0 + self.x1,
            self.y0 + self.y1,
            self.x1 - self.x0,
            self.y1 - self.y0,
        ]
    }

    pub(crate) fn overlaps_scaled(
        self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
    ) -> bool {
        (self.x0 << sh) < qx1
            && qx0 < (self.x1 << sh)
            && (self.y0 << sh) < qy1
            && qy0 < (self.y1 << sh)
    }

    pub(crate) fn contains_scaled(
        self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
    ) -> bool {
        (self.x0 << sh) <= qx0
            && qx1 <= (self.x1 << sh)
            && (self.y0 << sh) <= qy0
            && qy1 <= (self.y1 << sh)
    }

    pub(crate) fn to_centered_f64(self, space: &CoordSpace) -> [f64; 4] {
        [
            space.local_int_to_centered_f64(self.x0, true),
            space.local_int_to_centered_f64(self.y0, false),
            space.local_int_to_centered_f64(self.x1, true),
            space.local_int_to_centered_f64(self.y1, false),
        ]
    }

    pub(crate) fn overlaps_centered_f64(self, q: &[f64; 4], space: &CoordSpace) -> bool {
        let b = self.to_centered_f64(space);
        b[0] < q[2] && q[0] < b[2] && b[1] < q[3] && q[1] < b[3]
    }

    pub(crate) fn contains_centered_f64(self, q: &[f64; 4], space: &CoordSpace) -> bool {
        let b = self.to_centered_f64(space);
        b[0] <= q[0] && q[2] <= b[2] && b[1] <= q[1] && q[3] <= b[3]
    }
}

fn charge_budget(work_left: &mut usize, cost: usize) -> bool {
    if cost > *work_left {
        *work_left = 0;
        false
    } else {
        *work_left -= cost;
        true
    }
}

/// Static `D_4`-symmetric 2D BVH over maximal horizontal (`horizontal == true`,
/// annotated with subtree `min(x1 - x0)`) or vertical (`horizontal == false`,
/// annotated with subtree `min(y1 - y0)`) piece-local strips.
#[derive(Clone, Debug, Default)]
pub(crate) struct StripBvh {
    strips: Vec<LocalIRect>,
    nodes: Vec<StripBvhNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct StripBvhNode {
    bbox: LocalIRect,
    min_width: i128,
    start: u32,
    len: u32,
    is_leaf: bool,
}

impl StripBvh {
    pub(crate) fn build(raw: &[Rect], origin: (i64, i64), horizontal: bool) -> Self {
        let strips: Vec<LocalIRect> = raw
            .iter()
            .map(|r| LocalIRect::from_world(r, origin))
            .collect();
        let mut items: Vec<(LocalIRect, i128, usize)> = strips
            .iter()
            .enumerate()
            .map(|(i, &r)| {
                let w = if horizontal { r.x1 - r.x0 } else { r.y1 - r.y0 };
                (r, w, i)
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, &mut child_pool, &mut leaf_items);
        }
        Self {
            strips,
            nodes,
            child_pool,
            leaf_items,
        }
    }

    fn build_slice(
        items: &mut [(LocalIRect, i128, usize)],
        nodes: &mut Vec<StripBvhNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        let mut min_width = items[0].1;
        for &(r, w, _) in &items[1..] {
            bbox = bbox.union(r);
            min_width = min_width.min(w);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| it.0.sym_key())
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, _, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(StripBvhNode {
                bbox,
                min_width,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(StripBvhNode {
            bbox,
            min_width,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    pub(crate) fn len(&self) -> usize {
        self.strips.len()
    }

    pub(crate) fn strip(&self, idx: usize) -> LocalIRect {
        self.strips[idx]
    }

    fn push_children(&self, node: &StripBvhNode, stack: &mut Vec<usize>) {
        let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
        for &child in slice.iter().rev() {
            stack.push(child);
        }
    }

    fn leaf_slice(&self, node: &StripBvhNode) -> &[usize] {
        &self.leaf_items[node.start as usize..(node.start + node.len) as usize]
    }

    pub(crate) fn overlaps_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    /// Level-by-level BFS overlap check charging each expanded level's total
    /// child count together so visit counts and refusal thresholds stay
    /// invariant under reflection and rotation regardless of child order.
    pub(crate) fn overlaps_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        work_left: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        if !charge_budget(work_left, 1) {
            return Err(());
        }
        let root = &self.nodes[0];
        if !root.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
            return Ok(false);
        }
        if root.is_leaf {
            return Ok(true);
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            let children_total: usize = level.iter().map(|&idx| self.nodes[idx].len as usize).sum();
            if !charge_budget(work_left, children_total) {
                return Err(());
            }
            next.clear();
            let mut found_leaf = false;
            for &idx in &level {
                let node = &self.nodes[idx];
                let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in slice {
                    let cn = &self.nodes[child];
                    if cn.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                        if cn.is_leaf {
                            found_leaf = true;
                        } else if !found_leaf {
                            next.push(child);
                        }
                    }
                }
            }
            if found_leaf {
                return Ok(true);
            }
            std::mem::swap(&mut level, &mut next);
        }
        Ok(false)
    }

    pub(crate) fn overlaps_centered_f64(&self, q: &[f64; 4], space: &CoordSpace) -> bool {
        let mut unlimited = usize::MAX;
        self.overlaps_centered_f64_budgeted(q, space, &mut unlimited)
            .unwrap_or(false)
    }

    /// Level-by-level BFS overlap check in centered `f64` coordinates,
    /// charging each expanded level's child count together for reflection- and
    /// rotation-invariant refusal budgets.
    pub(crate) fn overlaps_centered_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        work_left: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        if !charge_budget(work_left, 1) {
            return Err(());
        }
        let root = &self.nodes[0];
        if !root.bbox.overlaps_centered_f64(q, space) {
            return Ok(false);
        }
        if root.is_leaf {
            return Ok(true);
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            let children_total: usize = level.iter().map(|&idx| self.nodes[idx].len as usize).sum();
            if !charge_budget(work_left, children_total) {
                return Err(());
            }
            next.clear();
            let mut found_leaf = false;
            for &idx in &level {
                let node = &self.nodes[idx];
                let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in slice {
                    let cn = &self.nodes[child];
                    if cn.bbox.overlaps_centered_f64(q, space) {
                        if cn.is_leaf {
                            found_leaf = true;
                        } else if !found_leaf {
                            next.push(child);
                        }
                    }
                }
            }
            if found_leaf {
                return Ok(true);
            }
            std::mem::swap(&mut level, &mut next);
        }
        Ok(false)
    }

    /// Returns `true` iff any strip strictly overlapping `[qx0, qx1] × [qy0, qy1]`
    /// (in `2^-sh` scaled units) has width strictly less than `limit_scaled / 2^sh`,
    /// pruning entire subtrees whose `min_width << sh >= limit_scaled` in `O(1)`.
    pub(crate) fn has_width_below_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        limit_scaled: i128,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if (node.min_width << sh) >= limit_scaled
                || !node.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh)
            {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    pub(crate) fn has_width_below_f64(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        limit_nm: f64,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if (node.min_width as f64) >= limit_nm || !node.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_overlapping_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<usize>,
        work_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(work_left, 1) {
                return false;
            }
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if node.is_leaf {
                let items = self.leaf_slice(node);
                if !charge_budget(work_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        true
    }

    pub(crate) fn collect_overlapping_centered_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<usize>,
        work_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(work_left, 1) {
                return false;
            }
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if node.is_leaf {
                let items = self.leaf_slice(node);
                if !charge_budget(work_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        true
    }

    /// True iff a positive-length stretch of `{x = x_s} × (y0_s, y1_s)` lies
    /// strictly inside `U` (called on `H_strips` BVH).
    pub(crate) fn crosses_vertical_edge_scaled(
        &self,
        x_s: i128,
        y0_s: i128,
        y1_s: i128,
        sh: u32,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !((b.x0 << sh) < x_s
                && x_s < (b.x1 << sh)
                && (b.y0 << sh) < y1_s
                && y0_s < (b.y1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    /// True iff a positive-length stretch of `(x0_s, x1_s) × {y = y_s}` lies
    /// strictly inside `U` (called on `V_strips` BVH).
    pub(crate) fn crosses_horizontal_edge_scaled(
        &self,
        y_s: i128,
        x0_s: i128,
        x1_s: i128,
        sh: u32,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !((b.y0 << sh) < y_s
                && y_s < (b.y1 << sh)
                && (b.x0 << sh) < x1_s
                && x0_s < (b.x1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    pub(crate) fn crosses_vertical_edge_f64(
        &self,
        x: f64,
        y0: f64,
        y1: f64,
        space: &CoordSpace,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let b = node.bbox.to_centered_f64(space);
            if !(b[0] < x && x < b[2] && b[1] < y1 && y0 < b[3]) {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    pub(crate) fn crosses_horizontal_edge_f64(
        &self,
        y: f64,
        x0: f64,
        x1: f64,
        space: &CoordSpace,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let b = node.bbox.to_centered_f64(space);
            if !(b[1] < y && y < b[3] && b[0] < x1 && x0 < b[2]) {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
    }

    /// Level-by-level BFS check of whether exact piece-local doubled integer
    /// point `(dx2, dy2)` lies in `closed(U)`, charging each expanded level's
    /// child count together so visit counts and refusals are `D_4`-invariant.
    pub(crate) fn closed_contains_doubled_budgeted(
        &self,
        dx2: i128,
        dy2: i128,
        work_left: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        if !charge_budget(work_left, 1) {
            return Err(());
        }
        let contains = |b: LocalIRect| {
            2 * b.x0 <= dx2 && dx2 <= 2 * b.x1 && 2 * b.y0 <= dy2 && dy2 <= 2 * b.y1
        };
        let root = &self.nodes[0];
        if !contains(root.bbox) {
            return Ok(false);
        }
        if root.is_leaf {
            return Ok(true);
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            let children_total: usize = level.iter().map(|&idx| self.nodes[idx].len as usize).sum();
            if !charge_budget(work_left, children_total) {
                return Err(());
            }
            next.clear();
            let mut found_leaf = false;
            for &idx in &level {
                let node = &self.nodes[idx];
                let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in slice {
                    let cn = &self.nodes[child];
                    if contains(cn.bbox) {
                        if cn.is_leaf {
                            found_leaf = true;
                        } else if !found_leaf {
                            next.push(child);
                        }
                    }
                }
            }
            if found_leaf {
                return Ok(true);
            }
            std::mem::swap(&mut level, &mut next);
        }
        Ok(false)
    }

    /// Merged maximal contiguous open-interior vertical chords `[y_lo, y_hi]`
    /// (clamped to `(y_lo, y_hi)`) along `x = at` (called on `H_strips` BVH),
    /// charging `D_4`-invariant BVH visits, sorting, and merging.
    pub(crate) fn interior_chords_in_range_x_exact_budgeted(
        &self,
        at: ExactCoord,
        y_lo: i128,
        y_hi: i128,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans: Vec<(i128, i128)> = Vec::new();
        if self.nodes.is_empty() || y_hi <= y_lo {
            return Ok(spans);
        }
        let at_num = S384::from_i128(at.num);
        let at_den = S384::from_i128(at.den);
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !(b.y0 < y_hi
                && y_lo < b.y1
                && S384::from_i128(b.x0).mul(at_den) < at_num
                && at_num < S384::from_i128(b.x1).mul(at_den))
            {
                continue;
            }
            if node.is_leaf {
                spans.push((b.y0.max(y_lo), b.y1.min(y_hi)));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Merged maximal contiguous open-interior horizontal chords `[x_lo, x_hi]`
    /// (clamped to `(x_lo, x_hi)`) along `y = at` (called on `V_strips` BVH),
    /// charging `D_4`-invariant BVH visits, sorting, and merging.
    pub(crate) fn interior_chords_in_range_y_exact_budgeted(
        &self,
        at: ExactCoord,
        x_lo: i128,
        x_hi: i128,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans: Vec<(i128, i128)> = Vec::new();
        if self.nodes.is_empty() || x_hi <= x_lo {
            return Ok(spans);
        }
        let at_num = S384::from_i128(at.num);
        let at_den = S384::from_i128(at.den);
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !(b.x0 < x_hi
                && x_lo < b.x1
                && S384::from_i128(b.y0).mul(at_den) < at_num
                && at_num < S384::from_i128(b.y1).mul(at_den))
            {
                continue;
            }
            if node.is_leaf {
                spans.push((b.x0.max(x_lo), b.x1.min(x_hi)));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Unclamped merged maximal contiguous vertical chords of `U` along `x = at`
    /// whose strips touch the closed window `[y_lo, y_hi]` (preserving true
    /// outer endpoints for any chord contained in `[y_lo, y_hi]` and exposing
    /// extensions across the boundary), without visiting distant strips.
    pub(crate) fn interior_chords_closed_window_x_exact_budgeted(
        &self,
        at: ExactCoord,
        y_lo: i128,
        y_hi: i128,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans = Vec::new();
        if self.nodes.is_empty() || y_hi < y_lo {
            return Ok(spans);
        }
        let at_num = S384::from_i128(at.num);
        let at_den = S384::from_i128(at.den);
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !(b.y0 <= y_hi
                && y_lo <= b.y1
                && S384::from_i128(b.x0).mul(at_den) < at_num
                && at_num < S384::from_i128(b.x1).mul(at_den))
            {
                continue;
            }
            if node.is_leaf {
                spans.push((b.y0, b.y1));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Unclamped merged maximal contiguous horizontal chords of `U` along
    /// `y = at` whose strips touch the closed window `[x_lo, x_hi]`.
    pub(crate) fn interior_chords_closed_window_y_exact_budgeted(
        &self,
        at: ExactCoord,
        x_lo: i128,
        x_hi: i128,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans = Vec::new();
        if self.nodes.is_empty() || x_hi < x_lo {
            return Ok(spans);
        }
        let at_num = S384::from_i128(at.num);
        let at_den = S384::from_i128(at.den);
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !(b.x0 <= x_hi
                && x_lo <= b.x1
                && S384::from_i128(b.y0).mul(at_den) < at_num
                && at_num < S384::from_i128(b.y1).mul(at_den))
            {
                continue;
            }
            if node.is_leaf {
                spans.push((b.x0, b.x1));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Unclamped merged maximal contiguous vertical chords along centered `f64`
    /// coordinate `x_c` whose strips touch `[y_lo, y_hi]`.
    pub(crate) fn interior_chords_closed_window_x_f64_budgeted(
        &self,
        x_c: f64,
        y_lo: i128,
        y_hi: i128,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans = Vec::new();
        if self.nodes.is_empty() || y_hi < y_lo {
            return Ok(spans);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            if !(node.bbox.y0 <= y_hi && y_lo <= node.bbox.y1) {
                continue;
            }
            let b = node.bbox.to_centered_f64(space);
            if !(b[0] < x_c && x_c < b[2]) {
                continue;
            }
            if node.is_leaf {
                spans.push((node.bbox.y0, node.bbox.y1));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Unclamped merged maximal contiguous horizontal chords along centered
    /// `f64` coordinate `y_c` whose strips touch `[x_lo, x_hi]`.
    pub(crate) fn interior_chords_closed_window_y_f64_budgeted(
        &self,
        y_c: f64,
        x_lo: i128,
        x_hi: i128,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans = Vec::new();
        if self.nodes.is_empty() || x_hi < x_lo {
            return Ok(spans);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            if !(node.bbox.x0 <= x_hi && x_lo <= node.bbox.x1) {
                continue;
            }
            let b = node.bbox.to_centered_f64(space);
            if !(b[1] < y_c && y_c < b[3]) {
                continue;
            }
            if node.is_leaf {
                spans.push((node.bbox.x0, node.bbox.x1));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Merged maximal contiguous open-interior vertical chords `[y_lo, y_hi]`
    /// (in piece-local integer nm) along `x = at` (called on `H_strips` BVH),
    /// charging steps.
    pub(crate) fn interior_chords_at_x_exact_budgeted(
        &self,
        at: ExactCoord,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        self.interior_chords_in_range_x_exact_budgeted(at, i128::MIN, i128::MAX, take_steps)
    }

    /// Merged maximal contiguous open-interior horizontal chords `[x_lo, x_hi]`
    /// (in piece-local integer nm) along `y = at` (called on `V_strips` BVH),
    /// charging steps.
    pub(crate) fn interior_chords_at_y_exact_budgeted(
        &self,
        at: ExactCoord,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        self.interior_chords_in_range_y_exact_budgeted(at, i128::MIN, i128::MAX, take_steps)
    }

    /// Merged maximal contiguous open-interior vertical chords along centered
    /// `f64` coordinate `x_c` (called on `H_strips` BVH), charging steps.
    pub(crate) fn interior_chords_at_x_f64_budgeted(
        &self,
        x_c: f64,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        self.interior_chords_closed_window_x_f64_budgeted(
            x_c,
            i128::MIN,
            i128::MAX,
            space,
            take_steps,
        )
    }

    /// Merged maximal contiguous open-interior horizontal chords along centered
    /// `f64` coordinate `y_c` (called on `V_strips` BVH), charging steps.
    pub(crate) fn interior_chords_at_y_f64_budgeted(
        &self,
        y_c: f64,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        self.interior_chords_closed_window_y_f64_budgeted(
            y_c,
            i128::MIN,
            i128::MAX,
            space,
            take_steps,
        )
    }

    /// Chord-wide minimum left and right clearances `(dist_left, dist_right)`
    /// in nm from vertical chord `{at} × (y_lo, y_hi)` to `∂U` across
    /// `H_strips`, charging every visited BVH node to `take_steps`.
    pub(crate) fn chord_clearances_at_x_budgeted(
        &self,
        at: LineKey,
        y_lo: f64,
        y_hi: f64,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Option<(f64, f64)>, Raised> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let at_centered = at.to_centered_f64(space, true);
        let at_exact = match at {
            LineKey::Exact(c) => Some((S384::from_i128(c.num), S384::from_i128(c.den))),
            LineKey::Float(_) => None,
        };
        let mut dist_left = f64::INFINITY;
        let mut dist_right = f64::INFINITY;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let [bx0, by0, bx1, by1] = node.bbox.to_centered_f64(space);
            if !(by0 < y_hi && y_lo < by1) {
                continue;
            }
            let x_inside = match at_exact {
                Some((an, ad)) => {
                    S384::from_i128(node.bbox.x0).mul(ad) < an
                        && an < S384::from_i128(node.bbox.x1).mul(ad)
                }
                None => bx0 < at_centered && at_centered < bx1,
            };
            if !x_inside {
                continue;
            }
            if node.is_leaf {
                let (dl, dr) = match at {
                    LineKey::Exact(_) => (
                        LineKey::span_f64(LineKey::Exact(ExactCoord::from_int(node.bbox.x0)), at),
                        LineKey::span_f64(at, LineKey::Exact(ExactCoord::from_int(node.bbox.x1))),
                    ),
                    LineKey::Float(_) => (at_centered - bx0, bx1 - at_centered),
                };
                dist_left = dist_left.min(dl);
                dist_right = dist_right.min(dr);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        Ok((dist_left.is_finite() && dist_right.is_finite()).then_some((dist_left, dist_right)))
    }

    /// Chord-wide minimum lower and upper clearances `(dist_low, dist_high)`
    /// in nm from horizontal chord `(x_lo, x_hi) × {at}` to `∂U` across
    /// `V_strips`, charging every visited BVH node to `take_steps`.
    pub(crate) fn chord_clearances_at_y_budgeted(
        &self,
        at: LineKey,
        x_lo: f64,
        x_hi: f64,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Option<(f64, f64)>, Raised> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let at_centered = at.to_centered_f64(space, false);
        let at_exact = match at {
            LineKey::Exact(c) => Some((S384::from_i128(c.num), S384::from_i128(c.den))),
            LineKey::Float(_) => None,
        };
        let mut dist_low = f64::INFINITY;
        let mut dist_high = f64::INFINITY;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let [bx0, by0, bx1, by1] = node.bbox.to_centered_f64(space);
            if !(bx0 < x_hi && x_lo < bx1) {
                continue;
            }
            let y_inside = match at_exact {
                Some((an, ad)) => {
                    S384::from_i128(node.bbox.y0).mul(ad) < an
                        && an < S384::from_i128(node.bbox.y1).mul(ad)
                }
                None => by0 < at_centered && at_centered < by1,
            };
            if !y_inside {
                continue;
            }
            if node.is_leaf {
                let (dl, dh) = match at {
                    LineKey::Exact(_) => (
                        LineKey::span_f64(LineKey::Exact(ExactCoord::from_int(node.bbox.y0)), at),
                        LineKey::span_f64(at, LineKey::Exact(ExactCoord::from_int(node.bbox.y1))),
                    ),
                    LineKey::Float(_) => (at_centered - by0, by1 - at_centered),
                };
                dist_low = dist_low.min(dl);
                dist_high = dist_high.min(dh);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        Ok((dist_low.is_finite() && dist_high.is_finite()).then_some((dist_low, dist_high)))
    }
}

fn merge_intervals_i128_budgeted(
    mut spans: Vec<(i128, i128)>,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<Vec<(i128, i128)>, Raised> {
    if spans.is_empty() {
        return Ok(spans);
    }
    let n = spans.len();
    take_steps(sort_step_cost(n).saturating_add(n))?;
    spans.sort_unstable();
    let mut write = 0usize;
    for i in 0..spans.len() {
        let (lo, hi) = spans[i];
        if write > 0 && spans[write - 1].1 >= lo {
            spans[write - 1].1 = spans[write - 1].1.max(hi);
        } else {
            spans[write] = (lo, hi);
            write += 1;
        }
    }
    spans.truncate(write);
    Ok(spans)
}

/// Static 2D orthogonal range-segment index over canonically merged vertical or
/// horizontal boundary segments (`∂U ∪ ∂B_k ∪ ∂F_k` in piece-local `i128` nm).
///
/// Sorts segments by their line coordinate `at` and builds a balanced segment
/// tree whose nodes store their slices sorted by `lo` with prefix-max `hi` (and
/// optional binary max-`hi` trees for enumeration). This guarantees worst-case
/// `O(log^2 N)` existence queries and `O((log N + k) log N)` budgeted clip-line
/// enumeration even under arbitrarily staggered nested rectangles.
/// Hard cap on combined `entries + hi_trees` slots allocated across a piece's
/// `BoundaryBvh` range-segment trees (at 8 bytes per `SegEntry` and 4 bytes
/// per `hi_trees` slot, capping total piece boundary-index memory below 96 MiB
/// before any mesh allocation begins).
pub(crate) const MOST_BOUNDARY_INDEX_ENTRIES: usize = 1 << 24;

#[derive(Clone, Debug, Default)]
pub(crate) struct BoundaryBvh {
    levels: Vec<(u8, SegLevelTree)>,
}

#[derive(Clone, Copy, Debug)]
struct SegItem {
    at: i128,
    lo: i128,
    hi: i128,
}

/// Compact 8-byte entry storing indices into `SegLevelTree::segs` rather than
/// duplicating `i128` coordinates across every range-tree level.
#[derive(Clone, Copy, Debug)]
struct SegEntry {
    seg_idx: u32,
    pref_max_seg: u32,
}

#[derive(Clone, Copy, Debug)]
struct SegNode {
    left: u32,
    right: u32,
    entry_start: u32,
    entry_len: u32,
    hi_tree_start: u32,
    hi_tree_cap: u32,
}

#[derive(Clone, Debug, Default)]
struct SegLevelTree {
    segs: Vec<SegItem>,
    nodes: Vec<SegNode>,
    entries: Vec<SegEntry>,
    hi_trees: Vec<u32>,
    depth: usize,
}

fn ceil_log2_nonzero(n: usize) -> usize {
    if n <= 1 {
        1
    } else {
        (usize::BITS - (n - 1).leading_zeros()) as usize
    }
}

/// Computes the exact `(entries_len, hi_trees_len)` required by a balanced
/// `SegLevelTree` over `n` segments in `O(log n)` time with zero allocation,
/// returning `None` if any `u32` pool offset would overflow.
fn seg_level_tree_exact_sizes(n: usize, with_collect: bool) -> Option<(usize, usize)> {
    if n == 0 {
        return Some((0, 0));
    }
    if n > (u32::MAX as usize) - 1 {
        return None;
    }
    let mut entries_len = 0usize;
    let mut hi_trees_len = 0usize;
    let mut level: [(usize, usize); 2] = [(n, 1), (0, 0)];
    let mut n_kinds = 1usize;
    while n_kinds > 0 {
        let mut next: [(usize, usize); 2] = [(0, 0); 2];
        let mut next_kinds = 0usize;
        for &(sz, cnt) in &level[..n_kinds] {
            entries_len = entries_len.checked_add(sz.checked_mul(cnt)?)?;
            if with_collect {
                let cap2 = sz.checked_next_power_of_two()?.checked_mul(2)?;
                hi_trees_len = hi_trees_len.checked_add(cap2.checked_mul(cnt)?)?;
            }
            if sz > 1 {
                let lo = sz / 2;
                let hi = sz - lo;
                for part in [lo, hi] {
                    if let Some(slot) = next[..next_kinds].iter_mut().find(|(s, _)| *s == part) {
                        slot.1 = slot.1.checked_add(cnt)?;
                    } else {
                        next[next_kinds] = (part, cnt);
                        next_kinds += 1;
                    }
                }
            }
        }
        level = next;
        n_kinds = next_kinds;
    }
    if entries_len > (u32::MAX as usize) || hi_trees_len > (u32::MAX as usize) {
        return None;
    }
    Some((entries_len, hi_trees_len))
}

/// `D_4`-invariant per-hit segment-tree traversal cost for the `hit_num`-th
/// emitted segment across canonical nodes partitioning `count` `at`-matching
/// segments (`sub_depth = ceil(log2(count))`). By concavity of `x log(1/x)`,
/// summing over `hit_num = 1..=H` tightly bounds total `hi_tree` nodes visited
/// across all canonical nodes regardless of how hits distribute across them.
fn seg_hit_cost(sub_depth: usize, hit_num: usize) -> usize {
    let bit_len = (usize::BITS - hit_num.leading_zeros()) as usize;
    sub_depth.saturating_add(1).saturating_sub(bit_len).max(2)
}

/// `D_4`-invariant upper bound on perpendicular binary-search comparisons
/// across all canonical nodes covering `count` `at`-matching segments.
fn seg_canon_search_cost(depth: usize, count: usize, sub_depth: usize) -> usize {
    if count <= 2 {
        count
    } else {
        let canon_bound = count.min(depth.saturating_mul(2));
        sub_depth
            .saturating_mul(sub_depth.saturating_add(1))
            .min(canon_bound.saturating_mul(sub_depth))
    }
}

impl SegLevelTree {
    fn build_budgeted(
        segs: Vec<SegItem>,
        with_collect: bool,
        slots_left: &mut usize,
    ) -> Result<Self, ()> {
        if segs.is_empty() {
            return Ok(Self::default());
        }
        let n = segs.len();
        let Some((entries_len, hi_trees_len)) = seg_level_tree_exact_sizes(n, with_collect) else {
            *slots_left = 0;
            return Err(());
        };
        let total_slots = entries_len.saturating_add(hi_trees_len);
        if !charge_budget(slots_left, total_slots) {
            return Err(());
        }
        let depth = ceil_log2_nonzero(n);
        let mut nodes = Vec::with_capacity(n.saturating_mul(2));
        let mut entries = Vec::with_capacity(entries_len);
        let mut hi_trees = Vec::with_capacity(hi_trees_len);
        Self::build_node(
            &segs,
            0,
            n,
            with_collect,
            &mut nodes,
            &mut entries,
            &mut hi_trees,
        );
        Ok(Self {
            segs,
            nodes,
            entries,
            hi_trees,
            depth,
        })
    }

    fn build_node(
        segs: &[SegItem],
        l: usize,
        r: usize,
        with_collect: bool,
        nodes: &mut Vec<SegNode>,
        entries: &mut Vec<SegEntry>,
        hi_trees: &mut Vec<u32>,
    ) -> usize {
        let mut slice: Vec<u32> = (l as u32..r as u32).collect();
        slice.sort_unstable_by_key(|&si| {
            let s = segs[si as usize];
            (s.lo, s.hi, s.at)
        });
        let entry_start = entries.len() as u32;
        let entry_len = slice.len() as u32;
        let mut pref_seg = slice[0];
        let mut pref_hi = segs[pref_seg as usize].hi;
        for &si in &slice {
            let hi = segs[si as usize].hi;
            if hi > pref_hi {
                pref_hi = hi;
                pref_seg = si;
            }
            entries.push(SegEntry {
                seg_idx: si,
                pref_max_seg: pref_seg,
            });
        }
        let (hi_tree_start, hi_tree_cap) = if with_collect {
            let cap = slice.len().next_power_of_two();
            let start = hi_trees.len() as u32;
            hi_trees.resize(hi_trees.len() + cap * 2, u32::MAX);
            let base = start as usize;
            for (i, &si) in slice.iter().enumerate() {
                hi_trees[base + cap + i] = si;
            }
            for u in (1..cap).rev() {
                let a = hi_trees[base + u * 2];
                let b = hi_trees[base + u * 2 + 1];
                hi_trees[base + u] = match (a, b) {
                    (u32::MAX, x) | (x, u32::MAX) => x,
                    (a, b) => {
                        if segs[a as usize].hi >= segs[b as usize].hi {
                            a
                        } else {
                            b
                        }
                    }
                };
            }
            (start, cap as u32)
        } else {
            (0, 0)
        };
        let idx = nodes.len();
        nodes.push(SegNode {
            left: u32::MAX,
            right: u32::MAX,
            entry_start,
            entry_len,
            hi_tree_start,
            hi_tree_cap,
        });
        if r - l > 1 {
            let mid = l + (r - l) / 2;
            let left =
                Self::build_node(segs, l, mid, with_collect, nodes, entries, hi_trees) as u32;
            let right =
                Self::build_node(segs, mid, r, with_collect, nodes, entries, hi_trees) as u32;
            nodes[idx].left = left;
            nodes[idx].right = right;
        }
        idx
    }

    fn canonical_nodes(&self, idx_lo: usize, idx_hi: usize, out: &mut Vec<usize>) {
        if self.nodes.is_empty() || idx_lo >= idx_hi {
            return;
        }
        let mut stack = Vec::with_capacity(self.depth * 2 + 4);
        stack.push((0usize, 0usize, self.segs.len()));
        while let Some((u, nl, nr)) = stack.pop() {
            if nr <= idx_lo || idx_hi <= nl {
                continue;
            }
            if idx_lo <= nl && nr <= idx_hi {
                out.push(u);
                continue;
            }
            let node = self.nodes[u];
            let mid = nl + (nr - nl) / 2;
            if node.right != u32::MAX {
                stack.push((node.right as usize, mid, nr));
            }
            if node.left != u32::MAX {
                stack.push((node.left as usize, nl, mid));
            }
        }
    }

    fn node_entries(&self, node: SegNode) -> &[SegEntry] {
        let s = node.entry_start as usize;
        &self.entries[s..s + node.entry_len as usize]
    }

    fn any_in_int_range(
        &self,
        at_lo_gt: i128,
        at_hi_le: i128,
        perp_lo_gt: i128,
        perp_hi_le: i128,
        visits: &mut usize,
    ) -> bool {
        if self.segs.is_empty() || at_lo_gt >= at_hi_le {
            return false;
        }
        let idx_lo = self.segs.partition_point(|s| s.at <= at_lo_gt);
        let idx_hi = self.segs.partition_point(|s| s.at <= at_hi_le);
        if idx_lo >= idx_hi {
            *visits += 1;
            return false;
        }
        let mut canon = Vec::with_capacity(self.depth * 2 + 2);
        self.canonical_nodes(idx_lo, idx_hi, &mut canon);
        for u in canon {
            *visits += 1;
            let entries = self.node_entries(self.nodes[u]);
            let k = entries.partition_point(|e| self.segs[e.seg_idx as usize].lo <= perp_hi_le);
            if k > 0 && self.segs[entries[k - 1].pref_max_seg as usize].hi > perp_lo_gt {
                return true;
            }
        }
        false
    }

    fn any_in_f64_range(
        &self,
        at_lo: f64,
        at_hi: f64,
        perp_lo: f64,
        perp_hi: f64,
        space: &CoordSpace,
        vertical: bool,
    ) -> bool {
        if self.segs.is_empty() || at_lo >= at_hi || perp_lo >= perp_hi {
            return false;
        }
        let to_at = |v: i128| space.local_int_to_centered_f64(v, vertical);
        let to_perp = |v: i128| space.local_int_to_centered_f64(v, !vertical);
        let idx_lo = self.segs.partition_point(|s| to_at(s.at) <= at_lo);
        let idx_hi = self.segs.partition_point(|s| to_at(s.at) < at_hi);
        if idx_lo >= idx_hi {
            return false;
        }
        let mut canon = Vec::with_capacity(self.depth * 2 + 2);
        self.canonical_nodes(idx_lo, idx_hi, &mut canon);
        for u in canon {
            let entries = self.node_entries(self.nodes[u]);
            let k =
                entries.partition_point(|e| to_perp(self.segs[e.seg_idx as usize].lo) < perp_hi);
            if k > 0 && to_perp(self.segs[entries[k - 1].pref_max_seg as usize].hi) > perp_lo {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_in_int_range_budgeted(
        &self,
        at_lo_gt: i128,
        at_hi_le: i128,
        perp_lo_gt: i128,
        perp_hi_le: i128,
        sh: u32,
        out: &mut Vec<i128>,
        work_left: &mut usize,
    ) -> bool {
        if self.segs.is_empty() {
            return true;
        }
        debug_assert!(!self.hi_trees.is_empty());
        if !charge_budget(work_left, self.depth) {
            return false;
        }
        if at_lo_gt >= at_hi_le {
            return true;
        }
        let idx_lo = self.segs.partition_point(|s| s.at <= at_lo_gt);
        let idx_hi = self.segs.partition_point(|s| s.at <= at_hi_le);
        if idx_lo >= idx_hi {
            return true;
        }
        let count = idx_hi - idx_lo;
        let sub_depth = ceil_log2_nonzero(count);
        if !charge_budget(
            work_left,
            seg_canon_search_cost(self.depth, count, sub_depth),
        ) {
            return false;
        }
        let mut canon = Vec::with_capacity(self.depth * 2 + 2);
        self.canonical_nodes(idx_lo, idx_hi, &mut canon);
        let mut stack = Vec::with_capacity(self.depth * 2 + 4);
        let mut hits = 0usize;
        for u in canon {
            let node = self.nodes[u];
            let entries = self.node_entries(node);
            let k = entries.partition_point(|e| self.segs[e.seg_idx as usize].lo <= perp_hi_le);
            if k == 0 || self.segs[entries[k - 1].pref_max_seg as usize].hi <= perp_lo_gt {
                continue;
            }
            let cap = node.hi_tree_cap as usize;
            let base = node.hi_tree_start as usize;
            stack.clear();
            stack.push((1usize, 0usize, cap));
            while let Some((tu, nl, nr)) = stack.pop() {
                if nl >= k {
                    continue;
                }
                let hi_idx = self.hi_trees[base + tu];
                if hi_idx == u32::MAX || self.segs[hi_idx as usize].hi <= perp_lo_gt {
                    continue;
                }
                if nl + 1 == nr {
                    hits += 1;
                    if !charge_budget(work_left, seg_hit_cost(sub_depth, hits)) {
                        return false;
                    }
                    out.push(self.segs[entries[nl].seg_idx as usize].at << sh);
                } else {
                    let mid = nl + (nr - nl) / 2;
                    stack.push((tu * 2 + 1, mid, nr));
                    stack.push((tu * 2, nl, mid));
                }
            }
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_in_f64_range_budgeted(
        &self,
        at_lo: f64,
        at_hi: f64,
        perp_lo: f64,
        perp_hi: f64,
        space: &CoordSpace,
        vertical: bool,
        out: &mut Vec<f64>,
        work_left: &mut usize,
    ) -> bool {
        if self.segs.is_empty() {
            return true;
        }
        debug_assert!(!self.hi_trees.is_empty());
        if !charge_budget(work_left, self.depth) {
            return false;
        }
        if at_lo >= at_hi || perp_lo >= perp_hi {
            return true;
        }
        let to_at = |v: i128| space.local_int_to_centered_f64(v, vertical);
        let to_perp = |v: i128| space.local_int_to_centered_f64(v, !vertical);
        let idx_lo = self.segs.partition_point(|s| to_at(s.at) <= at_lo);
        let idx_hi = self.segs.partition_point(|s| to_at(s.at) < at_hi);
        if idx_lo >= idx_hi {
            return true;
        }
        let count = idx_hi - idx_lo;
        let sub_depth = ceil_log2_nonzero(count);
        if !charge_budget(
            work_left,
            seg_canon_search_cost(self.depth, count, sub_depth),
        ) {
            return false;
        }
        let mut canon = Vec::with_capacity(self.depth * 2 + 2);
        self.canonical_nodes(idx_lo, idx_hi, &mut canon);
        let mut stack = Vec::with_capacity(self.depth * 2 + 4);
        let mut hits = 0usize;
        for u in canon {
            let node = self.nodes[u];
            let entries = self.node_entries(node);
            let k =
                entries.partition_point(|e| to_perp(self.segs[e.seg_idx as usize].lo) < perp_hi);
            if k == 0 || to_perp(self.segs[entries[k - 1].pref_max_seg as usize].hi) <= perp_lo {
                continue;
            }
            let cap = node.hi_tree_cap as usize;
            let base = node.hi_tree_start as usize;
            stack.clear();
            stack.push((1usize, 0usize, cap));
            while let Some((tu, nl, nr)) = stack.pop() {
                if nl >= k {
                    continue;
                }
                let hi_idx = self.hi_trees[base + tu];
                if hi_idx == u32::MAX || to_perp(self.segs[hi_idx as usize].hi) <= perp_lo {
                    continue;
                }
                if nl + 1 == nr {
                    hits += 1;
                    if !charge_budget(work_left, seg_hit_cost(sub_depth, hits)) {
                        return false;
                    }
                    out.push(to_at(self.segs[entries[nl].seg_idx as usize].at));
                } else {
                    let mid = nl + (nr - nl) / 2;
                    stack.push((tu * 2 + 1, mid, nr));
                    stack.push((tu * 2, nl, mid));
                }
            }
        }
        true
    }
}

fn merge_collinear_segs(mut segs: Vec<(i128, i128, i128)>) -> Vec<SegItem> {
    segs.retain(|&(_, lo, hi)| lo < hi);
    segs.sort_unstable();
    let mut merged = Vec::with_capacity(segs.len());
    let mut i = 0usize;
    while i < segs.len() {
        let at = segs[i].0;
        let lo = segs[i].1;
        let mut hi = segs[i].2;
        i += 1;
        while i < segs.len() && segs[i].0 == at && segs[i].1 <= hi {
            hi = hi.max(segs[i].2);
            i += 1;
        }
        merged.push(SegItem { at, lo, hi });
    }
    merged
}

impl BoundaryBvh {
    /// Builds a pair of `BoundaryBvh` trees (vertical + horizontal) after
    /// merging collinear segments and checking their combined exact slot
    /// demand against `slots_left` before allocating either tree.
    pub(crate) fn build_merged_pair_budgeted(
        v_segs: Vec<(i128, i128, i128)>,
        h_segs: Vec<(i128, i128, i128)>,
        slots_left: &mut usize,
    ) -> Result<(Self, Self), ()> {
        let vm = merge_collinear_segs(v_segs);
        let hm = merge_collinear_segs(h_segs);
        let Some((ve, vh)) = seg_level_tree_exact_sizes(vm.len(), true) else {
            *slots_left = 0;
            return Err(());
        };
        let Some((he, hh)) = seg_level_tree_exact_sizes(hm.len(), true) else {
            *slots_left = 0;
            return Err(());
        };
        let needed = ve.saturating_add(vh).saturating_add(he).saturating_add(hh);
        if needed > *slots_left {
            *slots_left = 0;
            return Err(());
        }
        let v_bvh = if vm.is_empty() {
            Self::default()
        } else {
            Self {
                levels: vec![(0, SegLevelTree::build_budgeted(vm, true, slots_left)?)],
            }
        };
        let h_bvh = if hm.is_empty() {
            Self::default()
        } else {
            Self {
                levels: vec![(0, SegLevelTree::build_budgeted(hm, true, slots_left)?)],
            }
        };
        Ok((v_bvh, h_bvh))
    }

    /// Builds a `BoundaryBvh` from piece-local `(at, lo, hi)` segments after
    /// merging collinear overlapping or touching segments along each line,
    /// charging exact `entries + hi_trees` slots against `slots_left` before
    /// allocating.
    #[cfg(test)]
    pub(crate) fn build_merged_budgeted(
        segs: Vec<(i128, i128, i128)>,
        slots_left: &mut usize,
    ) -> Result<Self, ()> {
        let merged = merge_collinear_segs(segs);
        if merged.is_empty() {
            Ok(Self::default())
        } else {
            Ok(Self {
                levels: vec![(0, SegLevelTree::build_budgeted(merged, true, slots_left)?)],
            })
        }
    }

    /// Builds a level-indexed `BoundaryBvh` from piece-local
    /// `(at, lo, hi, target_level)` segments, merging collinear overlapping or
    /// touching segments per `(target_level, at)` and charging exact `entries`
    /// slots against `slots_left` before allocating.
    pub(crate) fn build_merged_with_levels_budgeted(
        mut segs: Vec<(i128, i128, i128, u8)>,
        slots_left: &mut usize,
    ) -> Result<Self, ()> {
        segs.retain(|&(_, lo, hi, _)| lo < hi);
        if segs.is_empty() {
            return Ok(Self::default());
        }
        segs.sort_unstable_by_key(|&(at, lo, hi, lvl)| (lvl, at, lo, hi));
        let mut merged_groups: Vec<(u8, Vec<SegItem>)> = Vec::new();
        let mut needed = 0usize;
        let mut i = 0usize;
        while i < segs.len() {
            let lvl = segs[i].3;
            let mut group = Vec::new();
            while i < segs.len() && segs[i].3 == lvl {
                group.push((segs[i].0, segs[i].1, segs[i].2));
                i += 1;
            }
            let merged = merge_collinear_segs(group);
            if !merged.is_empty() {
                let Some((e_len, h_len)) = seg_level_tree_exact_sizes(merged.len(), false) else {
                    *slots_left = 0;
                    return Err(());
                };
                needed = needed.saturating_add(e_len.saturating_add(h_len));
                if needed > *slots_left {
                    *slots_left = 0;
                    return Err(());
                }
                merged_groups.push((lvl, merged));
            }
        }
        let mut levels = Vec::with_capacity(merged_groups.len());
        for (lvl, merged) in merged_groups {
            levels.push((
                lvl,
                SegLevelTree::build_budgeted(merged, false, slots_left)?,
            ));
        }
        Ok(Self { levels })
    }

    /// Collects scaled `x` coordinates of vertical clip segments strictly
    /// crossing `interior(Q)`, charging `D_4`-invariant range-tree work to
    /// `work_left`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_vertical_in_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<i128>,
        work_left: &mut usize,
    ) -> bool {
        if qx0 >= qx1 || qy0 >= qy1 {
            return true;
        }
        let at_lo_gt = qx0 >> sh;
        let at_hi_le = (qx1 - 1) >> sh;
        let perp_lo_gt = qy0 >> sh;
        let perp_hi_le = (qy1 - 1) >> sh;
        for (_, tree) in &self.levels {
            if !tree.collect_in_int_range_budgeted(
                at_lo_gt, at_hi_le, perp_lo_gt, perp_hi_le, sh, out, work_left,
            ) {
                return false;
            }
        }
        true
    }

    /// Collects scaled `y` coordinates of horizontal clip segments strictly
    /// crossing `interior(Q)`, charging `D_4`-invariant range-tree work to
    /// `work_left`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_horizontal_in_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<i128>,
        work_left: &mut usize,
    ) -> bool {
        if qx0 >= qx1 || qy0 >= qy1 {
            return true;
        }
        let at_lo_gt = qy0 >> sh;
        let at_hi_le = (qy1 - 1) >> sh;
        let perp_lo_gt = qx0 >> sh;
        let perp_hi_le = (qx1 - 1) >> sh;
        for (_, tree) in &self.levels {
            if !tree.collect_in_int_range_budgeted(
                at_lo_gt, at_hi_le, perp_lo_gt, perp_hi_le, sh, out, work_left,
            ) {
                return false;
            }
        }
        true
    }

    pub(crate) fn collect_vertical_in_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<f64>,
        work_left: &mut usize,
    ) -> bool {
        for (_, tree) in &self.levels {
            if !tree
                .collect_in_f64_range_budgeted(q[0], q[2], q[1], q[3], space, true, out, work_left)
            {
                return false;
            }
        }
        true
    }

    pub(crate) fn collect_horizontal_in_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<f64>,
        work_left: &mut usize,
    ) -> bool {
        for (_, tree) in &self.levels {
            if !tree
                .collect_in_f64_range_budgeted(q[1], q[3], q[0], q[2], space, false, out, work_left)
            {
                return false;
            }
        }
        true
    }

    /// True iff any vertical boundary segment with `target_level < cur_level`
    /// strictly crosses `interior(Q)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_vertical_in_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        sh: u32,
    ) -> bool {
        let mut visits = 0usize;
        self.any_vertical_in_scaled_counted(qx0, qy0, qx1, qy1, cur_level, sh, &mut visits)
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_vertical_in_scaled_visits(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        sh: u32,
    ) -> (bool, usize) {
        let mut visits = 0usize;
        let hit =
            self.any_vertical_in_scaled_counted(qx0, qy0, qx1, qy1, cur_level, sh, &mut visits);
        (hit, visits)
    }

    #[allow(clippy::too_many_arguments)]
    fn any_vertical_in_scaled_counted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        sh: u32,
        visits: &mut usize,
    ) -> bool {
        if cur_level == 0 || qx0 >= qx1 || qy0 >= qy1 {
            return false;
        }
        let at_lo_gt = qx0 >> sh;
        let at_hi_le = (qx1 - 1) >> sh;
        let perp_lo_gt = qy0 >> sh;
        let perp_hi_le = (qy1 - 1) >> sh;
        for (lvl, tree) in &self.levels {
            if *lvl >= cur_level {
                break;
            }
            if tree.any_in_int_range(at_lo_gt, at_hi_le, perp_lo_gt, perp_hi_le, visits) {
                return true;
            }
        }
        false
    }

    /// True iff any horizontal boundary segment with `target_level < cur_level`
    /// strictly crosses `interior(Q)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_horizontal_in_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        sh: u32,
    ) -> bool {
        if cur_level == 0 || qx0 >= qx1 || qy0 >= qy1 {
            return false;
        }
        let at_lo_gt = qy0 >> sh;
        let at_hi_le = (qy1 - 1) >> sh;
        let perp_lo_gt = qx0 >> sh;
        let perp_hi_le = (qx1 - 1) >> sh;
        let mut visits = 0usize;
        for (lvl, tree) in &self.levels {
            if *lvl >= cur_level {
                break;
            }
            if tree.any_in_int_range(at_lo_gt, at_hi_le, perp_lo_gt, perp_hi_le, &mut visits) {
                return true;
            }
        }
        false
    }

    pub(crate) fn any_vertical_in_f64(
        &self,
        q: &[f64; 4],
        cur_level: u8,
        space: &CoordSpace,
    ) -> bool {
        if cur_level == 0 {
            return false;
        }
        for (lvl, tree) in &self.levels {
            if *lvl >= cur_level {
                break;
            }
            if tree.any_in_f64_range(q[0], q[2], q[1], q[3], space, true) {
                return true;
            }
        }
        false
    }

    pub(crate) fn any_horizontal_in_f64(
        &self,
        q: &[f64; 4],
        cur_level: u8,
        space: &CoordSpace,
    ) -> bool {
        if cur_level == 0 {
            return false;
        }
        for (lvl, tree) in &self.levels {
            if *lvl >= cur_level {
                break;
            }
            if tree.any_in_f64_range(q[1], q[3], q[0], q[2], space, false) {
                return true;
            }
        }
        false
    }
}

/// Static `D_4`-symmetric 2D BVH over exact `i128` 2D points (used for concave
/// corners and doubled-integer pin exits).
#[derive(Clone, Debug, Default)]
pub(crate) struct Point2dBvh {
    nodes: Vec<Point2dNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Point2dNode {
    x0: i128,
    y0: i128,
    x1: i128,
    y1: i128,
    start: u32,
    len: u32,
    is_leaf: bool,
}

impl Point2dBvh {
    pub(crate) fn build(points: &[(i128, i128)]) -> Self {
        let mut items: Vec<(i128, i128, usize)> = points
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| (x, y, i))
            .collect();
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
        items: &mut [(i128, i128, usize)],
        nodes: &mut Vec<Point2dNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let (mut x0, mut y0, mut x1, mut y1) = (items[0].0, items[0].1, items[0].0, items[0].1);
        for &(x, y, _) in &items[1..] {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| [it.0, it.1, 0, 0])
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, _, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(Point2dNode {
                x0,
                y0,
                x1,
                y1,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(Point2dNode {
            x0,
            y0,
            x1,
            y1,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    fn push_children(&self, node: &Point2dNode, stack: &mut Vec<usize>) {
        let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
        for &child in slice.iter().rev() {
            stack.push(child);
        }
    }

    fn leaf_slice(&self, node: &Point2dNode) -> &[usize] {
        &self.leaf_items[node.start as usize..(node.start + node.len) as usize]
    }

    /// True iff any point lies inside the open box `(qx0, qx1) × (qy0, qy1)`
    /// (points scaled by `1 << point_shift`, e.g. `point_shift = sh` for nm
    /// points or `sh - 1` for doubled-integer points).
    pub(crate) fn any_in_open_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        point_shift: u32,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let n = &self.nodes[idx];
            if !((n.x1 << point_shift) > qx0
                && (n.x0 << point_shift) < qx1
                && (n.y1 << point_shift) > qy0
                && (n.y0 << point_shift) < qy1)
            {
                continue;
            }
            if n.is_leaf {
                return true;
            }
            self.push_children(n, &mut stack);
        }
        false
    }

    pub(crate) fn any_in_open_f64(
        &self,
        qx0: f64,
        qy0: f64,
        qx1: f64,
        qy1: f64,
        doubled: bool,
        space: &CoordSpace,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let to_f64 = |v: i128, along_x: bool| -> f64 {
            let span = if along_x { space.width } else { space.height };
            if doubled {
                (v - span) as f64 * 0.5
            } else {
                (2 * v - span) as f64 * 0.5
            }
        };
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let n = &self.nodes[idx];
            let (nx0, nx1) = (to_f64(n.x0, true), to_f64(n.x1, true));
            let (ny0, ny1) = (to_f64(n.y0, false), to_f64(n.y1, false));
            if !(nx1 > qx0 && nx0 < qx1 && ny1 > qy0 && ny0 < qy1) {
                continue;
            }
            if n.is_leaf {
                return true;
            }
            self.push_children(n, &mut stack);
        }
        false
    }

    /// Collects every point inside the closed box `[qx0, qx1] × [qy0, qy1]`.
    pub(crate) fn collect_in_closed_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        point_shift: u32,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        let _ = self.collect_in_closed_scaled_budgeted(
            qx0,
            qy0,
            qx1,
            qy1,
            point_shift,
            out,
            &mut unlimited,
        );
    }

    /// Budgeted variant of [`Self::collect_in_closed_scaled`]; returns `false`
    /// if `visits_left` is exhausted during traversal.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_in_closed_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        point_shift: u32,
        out: &mut Vec<usize>,
        visits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(visits_left, 1) {
                return false;
            }
            let n = &self.nodes[idx];
            if !((n.x1 << point_shift) >= qx0
                && (n.x0 << point_shift) <= qx1
                && (n.y1 << point_shift) >= qy0
                && (n.y0 << point_shift) <= qy1)
            {
                continue;
            }
            if n.is_leaf {
                let items = self.leaf_slice(n);
                if !charge_budget(visits_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(n, &mut stack);
            }
        }
        true
    }

    pub(crate) fn collect_in_closed_f64_budgeted(
        &self,
        q: &[f64; 4],
        doubled: bool,
        space: &CoordSpace,
        out: &mut Vec<usize>,
        work_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let to_f64 = |v: i128, along_x: bool| -> f64 {
            let span = if along_x { space.width } else { space.height };
            if doubled {
                (v - span) as f64 * 0.5
            } else {
                (2 * v - span) as f64 * 0.5
            }
        };
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(work_left, 1) {
                return false;
            }
            let n = &self.nodes[idx];
            let (nx0, nx1) = (to_f64(n.x0, true), to_f64(n.x1, true));
            let (ny0, ny1) = (to_f64(n.y0, false), to_f64(n.y1, false));
            if !(nx1 >= q[0] && nx0 <= q[2] && ny1 >= q[1] && ny0 <= q[3]) {
                continue;
            }
            if n.is_leaf {
                let items = self.leaf_slice(n);
                if !charge_budget(work_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(n, &mut stack);
            }
        }
        true
    }

    pub(crate) fn collect_in_closed_f64(
        &self,
        q: &[f64; 4],
        doubled: bool,
        space: &CoordSpace,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_in_closed_f64_budgeted(q, doubled, space, out, &mut unlimited);
    }
}

/// Static `D_4`-symmetric 2D BVH over piece-local `LocalIRect` features (cuts
/// `B_k` or `Face`s `F_k`) with per-feature adaptive target levels
/// (`h_target = h_fine * 2^lvl`), supporting exact halo-outside-interior
/// refinement queries and budgeted overlap lookup.
#[derive(Clone, Debug, Default)]
pub(crate) struct LocalRectBvh {
    levels: Vec<u8>,
    nodes: Vec<LocalRectNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct LocalRectNode {
    bbox: LocalIRect,
    inner_bbox: LocalIRect,
    min_target_level: u8,
    max_target_level: u8,
    start: u32,
    len: u32,
    is_leaf: bool,
}

impl LocalRectBvh {
    pub(crate) fn build(entries: Vec<(LocalIRect, u8)>) -> Self {
        let levels: Vec<u8> = entries.iter().map(|&(_, lvl)| lvl).collect();
        let mut items: Vec<(LocalIRect, u8, usize)> = entries
            .into_iter()
            .enumerate()
            .map(|(i, (r, lvl))| (r, lvl, i))
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, &mut child_pool, &mut leaf_items);
        }
        Self {
            levels,
            nodes,
            child_pool,
            leaf_items,
        }
    }

    fn build_slice(
        items: &mut [(LocalIRect, u8, usize)],
        nodes: &mut Vec<LocalRectNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        let mut inner_bbox = items[0].0;
        let mut min_lvl = items[0].1;
        let mut max_lvl = items[0].1;
        for &(r, lvl, _) in &items[1..] {
            bbox = bbox.union(r);
            inner_bbox = LocalIRect {
                x0: inner_bbox.x0.max(r.x0),
                y0: inner_bbox.y0.max(r.y0),
                x1: inner_bbox.x1.min(r.x1),
                y1: inner_bbox.y1.min(r.y1),
            };
            min_lvl = min_lvl.min(lvl);
            max_lvl = max_lvl.max(lvl);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| it.0.sym_key())
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, _, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(LocalRectNode {
                bbox,
                inner_bbox,
                min_target_level: min_lvl,
                max_target_level: max_lvl,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(LocalRectNode {
            bbox,
            inner_bbox,
            min_target_level: min_lvl,
            max_target_level: max_lvl,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    fn push_children(&self, node: &LocalRectNode, stack: &mut Vec<usize>) {
        let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
        for &child in slice.iter().rev() {
            stack.push(child);
        }
    }

    fn leaf_slice(&self, node: &LocalRectNode) -> &[usize] {
        &self.leaf_items[node.start as usize..(node.start + node.len) as usize]
    }

    /// True iff some stored feature `R` has `target_level < cur_level`, overlaps
    /// `Q` grown by its own halo (`h_fine_s << target_level` when `with_halo`,
    /// else `0`), and does not wholly contain `Q`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_needs_refine_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        h_fine_s: i128,
        with_halo: bool,
        sh: u32,
    ) -> bool {
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let n = &self.nodes[idx];
            if n.min_target_level >= cur_level {
                continue;
            }
            let halo_lvl = n.max_target_level.min(cur_level - 1);
            let halo = if with_halo { h_fine_s << halo_lvl } else { 0 };
            if !n
                .bbox
                .overlaps_scaled(qx0 - halo, qy0 - halo, qx1 + halo, qy1 + halo, sh)
            {
                continue;
            }
            if n.inner_bbox.x0 < n.inner_bbox.x1
                && n.inner_bbox.y0 < n.inner_bbox.y1
                && n.inner_bbox.contains_scaled(qx0, qy0, qx1, qy1, sh)
            {
                continue;
            }
            if n.is_leaf {
                if n.bbox.contains_scaled(qx0, qy0, qx1, qy1, sh) {
                    continue;
                }
                for &item in self.leaf_slice(n) {
                    let lvl = self.levels[item];
                    if lvl < cur_level {
                        let ih = if with_halo { h_fine_s << lvl } else { 0 };
                        if n.bbox
                            .overlaps_scaled(qx0 - ih, qy0 - ih, qx1 + ih, qy1 + ih, sh)
                        {
                            return true;
                        }
                    }
                }
            } else {
                self.push_children(n, &mut stack);
            }
        }
        false
    }

    pub(crate) fn any_needs_refine_f64(
        &self,
        q: &[f64; 4],
        cur_level: u8,
        h_fine: f64,
        with_halo: bool,
        space: &CoordSpace,
    ) -> bool {
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let n = &self.nodes[idx];
            if n.min_target_level >= cur_level {
                continue;
            }
            let halo_lvl = n.max_target_level.min(cur_level - 1);
            let halo = if with_halo {
                h_fine * (1u64 << halo_lvl) as f64
            } else {
                0.0
            };
            let g = [q[0] - halo, q[1] - halo, q[2] + halo, q[3] + halo];
            if !n.bbox.overlaps_centered_f64(&g, space) {
                continue;
            }
            if n.inner_bbox.x0 < n.inner_bbox.x1
                && n.inner_bbox.y0 < n.inner_bbox.y1
                && n.inner_bbox.contains_centered_f64(q, space)
            {
                continue;
            }
            if n.is_leaf {
                if n.bbox.contains_centered_f64(q, space) {
                    continue;
                }
                for &item in self.leaf_slice(n) {
                    let lvl = self.levels[item];
                    if lvl < cur_level {
                        let ih = if with_halo {
                            h_fine * (1u64 << lvl) as f64
                        } else {
                            0.0
                        };
                        let gi = [q[0] - ih, q[1] - ih, q[2] + ih, q[3] + ih];
                        if n.bbox.overlaps_centered_f64(&gi, space) {
                            return true;
                        }
                    }
                }
            } else {
                self.push_children(n, &mut stack);
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_overlapping_scaled_budgeted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<usize>,
        visits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(visits_left, 1) {
                return false;
            }
            let n = &self.nodes[idx];
            if !n.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if n.is_leaf {
                let items = self.leaf_slice(n);
                if !charge_budget(visits_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(n, &mut stack);
            }
        }
        true
    }

    pub(crate) fn collect_overlapping_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<usize>,
        visits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(visits_left, 1) {
                return false;
            }
            let n = &self.nodes[idx];
            if !n.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if n.is_leaf {
                let items = self.leaf_slice(n);
                if !charge_budget(visits_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                self.push_children(n, &mut stack);
            }
        }
        true
    }
}

/// Static `D_4`-symmetric 2D BVH over world-coordinate `geometry::Rect` boxes
/// (e.g. per-layer piece bounding boxes during source attachment) using exact
/// `i128` rank-partition splitting so visit budgets stay invariant under
/// rotation, reflection, and translation.
#[derive(Clone, Debug, Default)]
pub(crate) struct WorldRectBvh {
    nodes: Vec<WorldRectNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct WorldRectNode {
    bbox: Rect,
    uniform_tag: Option<usize>,
    start: u32,
    len: u32,
    is_leaf: bool,
}

fn world_rect_sym_key(r: &Rect) -> [i128; 4] {
    [
        i128::from(r.x0) + i128::from(r.x1),
        i128::from(r.y0) + i128::from(r.y1),
        i128::from(r.x1) - i128::from(r.x0),
        i128::from(r.y1) - i128::from(r.y0),
    ]
}

impl WorldRectBvh {
    pub(crate) fn build(mut items: Vec<(Rect, usize)>) -> Self {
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
        items: &mut [(Rect, usize)],
        nodes: &mut Vec<WorldRectNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        let first_tag = items[0].1;
        let mut all_same_tag = true;
        for &(r, tag) in &items[1..] {
            bbox = bbox.union(&r);
            if tag != first_tag {
                all_same_tag = false;
            }
        }
        let uniform_tag = all_same_tag.then_some(first_tag);
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| world_rect_sym_key(&it.0))
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(WorldRectNode {
                bbox,
                uniform_tag,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(WorldRectNode {
            bbox,
            uniform_tag,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    pub(crate) fn collect_overlapping_budgeted(
        &self,
        query: &Rect,
        out: &mut Vec<usize>,
        visits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(visits_left, 1) {
                return false;
            }
            let node = &self.nodes[idx];
            if !node.bbox.overlaps(query) {
                continue;
            }
            if node.is_leaf {
                let items = &self.leaf_items[node.start as usize..(node.start + node.len) as usize];
                if !charge_budget(visits_left, items.len().saturating_sub(1)) {
                    return false;
                }
                out.extend_from_slice(items);
            } else {
                let children =
                    &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        true
    }

    /// Level-by-level BFS distinct-tag collection over rectangles matching
    /// `pred`, deferring `tag_stamped` updates to the end of each depth level
    /// so visit counts, pair counts, and refusals are `D_4`-invariant.
    fn collect_distinct_tags_bfs_budgeted(
        &self,
        pred: impl Fn(&Rect) -> bool,
        stamp: usize,
        tag_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        if !charge_budget(visits_left, 1) {
            return Err(OverlapBudgetExceeded::Visits);
        }
        let root = &self.nodes[0];
        if !pred(&root.bbox) {
            return Ok(());
        }
        let mut found_tags = Vec::new();
        if root.is_leaf {
            if let Some(t) = root.uniform_tag {
                if tag_stamped[t] != stamp {
                    found_tags.push(t);
                }
            } else {
                let items = &self.leaf_items[root.start as usize..(root.start + root.len) as usize];
                if !charge_budget(visits_left, items.len().saturating_sub(1)) {
                    return Err(OverlapBudgetExceeded::Visits);
                }
                for &tag in items {
                    if tag_stamped[tag] != stamp {
                        found_tags.push(tag);
                    }
                }
            }
            return commit_bfs_tags(&mut found_tags, stamp, tag_stamped, pairs_left, out);
        }
        let mut level = vec![0usize];
        let mut next = Vec::new();
        while !level.is_empty() {
            level.retain(|&idx| {
                self.nodes[idx]
                    .uniform_tag
                    .is_none_or(|t| tag_stamped[t] != stamp)
            });
            if level.is_empty() {
                break;
            }
            let children_total: usize = level.iter().map(|&idx| self.nodes[idx].len as usize).sum();
            if !charge_budget(visits_left, children_total) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            next.clear();
            found_tags.clear();
            let mut extra_leaf_visits = 0usize;
            for &idx in &level {
                let node = &self.nodes[idx];
                let children =
                    &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in children {
                    let cn = &self.nodes[child];
                    if cn.uniform_tag.is_some_and(|t| tag_stamped[t] == stamp) || !pred(&cn.bbox) {
                        continue;
                    }
                    if cn.is_leaf {
                        if let Some(t) = cn.uniform_tag {
                            if tag_stamped[t] != stamp {
                                found_tags.push(t);
                            }
                        } else {
                            extra_leaf_visits = extra_leaf_visits
                                .saturating_add((cn.len as usize).saturating_sub(1));
                            let items =
                                &self.leaf_items[cn.start as usize..(cn.start + cn.len) as usize];
                            for &tag in items {
                                if tag_stamped[tag] != stamp {
                                    found_tags.push(tag);
                                }
                            }
                        }
                    } else {
                        next.push(child);
                    }
                }
            }
            if !charge_budget(visits_left, extra_leaf_visits) {
                return Err(OverlapBudgetExceeded::Visits);
            }
            commit_bfs_tags(&mut found_tags, stamp, tag_stamped, pairs_left, out)?;
            std::mem::swap(&mut level, &mut next);
        }
        Ok(())
    }

    pub(crate) fn collect_distinct_tags_overlapping_budgeted(
        &self,
        query: &Rect,
        stamp: usize,
        tag_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        out: &mut Vec<usize>,
    ) -> Result<(), OverlapBudgetExceeded> {
        self.collect_distinct_tags_bfs_budgeted(
            |bbox| bbox.overlaps(query),
            stamp,
            tag_stamped,
            visits_left,
            pairs_left,
            out,
        )
    }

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
        self.collect_distinct_tags_bfs_budgeted(
            |bbox| {
                2 * i128::from(bbox.x0) <= x2
                    && x2 <= 2 * i128::from(bbox.x1)
                    && 2 * i128::from(bbox.y0) <= y2
                    && y2 <= 2 * i128::from(bbox.y1)
            },
            stamp,
            tag_stamped,
            visits_left,
            pairs_left,
            out,
        )
    }
}

fn commit_bfs_tags(
    found_tags: &mut Vec<usize>,
    stamp: usize,
    tag_stamped: &mut [usize],
    pairs_left: &mut usize,
    out: &mut Vec<usize>,
) -> Result<(), OverlapBudgetExceeded> {
    if found_tags.is_empty() {
        return Ok(());
    }
    found_tags.sort_unstable();
    found_tags.dedup();
    if found_tags.len() > *pairs_left {
        *pairs_left = 0;
        return Err(OverlapBudgetExceeded::Pairs);
    }
    *pairs_left -= found_tags.len();
    for &tag in found_tags.iter() {
        tag_stamped[tag] = stamp;
        out.push(tag);
    }
    Ok(())
}
