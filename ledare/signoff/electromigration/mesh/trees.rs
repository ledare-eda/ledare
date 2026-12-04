// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact static 2D BVH over merged electrical nodes (`SpecialTree`) in
//! piece-local coordinates for budgeted overlap queries during diagonal
//! finalization.

use super::coords::{CoordSpace, LocalDiagLine};
use super::{DiagonalBudget, SpecialNode};
use crate::Raised;
use crate::exact::bvh_build_steps;

fn box_union_f64(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn special_bvh_box(spec: &SpecialNode, space: &CoordSpace) -> [f64; 4] {
    let mut b = spec.local_box;
    let centered = space.scale_shift.is_none();
    for &(wx2, wy2) in &spec.pins {
        let (px, py) = if centered {
            (
                ((wx2 - 2 * i128::from(space.origin.0) - space.width) as f64) * 0.5,
                ((wy2 - 2 * i128::from(space.origin.1) - space.height) as f64) * 0.5,
            )
        } else {
            (
                ((wx2 - 2 * i128::from(space.origin.0)) as f64) * 0.5,
                ((wy2 - 2 * i128::from(space.origin.1)) as f64) * 0.5,
            )
        };
        b[0] = b[0].min(px);
        b[1] = b[1].min(py);
        b[2] = b[2].max(px);
        b[3] = b[3].max(py);
    }
    b
}

/// Static 2D BVH over piece-local `SpecialNode` bounding boxes (extended with
/// any merged pin coordinates so diagonal line-straddling pruning never misses
/// a pin-driven flip).
pub(super) struct SpecialTree {
    nodes: Vec<SpecialTreeNode>,
}

struct SpecialTreeNode {
    bbox: [f64; 4],
    left: usize,
    right: usize,
    item: usize,
}

impl SpecialTree {
    pub(super) fn build(
        specials: &[SpecialNode],
        space: &CoordSpace,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(specials.len()))?;
        let mut items: Vec<([f64; 4], usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| (special_bvh_box(s, space), idx))
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, 0);
        }
        Ok(Self { nodes })
    }

    fn build_slice(
        items: &mut [([f64; 4], usize)],
        nodes: &mut Vec<SpecialTreeNode>,
        depth: usize,
    ) -> usize {
        if items.len() == 1 {
            let (bbox, item) = items[0];
            let idx = nodes.len();
            nodes.push(SpecialTreeNode {
                bbox,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let mut bbox = items[0].0;
        let (mut min_cx, mut max_cx) = (bbox[0] + bbox[2], bbox[0] + bbox[2]);
        let (mut min_cy, mut max_cy) = (bbox[1] + bbox[3], bbox[1] + bbox[3]);
        for &(r, _) in &items[1..] {
            bbox = box_union_f64(&bbox, &r);
            let cx = r[0] + r[2];
            let cy = r[1] + r[3];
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
        nodes.push(SpecialTreeNode {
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

    pub(super) fn collect_overlapping_diagonal_line(
        &self,
        line: &LocalDiagLine,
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
            if !line.box_may_cross(&node.bbox) {
                continue;
            }
            if node.item != usize::MAX {
                out.push(node.item);
            } else {
                stack.push(node.right);
                stack.push(node.left);
            }
        }
        Ok(())
    }
}
