// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cells placed in a layout's top cell, the top's own among them, at
//! any depth, and what each records of its passives (cell.proto's
//! `Geometry.passives` and `Geometry.turned`) and of its transistors'
//! fingers (`Geometry.fingers`) moved to where it stands in the top: [`Walk`],
//! the one walk that every Rust reader of a `Tree`'s records takes
//! (decisions/layout_library.md, "A cell records each strip and each top plate
//! that it draws, ..."); passive_units.py's `placed` reads a Python cell, not a
//! `Tree`, and composes its own placements, as its docstring says why.
//!
//! The walk is one traversal of the tree, `Tree::standing`, which gives
//! each cell that `Tree::walk` enters, in its order, with where it stands
//! in the top, its placement composed with the one above it as the
//! traversal enters it, and goes on past a composition that passes 64 bits.
//! The walk keeps, for as long as it lives, the placements, those drawn
//! elsewhere left out and listed apart ([`Walk::externals`]), and where each
//! entered cell stands, by its serial and by its path, the last of a path's,
//! those drawn elsewhere among them.
//! A lookup gives where a placement itself stands ([`Walk::transform`]) or
//! where its path's last stands ([`Walk::at_path`]), as a caller that looks
//! a path up keeps the last (`Tree::placed`); where any placement passed
//! 64 bits, every lookup is refused the overflow, and a reader that looks
//! none up is refused nothing. Each reader's rule of which it looks up, and
//! for which placements, is stated with the reader.
//!
//! [`Drawn`] is each strip and plate of the walk where it stands in the top,
//! with its device by its path: a device of the top cell's module as its
//! cell records it, "R1"; one of a placed block's by the block's instance
//! path and its name, "X1/R1", "X1/X3/C2", written by the references' crate,
//! as a finger's device is named. It looks up the unit that holds a point
//! ([`Drawn::holding`]) by the lookup of rectangles that holds a point, which
//! a cell's recognised fingers share (rect_index.rs's `PointLookup`): the
//! join of an extracted passive's point to its drawn unit
//! (proposals/done/names_and_terminals.md, "Whose card a
//! passive's is"), which the block under test's annotation reads
//! (spec/dut/places/places.rs's `place_cards`), and the symmetry check's
//! drops of passives in parallel, of the units that its input holds
//! (signoff/symmetry/allocation.rs's `Evidence` and `owners`), which gives
//! it the fingers recognised in the cells too ([`Drawn::of_fingers`]), of
//! MOSFETs in parallel. The sign-off's
//! readers of the cells, the passives' units, the routing over resistors and
//! the matched cuts, read the walk with each device by its name in its
//! cell's module (signoff/cells/matched.rs), the fingers' recognition its
//! recorded fingers so (signoff/cells/tree_fingers.rs), and the
//! electromigration check its turned plates
//! (signoff/electromigration/check.rs's `Flat`).

use std::collections::HashMap;
use std::rc::Rc;

use cell_tree::{Overflow, Tree};
use geometry::{Rect, Transform};
use rect_index::PointLookup;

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
/// tree's cells, its serial, the count of the cells that `Tree::walk`
/// entered before it, those drawn elsewhere among them (as
/// `cell_tree::Flat::serial` counts them), and whether its cell records any
/// strip or plate (`Geometry.passives`), which tells a cell drawn before the
/// record, or of no passive row, from one whose record lacks a unit. A cell
/// drawn elsewhere is no placement of the walk's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub path: Rc<str>,
    pub cell: usize,
    pub serial: u64,
    pub recorded: bool,
}

/// The placements of a tree's top, in the order of `Tree::walk`; the cells
/// drawn elsewhere that it entered, each by its path and its place among
/// the tree's cells; and where each cell that it entered stands in the top,
/// by its serial and by its path, the last of a path's, those drawn
/// elsewhere among them: all of one traversal of the tree
/// (`Tree::standing`), kept as long as the walk.
pub struct Walk<'t> {
    tree: &'t Tree,
    placements: Vec<Placement>,
    externals: Vec<(Rc<str>, usize)>,
    standing: Result<Vec<Transform>, Overflow>,
    last: HashMap<Rc<str>, usize>,
}

