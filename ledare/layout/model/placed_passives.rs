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
//! placement's cell records any unit, and its place in the record, and an
//! index of the units by where they stand, which gives each point the unit
//! that holds it ([`Drawn::holding`]): the join of an extracted passive's
//! point to its drawn unit that the block under test's annotation
//! (spec/dut/places/places.rs's `place_cards`) and the symmetry check
//! (signoff/symmetry/allocation.rs's `Evidence`) share
//! (decisions/layout_library.md, "A cell records each strip and each top
//! plate that it draws, ...").

use std::collections::HashMap;
use std::rc::Rc;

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
/// top cell, each with its placement, and an index of them by where they
/// stand.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub units: Vec<Unit>,
    pub placements: Vec<Placement>,
    index: Index,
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
        let index = Index::of(units.iter().map(|unit| unit.placed.rect).collect());
        Ok(Drawn {
            units,
            placements,
            index,
        })
    }

    /// The unit that holds each point of `points`, in their order: each
    /// unit whose rectangle holds it as a rectangle holds its own lower left
    /// corner, `x0 <= x < x1` and `y0 <= y < y1`, among every unit of the
    /// drawing, and of those the one alone, of a device that `allowed`
    /// allows ([`Holding`]). A point that two units hold is held by
    /// neither, of one device or of two, allowed or not.
    pub fn holding(
        &self,
        points: impl IntoIterator<Item = Option<(i64, i64)>>,
        allowed: impl Fn(&str) -> bool,
    ) -> Vec<Holding> {
        points
            .into_iter()
            .map(|point| {
                let Some((x, y)) = point else {
                    return Holding::Missing;
                };
                match self.index.holding(x, y).as_slice() {
                    [] => Holding::Outside,
                    &[one] if allowed(&self.units[one].placed.device) => Holding::Held(one),
                    &[one] => Holding::Elsewhere(one),
                    several => Holding::Several(several.to_vec()),
                }
            })
            .collect()
    }
}

/// The units' rectangles, in their order, by the cells of a grid that they
/// overlap, so that a point's lookup reads the few in its own cell: a cell
/// the median width and height of the rectangles, each rectangle in every
/// cell that it overlaps, and a rectangle that overlaps more than `SPREAD`
/// cells in `wide`, which every lookup reads.
#[derive(Clone, Debug, Default)]
struct Index {
    rects: Vec<Rect>,
    width: i64,
    height: i64,
    cells: HashMap<(i64, i64), Vec<usize>>,
    wide: Vec<usize>,
}

/// The most cells of the grid that a rectangle is indexed in; one that
/// overlaps more is read by every lookup.
const SPREAD: i128 = 64;

/// The median of `sides`, at least 1.
fn median(mut sides: Vec<i64>) -> i64 {
    sides.sort_unstable();
    sides.get(sides.len() / 2).copied().unwrap_or(1).max(1)
}

/// How far `a` is from `b`, as far as an i64 holds.
fn span(a: i64, b: i64) -> i64 {
    i64::try_from(b.abs_diff(a)).unwrap_or(i64::MAX)
}

impl Index {
    fn of(rects: Vec<Rect>) -> Index {
        let held = || rects.iter().filter(|r| r.x0 < r.x1 && r.y0 < r.y1);
        let mut index = Index {
            width: median(held().map(|r| span(r.x0, r.x1)).collect()),
            height: median(held().map(|r| span(r.y0, r.y1)).collect()),
            ..Default::default()
        };
        for (at, r) in rects.iter().enumerate() {
            // An empty rectangle holds no point.
            if r.x0 >= r.x1 || r.y0 >= r.y1 {
                continue;
            }
            let (cx0, cy0) = index.cell(r.x0, r.y0);
            let (cx1, cy1) = index.cell(r.x1 - 1, r.y1 - 1);
            let spread =
                (i128::from(cx1) - i128::from(cx0) + 1) * (i128::from(cy1) - i128::from(cy0) + 1);
            if spread > SPREAD {
                index.wide.push(at);
                continue;
            }
            for cx in cx0..=cx1 {
                for cy in cy0..=cy1 {
                    index.cells.entry((cx, cy)).or_default().push(at);
                }
            }
        }
        index.rects = rects;
        index
    }

    /// The grid's cell of the point `(x, y)`.
    fn cell(&self, x: i64, y: i64) -> (i64, i64) {
        (x.div_euclid(self.width), y.div_euclid(self.height))
    }

    /// The places of the rectangles that hold `(x, y)`, ascending.
    fn holding(&self, x: i64, y: i64) -> Vec<usize> {
        let near = self
            .cells
            .get(&self.cell(x, y))
            .map_or(&[][..], Vec::as_slice);
        let mut found: Vec<usize> = (near.iter().chain(&self.wide))
            .copied()
            .filter(|&at| {
                let r = &self.rects[at];
                r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1
            })
            .collect();
        found.sort_unstable();
        found
    }
}
