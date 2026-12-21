// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `cell_box`: the bounding box of a cell in a [`cell_tree::Tree`],
//! as `Cell.bbox` (`ledare/layout/core_extension.rs`'s `bounds`) computes it:
//! over every shape, every pin (of both drawn geometry and external-GDS cells)
//! and every placed block transformed into its parent's frame, refusing any
//! visited empty cell as `"{name} is empty"` and any coordinate past 64 bits as
//! [`cell_tree::Overflow`].
//!
//! Shared by the golden runner (`//ledare/layout/golden:block_golden`) and the
//! block under test (`//ledare/spec/dut/places:places_rust`,
//! `//ledare/spec/dut:records_rust`); lives beside `cell_tree` rather than in
//! it so that editing it does not rebuild the drawing program.

use std::fmt;

use cell_rust_proto::ledare::{Pin, cell};
use cell_tree::{Overflow, Tree};
use geometry::Rect;

#[cfg(test)]
#[path = "cell_box_tests.rs"]
mod tests;

/// Why a cell in a [`Tree`] has no bounding box, matching `Cell.bbox`'s
/// `CellError` and `OverflowError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BboxError {
    /// A visited cell has no shapes, pins, or placed instances (`CellError`).
    Empty(String),
    /// Transforming a placed cell's bounding box overflowed 64 bits (`OverflowError`).
    Overflow,
}

impl fmt::Display for BboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BboxError::Empty(name) => write!(f, "{name} is empty"),
            BboxError::Overflow => Overflow.fmt(f),
        }
    }
}

impl std::error::Error for BboxError {}

/// The pins of the cell made at `at` of `tree`: its geometry's, or of a cell
/// drawn elsewhere its `external_gds`'s.
pub fn pins(tree: &Tree, at: usize) -> &[Pin] {
    match &tree.message(at).body {
        Some(cell::Body::Geometry(geometry)) => &geometry.pins,
        Some(cell::Body::ExternalGds(external)) => &external.pins,
        None => &[],
    }
}

/// The declared pins of an `ExternalGds` cell made at `at` of `tree`, or
/// `None` if cell `at` is not an `ExternalGds` cell.
pub fn external_gds_pins(tree: &Tree, at: usize) -> Option<&[Pin]> {
    match &tree.message(at).body {
        Some(cell::Body::ExternalGds(external)) => Some(&external.pins),
        _ => None,
    }
}

/// Frame of the iterative post-order DFS over a [`Tree`]'s acyclic cell DAG.
struct Frame {
    at: usize,
    next: usize,
    rects: Vec<Rect>,
}

/// The bounding box of `tree`'s top cell (cell 0), matching `Cell.bbox`
/// (`core_extension.rs::bounds`): its own shapes, its own pins, and each
/// placed cell's bounding box transformed into its parent, memoized per made
/// cell in DFS order on an explicit stack.
pub fn bbox(tree: &Tree) -> Result<Rect, BboxError> {
    bbox_of(tree, 0)
}

/// The bounding box of the made cell at `root` in `tree`, a cell of it:
/// private, as only the top's is asked for, so that no caller can name a cell
/// past the tree's.
fn bbox_of(tree: &Tree, root: usize) -> Result<Rect, BboxError> {
    let mut found: Vec<Option<Rect>> = vec![None; tree.cells().len()];
    let begin = |at: usize| -> Frame {
        let made = &tree.cells()[at];
        let cell_pins = pins(tree, at);
        let mut rects =
            Vec::with_capacity(made.rects.len() + cell_pins.len() + made.instances.len());
        rects.extend_from_slice(&made.rects);
        rects.extend(
            cell_pins
                .iter()
                .map(|pin| cell_tree::rect(pin.rect.as_option())),
        );
        Frame { at, next: 0, rects }
    };

    // `Tree::read` already rejected cycles, so the cell graph is a DAG.
    let mut stack = vec![begin(root)];
    while let Some(frame) = stack.last_mut() {
        let made = &tree.cells()[frame.at];
        if let Some(instance) = made.instances.get(frame.next) {
            if let Some(child_box) = found[instance.cell] {
                let moved = instance
                    .transform
                    .checked_rect(&child_box)
                    .ok_or(BboxError::Overflow)?;
                frame.rects.push(moved);
                frame.next += 1;
                continue;
            }
            let child = instance.cell;
            stack.push(begin(child));
            continue;
        }
        let Some(frame) = stack.pop() else {
            break;
        };
        let bounds = Rect::bounding(frame.rects)
            .ok_or_else(|| BboxError::Empty(tree.name(frame.at).to_string()))?;
        found[frame.at] = Some(bounds);
    }
    Ok(found[root].expect("root cell bounds computed"))
}
