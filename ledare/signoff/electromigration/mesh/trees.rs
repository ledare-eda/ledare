// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact static `D_4`-symmetric 2D BVH over merged electrical nodes
//! (`SpecialTree`) in piece-local coordinates for budgeted overlap queries
//! during diagonal finalization.

use super::coords::{CoordSpace, LocalDiagLine};
use super::strip_bvh::partition_symmetric_f64;
use super::{DiagonalBudget, SpecialNode};
use crate::Raised;
use crate::exact::symmetric_bvh_build_steps;

fn box_union_f64(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn special_bvh_box(spec: &SpecialNode, space: &CoordSpace) -> [f64; 4] {
    let mut b = spec.centered_box;
    for &(wx2, wy2) in &spec.pins {
        let px = space.doubled_world_to_centered_f64(wx2, true);
        let py = space.doubled_world_to_centered_f64(wy2, false);
        b[0] = b[0].min(px);
        b[1] = b[1].min(py);
        b[2] = b[2].max(px);
        b[3] = b[3].max(py);
    }
    b
}

fn special_centered_key(b: [f64; 4]) -> [f64; 4] {
    [b[0] + b[2], b[1] + b[3], b[2] - b[0], b[3] - b[1]]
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
        budget.take_steps(symmetric_bvh_build_steps(specials.len()))?;
        let mut items: Vec<([f64; 4], [f64; 4], usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let b = special_bvh_box(s, space);
                (b, special_centered_key(b), idx)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;
    use crate::exact::{bvh_build_steps, symmetric_bvh_build_steps};
    use crate::mesh::coords::ExactCoord;

    /// `SpecialTree::build` must charge `symmetric_bvh_build_steps` (covering
    /// all bbox, spread, median-selection, bucket-count, copy, and
    /// redistribution passes) before building the tree.
    #[test]
    fn special_tree_build_charges_full_symmetric_bvh_work() {
        let n = 32usize;
        let bound = Rect {
            x0: 0,
            y0: 0,
            x1: (n * 4) as i64,
            y1: 4,
        };
        let space = CoordSpace::new_exact(bound, 2);
        let cx = (n * 2) as f64;
        let cy = 2.0f64;
        let specials: Vec<SpecialNode> = (0..n)
            .map(|i| {
                let x0 = (i * 4) as i128;
                let x1 = x0 + 2;
                let cb = [x0 as f64 - cx, -cy, x1 as f64 - cx, 2.0 - cy];
                SpecialNode {
                    root: i,
                    cells: vec![i],
                    centered_box: cb,
                    exact_box: [
                        ExactCoord::from_int(x0),
                        ExactCoord::from_int(0),
                        ExactCoord::from_int(x1),
                        ExactCoord::from_int(2),
                    ],
                    pins: Vec::new(),
                }
            })
            .collect();

        let exact_cost = symmetric_bvh_build_steps(n);
        assert!(exact_cost > bvh_build_steps(n) * 10);
        for short in [bvh_build_steps(n), 578, exact_cost - 1] {
            let mut b = DiagonalBudget {
                steps_left: short,
                ..DiagonalBudget::default()
            };
            assert!(
                matches!(
                    SpecialTree::build(&specials, &space, &mut b),
                    Err(Raised::Memory(_))
                ),
                "steps_left={short} must refuse before building SpecialTree"
            );
        }
        let mut exact_b = DiagonalBudget {
            steps_left: exact_cost,
            ..DiagonalBudget::default()
        };
        let tree = SpecialTree::build(&specials, &space, &mut exact_b).expect("exact budget");
        assert_eq!(exact_b.steps_left, 0);
        assert!(!tree.nodes.is_empty());
    }
}
