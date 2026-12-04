// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact static 2D BVHs over rounded float rectangles (`RectTree`,
//! `LazyRectTree`) and merged electrical nodes (`SpecialTree`) used for
//! budgeted obstacle and straddling-node queries during diagonal pruning and
//! finalization.

use geometry::Rect;

use super::{DiagonalBudget, SpecialNode};
use crate::Raised;
use crate::exact::bvh_build_steps;

/// Whether closed float rectangles `a` and `b` share any point.
pub(super) fn rects_touch_f64(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Bounding union of two float rectangles.
pub(super) fn rect_union_f64(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether half-open rectangles `[a.x0, a.x1) x [a.y0, a.y1)` and
/// `[b.x0, b.x1) x [b.y0, b.y1)` have non-empty intersection.
pub(super) fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Exact union of two `Rect`s.
pub(super) fn rect_union(a: &Rect, b: &Rect) -> Rect {
    Rect {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    }
}

/// Compact static 2D BVH over rounded mesh rectangles for fast closed-touch
/// queries without fixed-size grid bucket explosions on arbitrarily large
/// rectangles.
pub(super) struct RectTree {
    nodes: Vec<RectTreeNode>,
}

struct RectTreeNode {
    bbox: [f64; 4],
    left: usize,
    right: usize,
    /// `usize::MAX` for internal nodes, otherwise the stored item value.
    item: usize,
}

impl RectTree {
    pub(super) fn build_precharged(mut items: Vec<([f64; 4], usize)>) -> Self {
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Self { nodes }
    }

    fn build_slice(
        items: &mut [([f64; 4], usize)],
        nodes: &mut Vec<RectTreeNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let idx = nodes.len();
            nodes.push(RectTreeNode {
                bbox: items[0].0,
                left: 0,
                right: 0,
                item: items[0].1,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        for &(r, _) in &items[1..] {
            bbox = rect_union_f64(&bbox, &r);
        }
        let split_x = depth.is_multiple_of(2);
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| {
            let ka = if split_x {
                a.0[0] + a.0[2]
            } else {
                a.0[1] + a.0[3]
            };
            let kb = if split_x {
                b.0[0] + b.0[2]
            } else {
                b.0[1] + b.0[3]
            };
            ka.total_cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(RectTreeNode {
            bbox,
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

    pub(super) fn any_touches(
        &self,
        query: &[f64; 4],
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_touch_f64(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                return Ok(true);
            }
            stack.push(node.left);
            stack.push(node.right);
        }
        Ok(false)
    }
}

/// Lazily constructed static 2D BVH over rounded mesh rectangles. Checks and
/// charges both collection and BVH build steps against `DiagonalBudget` before
/// allocating either the item or node buffers.
type LazyRectSource<'a> = Box<dyn FnOnce() -> Vec<[f64; 4]> + 'a>;

pub(crate) struct LazyRectTree<'a> {
    count: usize,
    source: Option<LazyRectSource<'a>>,
    tree: Option<RectTree>,
}

impl<'a> LazyRectTree<'a> {
    pub(crate) fn empty() -> Self {
        Self {
            count: 0,
            source: None,
            tree: Some(RectTree { nodes: Vec::new() }),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_rects(rects: Vec<[f64; 4]>) -> Self {
        let count = rects.len();
        Self::lazy(count, move || rects)
    }

    pub(crate) fn lazy(count: usize, source: impl FnOnce() -> Vec<[f64; 4]> + 'a) -> Self {
        Self {
            count,
            source: Some(Box::new(source)),
            tree: None,
        }
    }

    pub(crate) fn any_touches(
        &mut self,
        query: &[f64; 4],
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if self.tree.is_none() {
            let needed = self.count.saturating_add(bvh_build_steps(self.count));
            budget.take_steps(needed)?;
            let rects = self.source.take().expect("initialized once")();
            debug_assert_eq!(rects.len(), self.count);
            let tree = RectTree::build_precharged(
                rects.into_iter().enumerate().map(|(i, r)| (r, i)).collect(),
            );
            self.tree = Some(tree);
        }
        self.tree
            .as_ref()
            .expect("built")
            .any_touches(query, budget)
    }
}

/// Static 2D BVH over `SpecialNode`s storing each subtree's block-index bbox,
/// cell-coordinate bbox, and whether any special in the subtree holds a pin,
/// enabling `O(log S)` subtree-pruned split checks on rails with many contacts.
pub(super) struct SpecialTree {
    pub(super) nodes: Vec<SpecialTreeNode>,
}

pub(super) struct SpecialTreeNode {
    pub(super) bbox: Rect,
    pub(super) cell_bbox: [f64; 4],
    pub(super) any_pin: bool,
    pub(super) left: usize,
    pub(super) right: usize,
    pub(super) item: usize,
}

impl SpecialTree {
    pub(super) fn build(
        specials: &[SpecialNode],
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(specials.len()))?;
        let mut items: Vec<(Rect, [f64; 4], bool, usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                (
                    Rect {
                        x0: s.i_min as i64,
                        y0: s.j_min as i64,
                        x1: (s.i_max + 1) as i64,
                        y1: (s.j_max + 1) as i64,
                    },
                    s.bbox,
                    !s.pin_points.is_empty(),
                    idx,
                )
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Ok(Self { nodes })
    }

    fn build_slice(
        items: &mut [(Rect, [f64; 4], bool, usize)],
        nodes: &mut Vec<SpecialTreeNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, cell_bbox, any_pin, item) = items[0];
            let idx = nodes.len();
            nodes.push(SpecialTreeNode {
                bbox,
                cell_bbox,
                any_pin,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let (mut bbox, mut cell_bbox, mut any_pin, _) = items[0];
        for &(r, cb, pin, _) in &items[1..] {
            bbox = rect_union(&bbox, &r);
            cell_bbox[0] = cell_bbox[0].min(cb[0]);
            cell_bbox[1] = cell_bbox[1].min(cb[1]);
            cell_bbox[2] = cell_bbox[2].max(cb[2]);
            cell_bbox[3] = cell_bbox[3].max(cb[3]);
            any_pin |= pin;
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
        nodes.push(SpecialTreeNode {
            bbox,
            cell_bbox,
            any_pin,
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

    pub(super) fn collect_overlapping(
        &self,
        query: &Rect,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }

    /// Collects every special overlapping `box_query` that could possibly have
    /// exterior cells, pin points, or cells on both sides of the diagonal line
    /// `eval_point == 0`. Skips entire pin-free subtrees wholly inside
    /// `box_query` whose `cell_bbox` lies strictly on one side of the diagonal,
    /// since every cell in such a subtree has `delta == 0`.
    pub(super) fn collect_straddling(
        &self,
        box_query: &Rect,
        rising: bool,
        eval_point: &impl Fn(f64, f64) -> f64,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, box_query) {
                continue;
            }
            let wholly_in_b = box_query.x0 <= node.bbox.x0
                && node.bbox.x1 <= box_query.x1
                && box_query.y0 <= node.bbox.y0
                && node.bbox.y1 <= box_query.y1;
            if !node.any_pin && wholly_in_b {
                let c = node.cell_bbox;
                let all_low = if rising {
                    eval_point(c[2], c[1]) <= 0.0
                } else {
                    eval_point(c[2], c[3]) <= 0.0
                };
                let all_high = if rising {
                    eval_point(c[0], c[3]) > 0.0
                } else {
                    eval_point(c[0], c[1]) > 0.0
                };
                if all_low || all_high {
                    continue;
                }
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }

    pub(super) fn collect_up_to(
        &self,
        query: &Rect,
        limit: usize,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
        mut keep: impl FnMut(usize, &mut DiagonalBudget) -> Result<bool, Raised>,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() || out.len() >= limit {
            return Ok(());
        }
        let mut stack = vec![0usize];
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !rects_overlap(&node.bbox, query) {
                continue;
            }
            if node.item != usize::MAX {
                if !out.contains(&node.item) && keep(node.item, budget)? {
                    out.push(node.item);
                    if out.len() >= limit {
                        return Ok(());
                    }
                }
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        Ok(())
    }
}
