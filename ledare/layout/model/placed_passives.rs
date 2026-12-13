// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each strip of a PDK resistor and each top plate of a MIM capacitor of a
//! layout's top cell and of the blocks that it places, at any depth, where it
//! stands in the top cell, with its device by its path: what each cell records
//! of its own drawing (cell.proto's `Geometry.passives`), carried through its
//! placements into the top cell's frame as a finger's channel is
//! (decisions/layout_library.md, "A cell records each strip and each top
//! plate that it draws, ..."). A post-layout reader gives an extracted
//! passive's card its device by the unit that holds the card's point
//! (proposals/done/names_and_terminals.md, "Whose card a passive's is").
//!
//! A device of the top cell's module is named as its cell records it, "R1";
//! one of a placed block's, by the block's instance path and its name, "X1/R1",
//! "X1/X3/C2", written by the references' crate, as a finger's device is named.

use cell_tree::{Overflow, Tree};
use geometry::Rect;

#[cfg(test)]
#[path = "placed_passives_tests.rs"]
mod tests;

/// A strip or a plate where it stands in the top cell, of its device by its
/// path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub device: String,
    pub rect: Rect,
}

/// Each strip and plate that `tree`'s top cell and the cells placed in it
/// record, where each stands in the top cell: the top's own first, then each
/// placed cell's in the order that `Tree::placed` walks them, depth first,
/// each cell's in its record's order. A cell drawn elsewhere records none.
///
/// # Errors
///
/// The overflow of a placement or a rectangle moved past 64 bits.
pub fn passives(tree: &Tree) -> Result<Vec<Placed>, Overflow> {
    let mut found = Vec::new();
    for placed in tree.placed(0, "") {
        let (path, at, transform) = placed?;
        if tree.external(at).is_some() {
            continue;
        }
        for unit in &tree.geometry(at).passives {
            let rect = transform
                .checked_rect(&cell_tree::rect(unit.rect.as_option()))
                .ok_or(Overflow)?;
            let device = if path.is_empty() {
                unit.device.clone()
            } else {
                circuit_references::join([&*path, unit.device.as_str()])
            };
            found.push(Placed { device, rect });
        }
    }
    Ok(found)
}
