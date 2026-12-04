// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Static `D_4`-symmetric 2D rank-partition BVHs over exact piece-local maximal
//! strips (`StripBvh`), merged boundary segments (`BoundaryBvh`), exact integer
//! points (`Point2dBvh`), and feature rectangles (`LocalRectBvh`) supporting
//! width-adaptive quadtree refinement, 2:1 balance checks, budgeted leaf
//! clipping, range-filtered chord probes, and chord-wide `poly` clearances.

use geometry::Rect;

use super::coords::{CoordSpace, ExactCoord};
use crate::Raised;
use crate::exact::S384;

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
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(work_left, 1) {
                return Err(());
            }
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if node.is_leaf {
                return Ok(true);
            }
            self.push_children(node, &mut stack);
        }
        Ok(false)
    }

    pub(crate) fn overlaps_centered_f64(&self, q: &[f64; 4], space: &CoordSpace) -> bool {
        let mut unlimited = usize::MAX;
        self.overlaps_centered_f64_budgeted(q, space, &mut unlimited)
            .unwrap_or(false)
    }

    pub(crate) fn overlaps_centered_f64_budgeted(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        work_left: &mut usize,
    ) -> Result<bool, ()> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if !charge_budget(work_left, 1) {
                return Err(());
            }
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if node.is_leaf {
                return Ok(true);
            }
            self.push_children(node, &mut stack);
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

    /// True iff exact piece-local doubled integer point `(dx2, dy2)` lies in
    /// the closed union `closed(U)`.
    pub(crate) fn closed_contains_doubled(&self, dx2: i128, dy2: i128) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            let b = node.bbox;
            if !(2 * b.x0 <= dx2 && dx2 <= 2 * b.x1 && 2 * b.y0 <= dy2 && dy2 <= 2 * b.y1) {
                continue;
            }
            if node.is_leaf {
                return true;
            }
            self.push_children(node, &mut stack);
        }
        false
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
    /// in nm from vertical chord `{x_local} × (y_lo, y_hi)` to `∂U` across
    /// `H_strips`, charging every visited BVH node to `take_steps`.
    pub(crate) fn chord_clearances_at_x_budgeted(
        &self,
        x_local: f64,
        y_lo: f64,
        y_hi: f64,
        space: &CoordSpace,
        centered: bool,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Option<(f64, f64)>, Raised> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let mut dist_left = f64::INFINITY;
        let mut dist_right = f64::INFINITY;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let [bx0, by0, bx1, by1] = if centered {
                node.bbox.to_centered_f64(space)
            } else {
                [
                    node.bbox.x0 as f64,
                    node.bbox.y0 as f64,
                    node.bbox.x1 as f64,
                    node.bbox.y1 as f64,
                ]
            };
            if !(bx0 < x_local && x_local < bx1 && by0 < y_hi && y_lo < by1) {
                continue;
            }
            if node.is_leaf {
                dist_left = dist_left.min(x_local - bx0);
                dist_right = dist_right.min(bx1 - x_local);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        Ok((dist_left.is_finite() && dist_right.is_finite()).then_some((dist_left, dist_right)))
    }

    /// Chord-wide minimum lower and upper clearances `(dist_low, dist_high)`
    /// in nm from horizontal chord `(x_lo, x_hi) × {y_local}` to `∂U` across
    /// `V_strips`, charging every visited BVH node to `take_steps`.
    pub(crate) fn chord_clearances_at_y_budgeted(
        &self,
        y_local: f64,
        x_lo: f64,
        x_hi: f64,
        space: &CoordSpace,
        centered: bool,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Option<(f64, f64)>, Raised> {
        if self.nodes.is_empty() {
            return Ok(None);
        }
        let mut dist_low = f64::INFINITY;
        let mut dist_high = f64::INFINITY;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let [bx0, by0, bx1, by1] = if centered {
                node.bbox.to_centered_f64(space)
            } else {
                [
                    node.bbox.x0 as f64,
                    node.bbox.y0 as f64,
                    node.bbox.x1 as f64,
                    node.bbox.y1 as f64,
                ]
            };
            if !(by0 < y_local && y_local < by1 && bx0 < x_hi && x_lo < bx1) {
                continue;
            }
            if node.is_leaf {
                dist_low = dist_low.min(y_local - by0);
                dist_high = dist_high.min(by1 - y_local);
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

/// Static `D_4`-symmetric 2D BVH over canonically merged vertical or horizontal
/// boundary segments (`∂U ∪ ∂B_k ∪ ∂F_k` in piece-local `i128` nm) for fast,
/// budgeted leaf-local clipping.
#[derive(Clone, Debug, Default)]
pub(crate) struct BoundaryBvh {
    nodes: Vec<BoundaryBvhNode>,
    child_pool: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct BoundaryBvhNode {
    bbox: LocalIRect,
    at: i128,
    min_level: u8,
    start: u32,
    len: u32,
    is_leaf: bool,
}

impl BoundaryBvh {
    /// Builds a `BoundaryBvh` from piece-local `(at, lo, hi)` segments after
    /// merging collinear overlapping or touching segments along each line.
    pub(crate) fn build_merged(segs: Vec<(i128, i128, i128)>, vertical: bool) -> Self {
        Self::build_merged_with_levels(
            segs.into_iter()
                .map(|(at, lo, hi)| (at, lo, hi, 0))
                .collect(),
            vertical,
        )
    }

    /// Builds a `BoundaryBvh` from piece-local `(at, lo, hi, target_level)`
    /// segments, merging collinear overlapping or touching segments per
    /// `(at, target_level)` and recording subtree minimum `target_level`.
    pub(crate) fn build_merged_with_levels(
        mut segs: Vec<(i128, i128, i128, u8)>,
        vertical: bool,
    ) -> Self {
        segs.retain(|&(_, lo, hi, _)| lo < hi);
        segs.sort_unstable_by_key(|&(at, lo, hi, lvl)| (at, lvl, lo, hi));
        let mut merged: Vec<(LocalIRect, i128, u8)> = Vec::with_capacity(segs.len());
        let mut i = 0usize;
        while i < segs.len() {
            let at = segs[i].0;
            let lo = segs[i].1;
            let mut hi = segs[i].2;
            let lvl = segs[i].3;
            i += 1;
            while i < segs.len() && segs[i].0 == at && segs[i].3 == lvl && segs[i].1 <= hi {
                hi = hi.max(segs[i].2);
                i += 1;
            }
            let bbox = if vertical {
                LocalIRect {
                    x0: at,
                    y0: lo,
                    x1: at,
                    y1: hi,
                }
            } else {
                LocalIRect {
                    x0: lo,
                    y0: at,
                    x1: hi,
                    y1: at,
                }
            };
            merged.push((bbox, at, lvl));
        }
        let mut nodes = Vec::with_capacity(merged.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(merged.len().saturating_mul(2));
        if !merged.is_empty() {
            Self::build_slice(&mut merged, &mut nodes, &mut child_pool);
        }
        Self { nodes, child_pool }
    }

    fn build_slice(
        items: &mut [(LocalIRect, i128, u8)],
        nodes: &mut Vec<BoundaryBvhNode>,
        child_pool: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        let mut min_level = items[0].2;
        for &(r, _, lvl) in &items[1..] {
            bbox = bbox.union(r);
            min_level = min_level.min(lvl);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_i128(items, |it| it.0.sym_key())
        };
        if n_ranges <= 1 {
            let idx = nodes.len();
            nodes.push(BoundaryBvhNode {
                bbox,
                at: items[0].1,
                min_level,
                start: 0,
                len: 0,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(BoundaryBvhNode {
            bbox,
            at: 0,
            min_level,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    fn push_children(&self, node: &BoundaryBvhNode, stack: &mut Vec<usize>) {
        let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
        for &child in slice.iter().rev() {
            stack.push(child);
        }
    }

    /// Collects scaled `x` coordinates of vertical clip segments strictly
    /// crossing `interior(Q)`, charging visited nodes to `work_left`.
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
            let b = node.bbox;
            if !((b.x1 << sh) > qx0
                && (b.x0 << sh) < qx1
                && (b.y0 << sh) < qy1
                && qy0 < (b.y1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                let x_s = node.at << sh;
                if qx0 < x_s && x_s < qx1 {
                    out.push(x_s);
                }
            } else {
                self.push_children(node, &mut stack);
            }
        }
        true
    }

    /// Collects scaled `y` coordinates of horizontal clip segments strictly
    /// crossing `interior(Q)`, charging visited nodes to `work_left`.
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
            let b = node.bbox;
            if !((b.y1 << sh) > qy0
                && (b.y0 << sh) < qy1
                && (b.x0 << sh) < qx1
                && qx0 < (b.x1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                let y_s = node.at << sh;
                if qy0 < y_s && y_s < qy1 {
                    out.push(y_s);
                }
            } else {
                self.push_children(node, &mut stack);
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
            let b = node.bbox.to_centered_f64(space);
            if !(b[2] > q[0] && b[0] < q[2] && b[1] < q[3] && q[1] < b[3]) {
                continue;
            }
            if node.is_leaf {
                if q[0] < b[0] && b[0] < q[2] {
                    out.push(b[0]);
                }
            } else {
                self.push_children(node, &mut stack);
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
            let b = node.bbox.to_centered_f64(space);
            if !(b[3] > q[1] && b[1] < q[3] && b[0] < q[2] && q[0] < b[2]) {
                continue;
            }
            if node.is_leaf {
                if q[1] < b[1] && b[1] < q[3] {
                    out.push(b[1]);
                }
            } else {
                self.push_children(node, &mut stack);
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
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            *visits += 1;
            let node = &self.nodes[idx];
            if node.min_level >= cur_level {
                continue;
            }
            let b = node.bbox;
            if !((b.x1 << sh) > qx0
                && (b.x0 << sh) < qx1
                && (b.y0 << sh) < qy1
                && qy0 < (b.y1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                let x_s = node.at << sh;
                if qx0 < x_s && x_s < qx1 {
                    return true;
                }
            } else {
                self.push_children(node, &mut stack);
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
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if node.min_level >= cur_level {
                continue;
            }
            let b = node.bbox;
            if !((b.y1 << sh) > qy0
                && (b.y0 << sh) < qy1
                && (b.x0 << sh) < qx1
                && qx0 < (b.x1 << sh))
            {
                continue;
            }
            if node.is_leaf {
                let y_s = node.at << sh;
                if qy0 < y_s && y_s < qy1 {
                    return true;
                }
            } else {
                self.push_children(node, &mut stack);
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
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if node.min_level >= cur_level {
                continue;
            }
            let b = node.bbox.to_centered_f64(space);
            if !(b[2] > q[0] && b[0] < q[2] && b[1] < q[3] && q[1] < b[3]) {
                continue;
            }
            if node.is_leaf {
                if q[0] < b[0] && b[0] < q[2] {
                    return true;
                }
            } else {
                self.push_children(node, &mut stack);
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
        if self.nodes.is_empty() || cur_level == 0 {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if node.min_level >= cur_level {
                continue;
            }
            let b = node.bbox.to_centered_f64(space);
            if !(b[3] > q[1] && b[1] < q[3] && b[0] < q[2] && q[0] < b[2]) {
                continue;
            }
            if node.is_leaf {
                if q[1] < b[1] && b[1] < q[3] {
                    return true;
                }
            } else {
                self.push_children(node, &mut stack);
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
