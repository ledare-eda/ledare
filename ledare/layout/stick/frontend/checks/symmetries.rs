// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a symmetry statement that read its columns' `over` and its
//! `axis`. What its points' images are is [`crate::symmetry`]'s.

use crate::variant::*;

use super::Checker;

impl<'a> Checker<'a> {
    /// Under a statement centred on the frame's axis, which swaps left and
    /// right, a `mirror_x` or a `half_turn` without `about`, a part's image
    /// is the image set's part of the same word and count, as the axis is
    /// the centre that both count from (stick_format.md, "Symmetry"): so
    /// two columns that it pairs stand over parts alike, or neither over a
    /// part. Under a `half_turn` about two sets, whose centre may stand off
    /// the axis, the expansion checks them on the placed rows.
    pub(super) fn over_parts(&mut self, symmetry: &Symmetry) {
        if symmetry.about.is_some() {
            return;
        }
        let parts = |column: &Column| -> Vec<(PartEnd, i64)> {
            column
                .over
                .iter()
                .flat_map(|over| over.parts.iter().map(|p| (p.end, p.n)))
                .collect()
        };
        let how = if symmetry.kind.swaps_x() {
            "which turns about the frame's axis"
        } else {
            "which keeps each part on its own side of the frame's axis"
        };
        for &(a, b) in &symmetry.columns {
            let (x, y) = (self.v.column(a), self.v.column(b));
            if x.over.as_ref().is_some_and(|o| o.pins.is_some())
                || y.over.as_ref().is_some_and(|o| o.pins.is_some())
            {
                // Expansion's `over_images` checks placed contacts when either
                // column narrows `over` by `only`/`without`.
                continue;
            }
            let (px, py) = (parts(x), parts(y));
            if px == py {
                continue;
            }
            let range = [y, x]
                .iter()
                .find_map(|c| c.over.as_ref().filter(|o| !o.parts.is_empty()))
                .map_or(symmetry.range, |over| over.range);
            self.fail(
                range,
                format!(
                    "{} and {} are images under this {}, {how}, \
                     but stand over different parts: a part's image is the image set's part \
                     of the same word and count",
                    self.name(a),
                    self.name(b),
                    symmetry.kind.word()
                ),
            );
        }
    }

    /// A `mirror_y`'s `axis`, `row`, of `symmetry`, a statement of frame
    /// `f`: the row of cells whose subcell is its own image top to bottom,
    /// whose own axis height, which its cell records, the statement relies
    /// on for its frame's fill (stick_format.md, "Symmetry"). Refused where
    /// the statement has `within`, which asks nothing of the fill; in the
    /// block's own layout of one frame, whose fill is mirrored about its box's
    /// middle row and reads no source; where the row stands in another frame,
    /// places instances rather than a subcell, or turns its subcell a quarter,
    /// which lays the subcell's axis across; and where the statement's lines
    /// don't make the row its own image, the middle band of an odd number,
    /// as the frame's axis then stands elsewhere than the subcell's.
    pub(super) fn axis_cells(&mut self, f: usize, symmetry: &Symmetry, row: Id) {
        let name = self.name(row);
        let says = "`axis` names a row of cells, alone in it a subcell whose diagram is its own \
                    image top to bottom, whose own axis height its frame's fill is mirrored about";
        if symmetry.within.is_some() {
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y` has `within`, which asks nothing of its frame's fill, and \
                     `axis`, {name}, which gives the height that its frame's fill is mirrored \
                     about: drop one"
                ),
            );
            return;
        }
        if self.v.frames.len() < 2 && self.v.part.is_none() {
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y`'s `axis`, {name}, gives no height here: a layout of one \
                     frame mirrors its fill about its drawn box's middle row, which reads no \
                     source; {says}, in a frame among several or in a subcell's own layout"
                ),
            );
            return;
        }
        if self.ix.height(row).is_some_and(|(rf, _)| rf != f) {
            self.fail(
                symmetry.range,
                format!(
                    "{name} is a row of another frame than this statement's, which speaks of its \
                     own"
                ),
            );
            return;
        }
        let Def::Cells(cells) = &self.v.thing(row).def else {
            return;
        };
        let Some(subcell) = &cells.subcell else {
            self.fail(
                symmetry.range,
                format!("{name} places the schematic's instances, not a subcell: {says}"),
            );
            return;
        };
        if let Some((_, turn)) = cells.turned.iter().find(|(_, t)| t.rem_euclid(180) == 90) {
            self.fail(
                symmetry.range,
                format!(
                    "{name} turns its subcell `{subcell}` by {turn}, which lays the subcell's own \
                     axis across, where no height can stand on it: turn it 180, or not at all, \
                     or establish the frame's axis height otherwise"
                ),
            );
            return;
        }
        if !symmetry
            .judged
            .lines
            .iter()
            .any(|&(a, b)| a == row && b == row)
        {
            let partner = symmetry.judged.lines.iter().find_map(|&(a, b)| {
                if a == row {
                    Some(b)
                } else if b == row {
                    Some(a)
                } else {
                    None
                }
            });
            let why = match partner {
                Some(other) => format!("its lines pair {name} with {}", self.name(other)),
                None => format!("its lines don't take {name}"),
            };
            self.fail(
                symmetry.range,
                format!(
                    "this `mirror_y` relies on {name}'s subcell's own axis height, but {why}: \
                     the subcell's axis stands on the frame's where the statement makes its row \
                     its own image, the middle band of an odd number of its lines"
                ),
            );
            return;
        }
        if let Some(callee) = self.v.callees.iter().find(|c| c.name == *subcell)
            && !callee.top_to_bottom
        {
            self.fail(
                symmetry.range,
                format!(
                    "{name} places the subcell `{subcell}`, whose own layout has no whole-frame \
                     `mirror_y` (without `within`) on one frame, so its drawing records no axis \
                     height: add a whole-frame `mirror_y` (such as `mirror_y(axis = ...)` when \
                     wrapping a subcell) in `{subcell}`, or establish the frame's axis height \
                     otherwise"
                ),
            );
        }
    }
}
