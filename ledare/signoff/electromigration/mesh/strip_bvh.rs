// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Static 2D BVHs over exact piece-local maximal strips (`StripBvh`), union
//! boundary segments (`BoundaryBvh`), exact integer points (`Point2dBvh`), and
//! feature rectangles (`LocalRectBvh`) supporting width-adaptive quadtree
//! refinement, 2:1 balance checks, leaf clipping, and chord-wide `poly`
//! clearance queries.

use geometry::Rect;

use super::coords::{CoordSpace, ExactCoord};
use super::union_sweep::BoundarySegment;
use crate::Raised;
use crate::exact::{S384, sort_budgeted_by};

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

/// Static 2D BVH over maximal horizontal (`horizontal == true`, annotated with
/// subtree `min(x1 - x0)`) or vertical (`horizontal == false`, annotated with
/// subtree `min(y1 - y0)`) piece-local strips.
#[derive(Clone, Debug, Default)]
pub(crate) struct StripBvh {
    strips: Vec<LocalIRect>,
    nodes: Vec<StripBvhNode>,
}

#[derive(Clone, Copy, Debug)]
struct StripBvhNode {
    bbox: LocalIRect,
    min_width: i128,
    left: usize,
    right: usize,
    item: usize,
}

impl StripBvh {
    pub(crate) fn build(raw_strips: &[Rect], origin: (i64, i64), horizontal: bool) -> Self {
        let strips: Vec<LocalIRect> = raw_strips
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
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { strips, nodes }
    }