impl<'t> Walk<'t> {
    /// The placements of `tree`'s top: the top's own first, then each
    /// placed cell, depth first, in the order that it was placed, but those
    /// drawn elsewhere; and where each cell stands, or the overflow of any.
    #[must_use]
    pub fn of(tree: &'t Tree) -> Walk<'t> {
        let mut placements = Vec::new();
        let mut externals = Vec::new();
        let mut standing = Vec::new();
        let mut last = HashMap::new();
        for ((path, cell, transform), serial) in tree.standing(0, "").zip(0u64..) {
            last.insert(path.clone(), standing.len());
            standing.push(transform);
            if tree.external(cell).is_some() {
                externals.push((path, cell));
            } else {
                placements.push(Placement {
                    path,
                    cell,
                    serial,
                    recorded: !tree.geometry(cell).passives.is_empty(),
                });
            }
        }
        Walk {
            tree,
            placements,
            externals,
            standing: standing.into_iter().collect::<Option<_>>().ok_or(Overflow),
            last,
        }
    }

    /// The placements, in the walk's order.
    #[must_use]
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// The cells drawn elsewhere that the walk entered and left out, each
    /// by its path and its place among the tree's cells, in the walk's
    /// order.
    #[must_use]
    pub fn externals(&self) -> &[(Rc<str>, usize)] {
        &self.externals
    }

    /// Where the cell entered `at`th stands in the top.
    fn standing(&self, at: usize) -> Result<Transform, Overflow> {
        Ok(self.standing.as_ref().map_err(|&overflow| overflow)?[at])
    }

    /// Where `placement`, one of the walk's, stands in the top, the top's
    /// own the identity.
    ///
    /// # Errors
    ///
    /// The overflow of any placement of the tree's.
    pub fn transform(&self, placement: &Placement) -> Result<Transform, Overflow> {
        self.standing(usize::try_from(placement.serial).expect("a walk's serials index its cells"))
    }

    /// Where the last cell that the walk entered at `placement`'s path
    /// stands in the top, one drawn elsewhere among them.
    ///
    /// # Errors
    ///
    /// The overflow of any placement of the tree's.
    pub fn at_path(&self, placement: &Placement) -> Result<Transform, Overflow> {
        self.standing(self.last[&placement.path])
    }

    /// The strips and plates that `placement`'s cell records drawing
    /// (`Geometry.passives`), in the record's order, each where `transform`
    /// moves it, with its device by its name in the cell's module.
    ///
    /// # Errors
    ///
    /// The overflow of a rectangle moved past 64 bits.
    pub fn passives(
        &self,
        placement: &Placement,
        transform: &Transform,
    ) -> Result<Vec<(Rect, &'t str)>, Overflow> {
        let units = &self.tree.geometry(placement.cell).passives;
        moved(
            transform,
            (units.iter()).map(|u| (u.rect.as_option(), u.device.as_str())),
        )
    }

    /// The fingers that `placement`'s cell records drawing
    /// (`Geometry.fingers`), each its channel, with its device, "" of a
    /// dummy's, as [`Walk::passives`] moves its units.
    ///
    /// # Errors
    ///
    /// The overflow of a rectangle moved past 64 bits.
    pub fn fingers(
        &self,
        placement: &Placement,
        transform: &Transform,
    ) -> Result<Vec<(Rect, &'t str)>, Overflow> {
        let fingers = &self.tree.geometry(placement.cell).fingers;
        moved(
            transform,
            (fingers.iter()).map(|f| (f.rect.as_option(), f.device.as_str())),
        )
    }

    /// The top plates whose turn `placement`'s cell records
    /// (`Geometry.turned`), each with its device, as [`Walk::passives`]
    /// moves them.
    ///
    /// # Errors
    ///
    /// The overflow of a rectangle moved past 64 bits.
    pub fn turned(
        &self,
        placement: &Placement,
        transform: &Transform,
    ) -> Result<Vec<(Rect, &'t str)>, Overflow> {
        let turned = &self.tree.geometry(placement.cell).turned;
        moved(
            transform,
            (turned.iter()).flat_map(|t| t.plates.iter().map(|p| (Some(p), t.device.as_str()))),
        )
    }
}

/// `records`, each rectangle where `transform` moves it, with its device.
fn moved<'r>(
    transform: &Transform,
    records: impl Iterator<Item = (Option<&'r cell_rust_proto::ledare::Rect>, &'r str)>,
) -> Result<Vec<(Rect, &'r str)>, Overflow> {
    records
        .map(|(r, device)| {
            let moved = (transform.checked_rect(&cell_tree::rect(r))).ok_or(Overflow)?;
            Ok((moved, device))
        })
        .collect()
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

/// `device` of the cell placed at `path` by its path, "R1" of the top's own.
fn by_path(path: &str, device: &str) -> String {
    if path.is_empty() {
        device.to_owned()
    } else {
        circuit_references::join([path, device])
    }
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
/// top cell ([`Drawn::of`]), or every finger recognised in them
/// ([`Drawn::of_fingers`]), each with its placement, and the lookup of their
/// rectangles (`rect_index::PointLookup`), each by its unit's place, of the
/// units, read-only, which it keeps in step with.
#[derive(Clone, Debug)]
pub struct Drawn {
    units: Vec<Unit>,
    placements: Vec<Placement>,
    lookup: PointLookup,
}

impl Drawn {
    /// The units that `tree`'s top cell and the cells placed in it record
    /// ([`Walk::passives`]), each moved by its own placement's composed
    /// transform ([`Walk::transform`]): the top's own first, then each
    /// placed cell's in the walk's order, each cell's in its record's order.
    /// Every placement is looked up, one whose cell records nothing too.
    ///
    /// # Errors
    ///
    /// The overflow of any placement or of a rectangle moved past 64 bits.
    pub fn of(tree: &Tree) -> Result<Drawn, Overflow> {
        let walk = Walk::of(tree);
        let mut units = Vec::new();
        for (at, placement) in walk.placements().iter().enumerate() {
            let transform = walk.transform(placement)?;
            let path = &*placement.path;
            for (record, (rect, device)) in walk
                .passives(placement, &transform)?
                .into_iter()
                .enumerate()
            {
                let device = by_path(path, device);
                units.push(Unit {
                    placed: Placed { device, rect },
                    placement: at,
                    record,
                });
            }
        }
        Ok(Drawn::with(units, walk.placements))
    }

    /// `fingers`, those recognised in `tree`'s cells
    /// (signoff/cells/tree_fingers.rs), as the units: each the path of its
    /// cell, its device by its name there, a dummy's too, and its channel in
    /// the top, in their order, its place among them its `record`. Every
    /// placement is `recorded`, as the recognition holds each cell to its
    /// devices' counts of fingers, whether or not the cell records them.
    pub fn of_fingers<'f>(
        tree: &Tree,
        fingers: impl IntoIterator<Item = (&'f str, &'f str, Rect)>,
    ) -> Drawn {
        let mut placements = Walk::of(tree).placements;
        for placement in &mut placements {
            placement.recorded = true;
        }
        let at: HashMap<&str, usize> = (placements.iter().enumerate())
            .map(|(at, placement)| (&*placement.path, at))
            .collect();
        let units = (fingers.into_iter().enumerate())
            .map(|(record, (path, device, rect))| Unit {
                placed: Placed {
                    device: by_path(path, device),
                    rect,
                },
                placement: at[path],
                record,
            })
            .collect();
        Drawn::with(units, placements)
    }

    fn with(units: Vec<Unit>, placements: Vec<Placement>) -> Drawn {
        Drawn {
            lookup: PointLookup::new(units.iter().map(|unit| unit.placed.rect).collect()),
            units,
            placements,
        }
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
        let mut found = Vec::new();
        points
            .into_iter()
            .map(|point| {
                let Some(point) = point else {
                    return Holding::Missing;
                };
                #[cfg_attr(not(test), allow(unused_variables))]
                let visits = self.lookup.holding(point, &mut found);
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
