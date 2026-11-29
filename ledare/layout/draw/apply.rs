// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a snapshot of a layout read of its state, which `apply` finds
//! unchanged before it writes what a routing lowering drew on the snapshot
//! (`Origin`), and the order in which `apply` writes it (`Apply`, `apply`):
//! `Layout.apply`'s, step by step, each step stopping the rest where it
//! fails and leaving the steps before it written, as Python's did. The
//! cell's writes among them are of the cell's own values (`CellWrites`), as
//! the drawing program writes them into its cells file's `Geometry`
//! message (cell.proto) and Python's `Layout` into its `Cell`.

use std::collections::BTreeSet;

use crate::Edge;

/// What a snapshot read of its layout's state (`Layout.snapshot`): the
/// layout, by its state's identity (`layout`); the rows as placed, the
/// caller's object, which `matches` compares by identity; what was drawn,
/// where it stands (`drawing`: the cell's shapes, pins and instances' names
/// and transforms, as the caller holds them); the statements stated, each
/// the caller's object; the edges at which the cell abuts; the pins'
/// places, by port, sorted; whether the cell is finished; and how many
/// routing lowerings drew in it.
#[derive(Clone, Debug)]
pub struct Origin<O, D> {
    pub layout: u64,
    pub rows: Option<O>,
    pub drawing: D,
    pub stated: Vec<O>,
    pub abutting: BTreeSet<Edge>,
    pub positions: Vec<(String, i64)>,
    pub frozen: bool,
    pub lowerings: u64,
}

/// How an origin's caller compares what it holds of its own: the rows by
/// identity, the drawing and each statement by value, as Python's `is` and
/// `==` did; a comparison may fail, as Python's `==` may raise.
pub trait Compare<O, D> {
    type Error;
    fn same_rows(&mut self, a: &O, b: &O) -> bool;
    fn same_drawing(&mut self, a: &D, b: &D) -> Result<bool, Self::Error>;
    fn same_statement(&mut self, a: &O, b: &O) -> Result<bool, Self::Error>;
}

impl<O, D> Origin<O, D> {
    /// Whether `now` is the state that this origin read, compared as
    /// `_Origin.matches` compared it: the rows by identity first, then the
    /// layout, the drawing, the statements, the edges, the pins' places,
    /// whether finished and the lowerings' count, in turn, each compared
    /// only where those before it are the same, as Python compared the
    /// tuple of them; the statements as a tuple's items, those that both
    /// hold in turn, then their counts, as CPython compares tuples.
    pub fn matches<C: Compare<O, D>>(&self, now: &Self, compare: &mut C) -> Result<bool, C::Error> {
        let rows = match (&self.rows, &now.rows) {
            (None, None) => true,
            (Some(a), Some(b)) => compare.same_rows(a, b),
            _ => false,
        };
        if !rows
            || self.layout != now.layout
            || !compare.same_drawing(&self.drawing, &now.drawing)?
        {
            return Ok(false);
        }
        // As CPython compares two tuples: the items that both hold, in
        // turn, then the counts (`tuplerichcompare`, which unlike a list's
        // comparison has no early test of the lengths).
        for (a, b) in self.stated.iter().zip(&now.stated) {
            if !compare.same_statement(a, b)? {
                return Ok(false);
            }
        }
        if self.stated.len() != now.stated.len() {
            return Ok(false);
        }
        Ok(self.abutting == now.abutting
            && self.positions == now.positions
            && self.frozen == now.frozen
            && self.lowerings == now.lowerings)
    }
}

