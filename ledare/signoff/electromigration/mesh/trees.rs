// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact static `D_4`-symmetric 2D BVH over merged electrical nodes
//! (`SpecialTree`) in piece-local coordinates for budgeted overlap queries
//! during diagonal finalization.

use super::coords::{CoordSpace, LocalDiagLine};
use super::strip_bvh::partition_symmetric_f64;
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

fn special_centered_key(b: [f64; 4], space: &CoordSpace) -> [f64; 4] {
    let (half_w, half_h) = if space.scale_shift.is_some() {
        ((space.width as f64) * 0.5, (space.height as f64) * 0.5)
    } else {
        (0.0, 0.0)
    };
    let cx = (b[0] - half_w) + (b[2] - half_w);
    let cy = (b[1] - half_h) + (b[3] - half_h);
    [cx, cy, b[2] - b[0], b[3] - b[1]]
}

/// Static `D_4`-symmetric 2D BVH over piece-local `SpecialNode` bounding boxes
/// (extended with any merged pin coordinates so diagonal line-straddling
/// pruning never misses a pin-driven flip).
pub(super) struct SpecialTree {
    nodes: Vec<SpecialTreeNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

struct SpecialTreeNode {
    bbox: [f64; 4],
    start: u32,
    len: u32,
    is_leaf: bool,
}

impl SpecialTree {
    pub(super) fn build(
        specials: &[SpecialNode],
        space: &CoordSpace,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(specials.len()))?;
        let mut items: Vec<([f64; 4], [f64; 4], usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let b = special_bvh_box(s, space);
                (b, special_centered_key(b, space), idx)
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, &mut child_pool, &mut leaf_items);
        }
        Ok(Self {
            nodes,
            child_pool,
            leaf_items,
        })
    }

    fn build_slice(
        items: &mut [([f64; 4], [f64; 4], usize)],
        nodes: &mut Vec<SpecialTreeNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        for &(r, _, _) in &items[1..] {
            bbox = box_union_f64(&bbox, &r);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_f64(items, |it| it.1)
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, _, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(SpecialTreeNode {
                bbox,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(SpecialTreeNode {
            bbox,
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

    pub(super) fn collect_overlapping_diagonal_line(
        &self,
        line: &LocalDiagLine,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            budget.take_step()?;
            let node = &self.nodes[idx];
            if !line.box_may_cross(&node.bbox) {
                continue;
            }
            if node.is_leaf {
                let items = &self.leaf_items[node.start as usize..(node.start + node.len) as usize];
                budget.take_steps(items.len().saturating_sub(1))?;
                out.extend_from_slice(items);
            } else {
                let children =
                    &self.child_pool[node.start as usize..(node.start + node.len) as usize];
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        Ok(())
    }
}