    fn build_slice(
        items: &mut [(LocalIRect, i128, usize)],
        nodes: &mut Vec<StripBvhNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, min_width, item) = items[0];
            let idx = nodes.len();
            nodes.push(StripBvhNode {
                bbox,
                min_width,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        let mut min_width = items[0].1;
        let (mut min_cx, mut max_cx) = (bbox.x0 + bbox.x1, bbox.x0 + bbox.x1);
        let (mut min_cy, mut max_cy) = (bbox.y0 + bbox.y1, bbox.y0 + bbox.y1);
        for &(r, w, _) in &items[1..] {
            bbox = bbox.union(r);
            min_width = min_width.min(w);
            let cx = r.x0 + r.x1;
            let cy = r.y0 + r.y1;
            min_cx = min_cx.min(cx);
            max_cx = max_cx.max(cx);
            min_cy = min_cy.min(cy);
            max_cy = max_cy.max(cy);
        }
        let sx = max_cx - min_cx;
        let sy = max_cy - min_cy;
        let split_x = if sx != sy {
            sx > sy
        } else {
            depth.is_multiple_of(2)
        };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                a.0.x0 + a.0.x1
            } else {
                a.0.y0 + a.0.y1
            };
            let kb = if split_x {
                b.0.x0 + b.0.x1
            } else {
                b.0.y0 + b.0.y1
            };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(StripBvhNode {
            bbox,
            min_width,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }

    pub(crate) fn strip(&self, idx: usize) -> LocalIRect {
        self.strips[idx]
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
        }
        false
    }

    pub(crate) fn overlaps_centered_f64(&self, q: &[f64; 4], space: &CoordSpace) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
        }
        false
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.right);
                stack.push(node.left);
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
            let node = &self.nodes[idx];
            if !node.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        true
    }

    pub(crate) fn collect_overlapping_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_overlapping_scaled_budgeted(qx0, qy0, qx1, qy1, sh, out, &mut unlimited);
    }

    pub(crate) fn collect_overlapping_centered_f64(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_overlapping_centered_f64_budgeted(q, space, out, &mut unlimited);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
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
            if node.item != usize::MAX {
                return true;
            }
            stack.push(node.right);
            stack.push(node.left);
        }
        false
    }

    /// Merged maximal contiguous open-interior vertical chords `[y_lo, y_hi]`
    /// (in piece-local integer nm) along `x = at` overlapping `(y_lo, y_hi)`
    /// (called on `H_strips` BVH), charging BVH visits, sorting, and merging.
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
            if node.item != usize::MAX {
                spans.push((b.y0.max(y_lo), b.y1.min(y_hi)));
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Merged maximal contiguous open-interior horizontal chords `[x_lo, x_hi]`
    /// (in piece-local integer nm) along `y = at` overlapping `(x_lo, x_hi)`
    /// (called on `V_strips` BVH), charging BVH visits, sorting, and merging.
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
            if node.item != usize::MAX {
                spans.push((b.x0.max(x_lo), b.x1.min(x_hi)));
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Merged maximal contiguous open-interior vertical chords `[y_lo, y_hi]`
    /// (in piece-local integer nm) along `x = at` (called on `H_strips` BVH),
    /// charging BVH visits, sorting, and merging.
    pub(crate) fn interior_chords_at_x_exact_budgeted(
        &self,
        at: ExactCoord,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        self.interior_chords_in_range_x_exact_budgeted(at, i128::MIN, i128::MAX, take_steps)
    }

    /// Merged maximal contiguous open-interior horizontal chords `[x_lo, x_hi]`
    /// (in piece-local integer nm) along `y = at` (called on `V_strips` BVH),
    /// charging BVH visits, sorting, and merging.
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
        let mut spans = Vec::new();
        if self.nodes.is_empty() {
            return Ok(spans);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox.to_centered_f64(space);
            if !(b[0] < x_c && x_c < b[2]) {
                continue;
            }
            if node.item != usize::MAX {
                spans.push((node.bbox.y0, node.bbox.y1));
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
    }

    /// Merged maximal contiguous open-interior horizontal chords along centered
    /// `f64` coordinate `y_c` (called on `V_strips` BVH), charging steps.
    pub(crate) fn interior_chords_at_y_f64_budgeted(
        &self,
        y_c: f64,
        space: &CoordSpace,
        take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
    ) -> Result<Vec<(i128, i128)>, Raised> {
        let mut spans = Vec::new();
        if self.nodes.is_empty() {
            return Ok(spans);
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            take_steps(1)?;
            let node = &self.nodes[idx];
            let b = node.bbox.to_centered_f64(space);
            if !(b[1] < y_c && y_c < b[3]) {
                continue;
            }
            if node.item != usize::MAX {
                spans.push((node.bbox.x0, node.bbox.x1));
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        merge_intervals_i128_budgeted(spans, take_steps)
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
            if node.item != usize::MAX {
                dist_left = dist_left.min(x_local - bx0);
                dist_right = dist_right.min(bx1 - x_local);
            } else {
                stack.push(node.right);
                stack.push(node.left);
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
            if node.item != usize::MAX {
                dist_low = dist_low.min(y_local - by0);
                dist_high = dist_high.min(by1 - y_local);
            } else {
                stack.push(node.right);
                stack.push(node.left);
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
    sort_budgeted_by(&mut spans, Ord::cmp, || take_steps(1))?;
    take_steps(spans.len())?;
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

/// Static 2D BVH over `∂U` vertical or horizontal boundary segments (in
/// piece-local `i128` nm) for fast leaf-local boundary clipping.
#[derive(Clone, Debug, Default)]
pub(crate) struct BoundaryBvh {
    nodes: Vec<BoundaryBvhNode>,
}

#[derive(Clone, Copy, Debug)]
struct BoundaryBvhNode {
    bbox: LocalIRect,
    at: i128,
    left: usize,
    right: usize,
    is_leaf: bool,
}

impl BoundaryBvh {
    pub(crate) fn build(segs: &[BoundarySegment], origin: (i64, i64), vertical: bool) -> Self {
        let mut items: Vec<(LocalIRect, i128)> = segs
            .iter()
            .map(|s| {
                if vertical {
                    let at = i128::from(s.at) - i128::from(origin.0);
                    let lo = i128::from(s.lo) - i128::from(origin.1);
                    let hi = i128::from(s.hi) - i128::from(origin.1);
                    (
                        LocalIRect {
                            x0: at,
                            y0: lo,
                            x1: at,
                            y1: hi,
                        },
                        at,
                    )
                } else {
                    let at = i128::from(s.at) - i128::from(origin.1);
                    let lo = i128::from(s.lo) - i128::from(origin.0);
                    let hi = i128::from(s.hi) - i128::from(origin.0);
                    (
                        LocalIRect {
                            x0: lo,
                            y0: at,
                            x1: hi,
                            y1: at,
                        },
                        at,
                    )
                }
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [(LocalIRect, i128)],
        nodes: &mut Vec<BoundaryBvhNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, at) = items[0];
            let idx = nodes.len();
            nodes.push(BoundaryBvhNode {
                bbox,
                at,
                left: 0,
                right: 0,
                is_leaf: true,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        let (mut min_cx, mut max_cx) = (bbox.x0 + bbox.x1, bbox.x0 + bbox.x1);
        let (mut min_cy, mut max_cy) = (bbox.y0 + bbox.y1, bbox.y0 + bbox.y1);
        for &(r, _) in &items[1..] {
            bbox = bbox.union(r);
            let cx = r.x0 + r.x1;
            let cy = r.y0 + r.y1;
            min_cx = min_cx.min(cx);
            max_cx = max_cx.max(cx);
            min_cy = min_cy.min(cy);
            max_cy = max_cy.max(cy);
        }
        let sx = max_cx - min_cx;
        let sy = max_cy - min_cy;
        let split_x = if sx != sy {
            sx > sy
        } else {
            depth.is_multiple_of(2)
        };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                a.0.x0 + a.0.x1
            } else {
                a.0.y0 + a.0.y1
            };
            let kb = if split_x {
                b.0.x0 + b.0.x1
            } else {
                b.0.y0 + b.0.y1
            };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(BoundaryBvhNode {
            bbox,
            at: 0,
            left: 0,
            right: 0,
            is_leaf: false,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }

    /// Collects scaled `x` coordinates of vertical `∂U` segments strictly
    /// Collects scaled `x` coordinates of vertical `∂U` segments strictly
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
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
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        true
    }

    /// Collects scaled `y` coordinates of horizontal `∂U` segments strictly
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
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
                stack.push(node.right);
                stack.push(node.left);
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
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
                stack.push(node.right);
                stack.push(node.left);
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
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
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        true
    }

    pub(crate) fn collect_vertical_in_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<i128>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_vertical_in_scaled_budgeted(qx0, qy0, qx1, qy1, sh, out, &mut unlimited);
    }

    pub(crate) fn collect_horizontal_in_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<i128>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_horizontal_in_scaled_budgeted(qx0, qy0, qx1, qy1, sh, out, &mut unlimited);
    }

    pub(crate) fn collect_vertical_in_f64(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<f64>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_vertical_in_f64_budgeted(q, space, out, &mut unlimited);
    }

    pub(crate) fn collect_horizontal_in_f64(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<f64>,
    ) {
        let mut unlimited = usize::MAX;
        self.collect_horizontal_in_f64_budgeted(q, space, out, &mut unlimited);
    }
}

/// Static 2D BVH over exact `i128` 2D points (used for concave corners and
/// doubled-integer pin exits).
#[derive(Clone, Debug, Default)]
pub(crate) struct Point2dBvh {
    nodes: Vec<Point2dNode>,
}

#[derive(Clone, Copy, Debug)]
struct Point2dNode {
    x0: i128,
    y0: i128,
    x1: i128,
    y1: i128,
    left: usize,
    right: usize,
    item: usize,
}

impl Point2dBvh {
    pub(crate) fn build(points: &[(i128, i128)]) -> Self {
        let mut items: Vec<(i128, i128, usize)> = points
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| (x, y, i))
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [(i128, i128, usize)],
        nodes: &mut Vec<Point2dNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (x, y, item) = items[0];
            let idx = nodes.len();
            nodes.push(Point2dNode {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (items[0].0, items[0].1, items[0].0, items[0].1);
        for &(x, y, _) in &items[1..] {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let sx = x1 - x0;
        let sy = y1 - y0;
        let split_x = if sx != sy {
            sx > sy
        } else {
            depth.is_multiple_of(2)
        };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            if split_x {
                a.0.cmp(&b.0)
            } else {
                a.1.cmp(&b.1)
            }
        });
        let idx = nodes.len();
        nodes.push(Point2dNode {
            x0,
            y0,
            x1,
            y1,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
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
            if n.item != usize::MAX {
                return true;
            }
            stack.push(n.right);
            stack.push(n.left);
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
            if n.item != usize::MAX {
                return true;
            }
            stack.push(n.right);
            stack.push(n.left);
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
            if *visits_left == 0 {
                return false;
            }
            *visits_left -= 1;
            let n = &self.nodes[idx];
            if !((n.x1 << point_shift) >= qx0
                && (n.x0 << point_shift) <= qx1
                && (n.y1 << point_shift) >= qy0
                && (n.y0 << point_shift) <= qy1)
            {
                continue;
            }
            if n.item != usize::MAX {
                out.push(n.item);
            } else {
                stack.push(n.right);
                stack.push(n.left);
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
            if *work_left == 0 {
                return false;
            }
            *work_left -= 1;
            let n = &self.nodes[idx];
            let (nx0, nx1) = (to_f64(n.x0, true), to_f64(n.x1, true));
            let (ny0, ny1) = (to_f64(n.y0, false), to_f64(n.y1, false));
            if !(nx1 >= q[0] && nx0 <= q[2] && ny1 >= q[1] && ny0 <= q[3]) {
                continue;
            }
            if n.item != usize::MAX {
                out.push(n.item);
            } else {
                stack.push(n.right);
                stack.push(n.left);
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

/// Static 2D BVH over piece-local `LocalIRect` features (cuts `B_k` or `Face`s
/// `F_k`) with per-feature adaptive target levels (`h_target = h_fine * 2^lvl`),
/// supporting exact halo-outside-interior refinement queries and leaf-local
/// boundary clipping.
#[derive(Clone, Debug, Default)]
pub(crate) struct LocalRectBvh {
    rects: Vec<LocalIRect>,
    nodes: Vec<LocalRectNode>,
}

#[derive(Clone, Copy, Debug)]
struct LocalRectNode {
    bbox: LocalIRect,
    min_target_level: u8,
    max_target_level: u8,
    left: usize,
    right: usize,
    item: usize,
}

impl LocalRectBvh {
    pub(crate) fn build(entries: Vec<(LocalIRect, u8)>) -> Self {
        let rects: Vec<LocalIRect> = entries.iter().map(|&(r, _)| r).collect();
        let mut items: Vec<(LocalIRect, u8, usize)> = entries
            .into_iter()
            .enumerate()
            .map(|(i, (r, lvl))| (r, lvl, i))
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { rects, nodes }
    }

    fn build_slice(
        items: &mut [(LocalIRect, u8, usize)],
        nodes: &mut Vec<LocalRectNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, lvl, item) = items[0];
            let idx = nodes.len();
            nodes.push(LocalRectNode {
                bbox,
                min_target_level: lvl,
                max_target_level: lvl,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        let mut min_lvl = items[0].1;
        let mut max_lvl = items[0].1;
        let (mut min_cx, mut max_cx) = (bbox.x0 + bbox.x1, bbox.x0 + bbox.x1);
        let (mut min_cy, mut max_cy) = (bbox.y0 + bbox.y1, bbox.y0 + bbox.y1);
        for &(r, lvl, _) in &items[1..] {
            bbox = bbox.union(r);
            min_lvl = min_lvl.min(lvl);
            max_lvl = max_lvl.max(lvl);
            let cx = r.x0 + r.x1;
            let cy = r.y0 + r.y1;
            min_cx = min_cx.min(cx);
            max_cx = max_cx.max(cx);
            min_cy = min_cy.min(cy);
            max_cy = max_cy.max(cy);
        }
        let sx = max_cx - min_cx;
        let sy = max_cy - min_cy;
        let split_x = if sx != sy {
            sx > sy
        } else {
            depth.is_multiple_of(2)
        };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                a.0.x0 + a.0.x1
            } else {
                a.0.y0 + a.0.y1
            };
            let kb = if split_x {
                b.0.x0 + b.0.x1
            } else {
                b.0.y0 + b.0.y1
            };
            ka.cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(LocalRectNode {
            bbox,
            min_target_level: min_lvl,
            max_target_level: max_lvl,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = items.split_at_mut(mid);
        let left = Self::build_slice(l, nodes, depth + 1);
        let right = Self::build_slice(r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }

    pub(crate) fn rect(&self, idx: usize) -> LocalIRect {
        self.rects[idx]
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
            if n.item != usize::MAX {
                if !n.bbox.contains_scaled(qx0, qy0, qx1, qy1, sh) {
                    return true;
                }
            } else {
                stack.push(n.right);
                stack.push(n.left);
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
            if n.item != usize::MAX {
                if !n.bbox.contains_centered_f64(q, space) {
                    return true;
                }
            } else {
                stack.push(n.right);
                stack.push(n.left);
            }
        }
        false
    }

    pub(crate) fn collect_overlapping_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        sh: u32,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        let _ =
            self.collect_overlapping_scaled_budgeted(qx0, qy0, qx1, qy1, sh, out, &mut unlimited);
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
            if *visits_left == 0 {
                return false;
            }
            *visits_left -= 1;
            let n = &self.nodes[idx];
            if !n.bbox.overlaps_scaled(qx0, qy0, qx1, qy1, sh) {
                continue;
            }
            if n.item != usize::MAX {
                out.push(n.item);
            } else {
                stack.push(n.right);
                stack.push(n.left);
            }
        }
        true
    }

    pub(crate) fn collect_overlapping_f64(
        &self,
        q: &[f64; 4],
        space: &CoordSpace,
        out: &mut Vec<usize>,
    ) {
        let mut unlimited = usize::MAX;
        let _ = self.collect_overlapping_f64_budgeted(q, space, out, &mut unlimited);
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
            if *visits_left == 0 {
                return false;
            }
            *visits_left -= 1;
            let n = &self.nodes[idx];
            if !n.bbox.overlaps_centered_f64(q, space) {
                continue;
            }
            if n.item != usize::MAX {
                out.push(n.item);
            } else {
                stack.push(n.right);
                stack.push(n.left);
            }
        }
        true
    }
}