/// The steps of `Layout.apply`, each a write of what a lowering drew, in
/// the order that `apply` runs them: each reads what it writes of the
/// lowering's result only when it runs, so that one that fails, reading or
/// writing, leaves the steps before it written and none after.
pub trait Apply {
    type Error;
    /// That the layout is the state that the snapshot read
    /// (`Origin::matches`), its refusal otherwise.
    fn unchanged(&mut self) -> Result<(), Self::Error>;
    /// The statements stated of the snapshot, stated of the layout.
    fn staged(&mut self) -> Result<(), Self::Error>;
    /// The rows' least figures that the snapshot's rules hold, the layout's.
    fn least_rows(&mut self) -> Result<(), Self::Error>;
    /// The rows that the snapshot placed again, where they aren't the
    /// layout's, placed so in the layout: the rows' shapes replaced and the
    /// cells that their rows of cells placed moved (`CellWrites`), and the
    /// rows' state.
    fn rows_again(&mut self) -> Result<(), Self::Error>;
    /// Each shape that the lowering drew, added, in its order.
    fn shapes(&mut self) -> Result<(), Self::Error>;
    /// Each of its exports' pins, added, in its order.
    fn pins(&mut self) -> Result<(), Self::Error>;
    /// The wires that it ended at the cell's edge, and those that may meet
    /// a neighbour's.
    fn wires(&mut self) -> Result<(), Self::Error>;
    /// The spacings, widths and same metal that it kept, stated.
    fn kept(&mut self) -> Result<(), Self::Error>;
    /// Why it kept vias at one cut.
    fn cuts_kept(&mut self) -> Result<(), Self::Error>;
    /// Its open choices' values.
    fn choices(&mut self) -> Result<(), Self::Error>;
    /// Its count among the lowerings, the vias and orders that it found,
    /// and the cuts that the named vias drew.
    fn found(&mut self) -> Result<(), Self::Error>;
    /// The pads of the rooms that it kept for G13's end pads, each.
    fn reserved_pads(&mut self) -> Result<(), Self::Error>;
}

/// The step names of `Apply`, in its order, as `apply` runs them.
pub const STEPS: [&str; 12] = [
    "unchanged",
    "staged",
    "least_rows",
    "rows_again",
    "shapes",
    "pins",
    "wires",
    "kept",
    "cuts_kept",
    "choices",
    "found",
    "reserved_pads",
];

/// Runs `steps` in `Layout.apply`'s order, stopping at the first that
/// fails, whose error it gives.
pub fn apply<A: Apply>(steps: &mut A) -> Result<(), A::Error> {
    steps.unchanged()?;
    steps.staged()?;
    steps.least_rows()?;
    steps.rows_again()?;
    steps.shapes()?;
    steps.pins()?;
    steps.wires()?;
    steps.kept()?;
    steps.cuts_kept()?;
    steps.choices()?;
    steps.found()?;
    steps.reserved_pads()
}

/// The writes into the layout's cell that `apply` makes, each of the
/// cell's own values (`Shape`, `Transform`), as the drawing program makes
/// them in its cells file's `Geometry` message and Python's `Layout` in its
/// `Cell`: the rows' shapes replaced by those of the rows placed again,
/// each cell that a row of cells placed moved where they put it, each
/// shape that a lowering drew added, and each of its exports' pins.
///
/// Every write is refused on a finished cell. A shape is written as
/// Ledare's own, whatever the value given holds of its source, its relaxed
/// strip and its scope: drawn by Ledare (cell.proto's `GENERATED`), no
/// relaxed strip, no scope, as `Layout._place_again` and
/// `Layout._add_generated` write it. A shape added is refused first where
/// its layer is none of the PDK's or its net none of the schematic's, in
/// `statements::generated_problem`'s words, as `_add_generated` refuses
/// it. A pin is written with no scope, as `Cell.pin` writes it, its layer
/// and net unchecked. A refused write writes nothing; those before it
/// stand.
pub trait CellWrites {
    type Shape;
    type Transform;
    type Error;
    /// The shapes `start..end`, the rows' own, replaced by `shapes`, each
    /// written as Ledare's.
    fn replace_shapes(
        &mut self,
        start: usize,
        end: usize,
        shapes: Vec<Self::Shape>,
    ) -> Result<(), Self::Error>;
    /// The instance `name` placed at `transform`.
    fn move_instance(&mut self, name: &str, transform: Self::Transform) -> Result<(), Self::Error>;
    /// `shape` added, checked as `generated_problem` checks it, written as
    /// Ledare's.
    fn add_shape(&mut self, shape: Self::Shape) -> Result<(), Self::Error>;
    /// A pin of `net` on `shape`'s layer over its rect, of no scope.
    fn add_pin(&mut self, net: &str, shape: Self::Shape) -> Result<(), Self::Error>;
}

#[cfg(test)]
#[path = "apply_tests.rs"]
mod tests;
