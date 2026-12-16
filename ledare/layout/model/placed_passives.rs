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
//!
//! [`Drawn`] is that walk, each unit with its placement, whether the
//! placement's cell records any unit, and its place in the record, with the
//! lookup of the unit that holds a point ([`Drawn::holding`]) by the index of
//! rectangles that finger recognition reads (rect_index.rs): the join of an
//! extracted passive's point to its drawn unit, which the block under test's
//! annotation reads (spec/dut/places/places.rs's `place_cards`), of the walk
//! that the symmetry check's input holds (signoff/symmetry/allocation.rs's
//! `Evidence`; decisions/layout_library.md, "A cell records each strip and
//! each top plate that it draws, ...").

use std::rc::Rc;
use std::sync::OnceLock;

use cell_tree::{Overflow, Tree};
use geometry::Rect;
use rect_index::{Query, RectIndex};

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

/// A placement that the walk entered, the top cell's first: its instance
/// path, "" of the top, the cell that it places, by its place among the
/// tree's cells, and whether that cell records any strip or plate
/// (`Geometry.passives`), which tells a cell drawn before the record, or of
/// no passive row, from one whose record lacks a unit. A cell drawn
/// elsewhere is no placement of the walk's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub path: Rc<str>,
    pub cell: usize,
    pub recorded: bool,
}

/// A unit of the walk: where it stands, of its device by its path
/// (`placed`), the placement that drew it, by its place among
/// [`Drawn::placements`], and its place in that cell's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub placed: Placed,
    pub placement: usize,
    pub record: usize,
}

/// Which unit holds a point, of the units of [`Drawn`], each by its place
/// among [`Drawn::units`]: the one unit of the whole drawing that holds it,
/// of a device that the caller allows; no point to look for; no unit that
/// holds it; several, ascending, whatever their devices; or the one unit,
/// of a device that the caller doesn't allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holding {
    Held(usize),
    Missing,
    Outside,
    Several(Vec<usize>),
    Elsewhere(usize),
}

/// Every strip and plate that a layout's cells record where it stands in the
/// top cell, each with its placement, and an index of their rectangles
/// (`rect_index::RectIndex`), built at the first lookup, so that a reader
/// that looks no point up builds none, of the units, read-only, which it
/// keeps in step with.
#[derive(Clone, Debug)]
pub struct Drawn {
    units: Vec<Unit>,
    placements: Vec<Placement>,
    index: OnceLock<RectIndex>,
}

impl Drawn {
    /// The units that `tree`'s top cell and the cells placed in it record,
    /// each moved by its placement's composed transform: the top's own
    /// first, then each placed cell's in the order that `Tree::placed` walks
    /// them, depth first, each cell's in its record's order. A cell drawn
    /// elsewhere records none and is no placement.
    ///
    /// # Errors
    ///
    /// The overflow of a placement or a rectangle moved past 64 bits.
    pub fn of(tree: &Tree) -> Result<Drawn, Overflow> {
        let mut units = Vec::new();
        let mut placements = Vec::new();
        for placed in tree.placed(0, "") {
            let (path, at, transform) = placed?;
            if tree.external(at).is_some() {
                continue;
            }
            let record = &tree.geometry(at).passives;
            let placement = placements.len();
            placements.push(Placement {
                path: path.clone(),
                cell: at,
                recorded: !record.is_empty(),
            });
            for (place, unit) in record.iter().enumerate() {
                let rect = transform
                    .checked_rect(&cell_tree::rect(unit.rect.as_option()))
                    .ok_or(Overflow)?;
                let device = if path.is_empty() {
                    unit.device.clone()
                } else {
                    circuit_references::join([&*path, unit.device.as_str()])
                };
                units.push(Unit {
                    placed: Placed { device, rect },
                    placement,
                    record: place,
                });
            }
        }
        Ok(Drawn {
            units,
            placements,
            index: OnceLock::new(),
        })
    }

    /// The units, in the walk's order, which [`Holding`] names by their
    /// places.
    #[must_use]
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The placements that the walk entered, in its order, which each
    /// unit names by its place.
    #[must_use]
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// The unit that holds each point of `points`, in their order: each
    /// unit whose rectangle holds it as a rectangle holds its own lower left
    /// corner, `x0 <= x < x1` and `y0 <= y < y1` (`Query::Holds`), among
    /// every unit of the drawing, and of those the one alone, of a device
    /// that `allowed` allows ([`Holding`]). A point that two units hold is
    /// held by neither, of one device or of two, allowed or not.
    pub fn holding(
        &self,
        points: impl IntoIterator<Item = Option<(i64, i64)>>,
        allowed: impl Fn(&str) -> bool,
    ) -> Vec<Holding> {
        // As many queries as any: a reader looks up every card's point.
        let index = self.index.get_or_init(|| {
            RectIndex::build(self.units.iter().map(|unit| unit.placed.rect), usize::MAX)
        });
        let mut found = Vec::new();
        points
            .into_iter()
            .map(|point| {
                let Some((x, y)) = point else {
                    return Holding::Missing;
                };
                #[cfg_attr(not(test), allow(unused_variables))]
                let visits = index.candidates(
                    Query::Holds,
                    |at| self.units[at].placed.rect,
                    &Rect::new(x, y, x, y),
                    &mut found,
                );
                #[cfg(test)]
                tests::VISITS.with(|v| v.set(v.get() + visits));
                match found.as_slice() {
                    [] => Holding::Outside,
                    &[one] if allowed(&self.units[one].placed.device) => Holding::Held(one),
                    &[one] => Holding::Elsewhere(one),
                    several => Holding::Several(several.to_vec()),
                }
            })
            .collect()
    }
}
