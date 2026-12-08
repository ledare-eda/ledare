// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Direct (level-1) instance holder attribution from a cell tree's flat walk
//! serials (`cell_tree::Flat::serial`), without string splitting on `'/'`.
//!
//! Because `cell_flat::Walk` enters cell `0` with `serial = 0` and then visits
//! each direct instance's subtree consecutively in `tree.cells()[0].instances`
//! order, each direct instance `inst_idx` owns a contiguous interval of
//! serials `[start, end)`. Binary search over those intervals resolves any
//! shape's or cell visit's level-1 holder and exact relative instance path
//! segments even when an instance name contains `'/'`.

use std::collections::HashMap;

use cell_tree::{Nets, Tree};
use circuit_rust_proto::ledare::{Module, Package};
use geometry::{Rect, Transform};
use report_rust_proto::ledare::CellTransform;

/// Maps `cell_tree` walk serials to direct (level-1) instance indices and
/// relative instance paths inside them.
pub(crate) struct TopInstances {
    /// Total walk entries in each cell's subtree (1 + sum of children's sizes).
    sizes: Vec<u64>,
    /// For each direct instance `k` in `tree.cells()[0].instances`:
    /// `(end_serial, start_serial)` where `[start_serial, end_serial)` is
    /// owned by instance `k`.
    ranges: Vec<(u64, u64)>,
}

impl TopInstances {
    /// Builds the serial-to-instance index for `tree`'s top cell (`0`).
    pub(crate) fn of(tree: &Tree) -> TopInstances {
        let cells = tree.cells();
        let mut sizes: Vec<u64> = vec![0; cells.len()];
        let mut stack: Vec<(usize, bool)> = vec![(0, false)];
        while let Some((cell, ready)) = stack.pop() {
            if sizes[cell] != 0 {
                continue;
            }
            if !ready {
                stack.push((cell, true));
                for inst in &cells[cell].instances {
                    if sizes[inst.cell] == 0 {
                        stack.push((inst.cell, false));
                    }
                }
                continue;
            }
            let mut total = 1u64;
            for inst in &cells[cell].instances {
                total = total.saturating_add(sizes[inst.cell]);
            }
            sizes[cell] = total;
        }
        let mut ranges = Vec::with_capacity(cells[0].instances.len());
        let mut next = 1u64;
        for inst in &cells[0].instances {
            let end = next.saturating_add(sizes[inst.cell]);
            ranges.push((end, next));
            next = end;
        }
        TopInstances { sizes, ranges }
    }

    /// Direct (level-1) instance index in `tree.cells()[0].instances` owning
    /// `serial`, or `None` for the top cell (`serial == 0`) or an unnamed
    /// direct instance.
    pub(crate) fn holder_of(&self, tree: &Tree, serial: u64) -> Option<usize> {
        if serial == 0 {
            return None;
        }
        let idx = self.ranges.partition_point(|&(end, _)| end <= serial);
        let &(end, start) = self.ranges.get(idx)?;
        if serial < start || serial >= end {
            return None;
        }
        let inst = &tree.cells()[0].instances[idx];
        (!inst.name.is_empty()).then_some(idx)
    }

    /// Exact instance-name segments below direct instance `inst_idx` down to
    /// `serial` (empty for `inst_idx`'s own cell).
    pub(crate) fn relative_segments<'t>(
        &self,
        tree: &'t Tree,
        inst_idx: usize,
        serial: u64,
    ) -> Vec<&'t str> {
        let mut segments = Vec::new();
        let Some(&(_, start)) = self.ranges.get(inst_idx) else {
            return segments;
        };
        if serial <= start {
            return segments;
        }
        let mut rem = serial - start - 1;
        let mut cell = tree.cells()[0].instances[inst_idx].cell;
        let cells = tree.cells();
        loop {
            let mut found = None;
            for inst in &cells[cell].instances {
                let sz = self.sizes[inst.cell];
                if rem < sz {
                    found = Some(inst);
                    break;
                }
                rem -= sz;
            }
            let Some(inst) = found else {
                break;
            };
            segments.push(inst.name.as_str());
            if rem == 0 {
                break;
            }
            rem -= 1;
            cell = inst.cell;
        }
        // Match `cell_tree::Shapes::path_of` (cell_tree.rs): drop trailing
        // unnamed placement segments so standalone holder-frame paths agree.
        while segments.last().is_some_and(|s| s.is_empty()) {
            segments.pop();
        }
        segments
    }

    /// Relative path below direct instance `inst_idx` joined by `'/'` (empty
    /// for `inst_idx`'s own cell).
    pub(crate) fn relative_path(&self, tree: &Tree, inst_idx: usize, serial: u64) -> String {
        self.relative_segments(tree, inst_idx, serial).join("/")
    }

    pub(crate) fn instance_name<'t>(&self, tree: &'t Tree, inst_idx: usize) -> &'t str {
        &tree.cells()[0].instances[inst_idx].name
    }

    pub(crate) fn cell_of(&self, tree: &Tree, inst_idx: usize) -> usize {
        tree.cells()[0].instances[inst_idx].cell
    }

    pub(crate) fn inverse(&self, tree: &Tree, inst_idx: usize) -> Option<Transform> {
        tree.cells()[0].instances[inst_idx]
            .transform
            .checked_inverse()
    }

    pub(crate) fn proto_transform(&self, tree: &Tree, inst_idx: usize) -> CellTransform {
        let t = tree.cells()[0].instances[inst_idx].transform;
        CellTransform {
            x: t.x,
            y: t.y,
            rotation: t.rotation,
            mirror: t.mirror,
            ..Default::default()
        }
    }
}

/// Canonical rectangle ordering key `(y0, x0, y1, x1)`.
pub(crate) fn rect_key(r: &Rect) -> (i64, i64, i64, i64) {
    (r.y0, r.x0, r.y1, r.x1)
}

/// Merges a shape/atom's holder into an accumulator: `None` means no atoms
/// seen yet, `Some(Some(i))` means all atoms so far share instance `i`, and
/// `Some(None)` means atoms are mixed or parent-owned.
pub(crate) fn merge_holder(slot: &mut Option<Option<usize>>, next: Option<usize>) {
    match slot {
        None => *slot = Some(next),
        Some(prev) if *prev != next => *slot = Some(None),
        Some(_) => {}
    }
}

/// Lazily caches `cell_tree::Nets` rooted at each unique direct child cell so
/// local item net names match what that child's standalone report produces.
pub(crate) struct ChildNets<'a> {
    tree: &'a Tree,
    modules: HashMap<&'a str, &'a Module>,
    by_cell: HashMap<usize, Nets>,
}

impl<'a> ChildNets<'a> {
    pub(crate) fn new(tree: &'a Tree, package: &'a Package) -> ChildNets<'a> {
        let modules = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        ChildNets {
            tree,
            modules,
            by_cell: HashMap::new(),
        }
    }

    pub(crate) fn net(&mut self, cell: usize, rel_path: &str, local_net: &str) -> String {
        let tree = self.tree;
        let modules = &self.modules;
        let nets = self
            .by_cell
            .entry(cell)
            .or_insert_with(|| Nets::with_modules(tree, cell, modules));
        nets.net(rel_path, local_net)
    }
}
