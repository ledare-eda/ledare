// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact static `D_4`-symmetric 2D BVH over merged electrical nodes
//! (`SpecialTree`) in piece-local coordinates for budgeted overlap queries
//! during diagonal finalization.

use super::coords::{CoordSpace, LocalDiagLine};
use super::strip_bvh::StaticBvh;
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
    tree: StaticBvh<[f64; 4], usize>,
}

impl SpecialTree {
    pub(super) fn build(
        specials: &[SpecialNode],
        space: &CoordSpace,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(symmetric_bvh_build_steps(specials.len()))?;
        let items: Vec<([f64; 4], [f64; 4], usize)> = specials
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let b = special_bvh_box(s, space);
                (b, special_centered_key(b), idx)
            })
            .collect();
        let tree = StaticBvh::build_f64(
            items,
            |slice| {
                let mut bbox = slice[0].0;
                for &(r, _, _) in &slice[1..] {
                    bbox = box_union_f64(&bbox, &r);
                }
                bbox
            },
            |it| it.1,
            |it| it.2,
        );
        Ok(Self { tree })
    }

    pub(super) fn collect_overlapping_diagonal_line(
        &self,
        line: &LocalDiagLine,
        out: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        self.tree
            .collect_dfs_with_charge(|bbox| line.box_may_cross(bbox), out, &mut |n| {
                budget.take_steps(n)
            })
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
        assert!(!tree.tree.is_empty());
    }
}
