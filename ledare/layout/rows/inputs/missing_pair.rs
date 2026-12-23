// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Why no row mirrors a device or an instance that the schematic pairs, in
//! words that say what to write so that one does, as the layout that draws
//! it may.

use part_rust_proto::ledare::stick::Part;
use rows::native::Native;

use super::owns;

/// Where the layout draws the partner of a device that no row mirrors.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Partner {
    /// In no row of the layout, which no advice to pair two rows fits: there
    /// is one row.
    Undrawn,
    /// In a frame other than the device's, or either in several.
    OtherFrame,
    /// In the one row that draws the device too.
    SameRow,
    /// In another row of the device's frame.
    SameFrame,
}

/// A device or an instance that the schematic pairs with `paired` and that no
/// row mirrors.
pub(super) struct MissingPair<'p> {
    pub(super) device: &'p str,
    pub(super) paired: &'p str,
    /// The first row that draws the device.
    pub(super) row: &'p Native,
    pub(super) partner: Partner,
    /// Whether the rows are a subcell's own layout rather than the block's,
    /// by which the advice differs ([`super::check_pairs_for`]).
    pub(super) in_subcell: bool,
}

impl MissingPair<'_> {
    /// Why the rows mirror no such pair, `owner` the subcell that owns the
    /// device, where one does.
    pub(super) fn why(&self, owner: Option<&Part>) -> String {
        if let Some(part) = owner {
            return self.of_subcell(part);
        }
        match self.row {
            Native::Capacitors(_) => self.of_capacitors(),
            Native::CapacitorUnits(_) => self.of_units(),
            Native::Resistors(_) => self.of_resistors(),
            Native::Diodes(_) => "a row of a diode has no axis, so it mirrors no pair".to_string(),
            _ => format!("{} is in no row with an axis", self.device),
        }
    }

    /// Of a device of the subcell `part`.
    fn of_subcell(&self, part: &Part) -> String {
        let MissingPair { device, paired, .. } = *self;
        if !owns(part, paired) {
            if part.axis || part.top_to_bottom_devices.iter().any(|d| d == device) {
                format!(
                    "{device} is in the subcell {}, and {paired} isn't",
                    part.name
                )
            } else {
                format!(
                    "{device} is in the subcell {}, which has no axis",
                    part.name
                )
            }
        } else if part.top_to_bottom {
            format!(
                "{device} and {paired} are in the subcell {}, whose layout mirrors its \
                 fill top to bottom without picturing {device} and {paired} as images: give \
                 `{}` a vertical axis (`|`) or a checked top-to-bottom pairing of \
                 {device} and {paired} (in a stick diagram, a whole-frame `mirror_y` \
                 pairing their rows and contacts; in a script, `images` for passive rows)",
                part.name, part.name
            )
        } else if part.axis {
            format!(
                "{device} and {paired} are in the subcell {}, whose vertical axis (`|`) \
                 does not mirror {device} and {paired} as images: mirror them across `|` \
                 in a row of `{}` (or in a callee), or pair them top to bottom (in a stick \
                 diagram, a whole-frame `mirror_y` pairing their rows and contacts; in a \
                 script, `images` for passive rows)",
                part.name, part.name
            )
        } else {
            format!(
                "{device} is in the subcell {}, which has no axis",
                part.name
            )
        }
    }

    /// Of a capacitor of a row of its own, which has no axis.
    fn of_capacitors(&self) -> String {
        let MissingPair { device, paired, .. } = *self;
        match (self.partner, self.in_subcell) {
            (Partner::Undrawn, true) => {
                format!(
                    "{paired} isn't drawn in the layout, and a row of a capacitor has no \
                     axis: draw {paired} first, in a row of this subcell's one frame paired \
                     top to bottom (in a stick diagram, a whole-frame mirror_y without \
                     within; in a script, `mirrored_fill()` before single-frame \
                     `place_rows(..., images = ...)`)"
                )
            }
            (Partner::Undrawn, false) => {
                format!(
                    "{paired} isn't drawn in the layout, and a row of a capacitor has no \
                     axis: draw {paired} first, in a row of this frame that the frame makes \
                     this row's image (in a stick diagram, a mirror_y, or a half_turn \
                     without about, of the frame whose band order pairs the two rows; in a \
                     script, `images` on `frame` or single-frame `place_rows`)"
                )
            }
            (Partner::OtherFrame, true) => {
                format!(
                    "{device} and {paired} stand in different frames: a row of a \
                     capacitor has no axis, and a subcell pairs two capacitor rows top to \
                     bottom only within one frame (in a stick diagram, a whole-frame \
                     mirror_y without within; in a script, `mirrored_fill()` before \
                     single-frame `place_rows(..., images = ...)`), or draw {device} and \
                     {paired} in one frame of the block's own layout"
                )
            }
            (Partner::SameRow | Partner::SameFrame, true) => {
                format!(
                    "nothing makes their rows each other's images: a row of a capacitor \
                     has no axis, so pair the two rows top to bottom in this subcell's \
                     one frame (in a stick diagram, a whole-frame mirror_y without \
                     within; in a script, `mirrored_fill()` before single-frame \
                     `place_rows(..., images = ...)`), or draw {device} and {paired} in \
                     one frame of the block's own layout"
                )
            }
            (Partner::OtherFrame, false) => {
                format!(
                    "{device} and {paired} stand in different frames: a row of a capacitor \
                     has no axis, and row images pair two different rows within one frame; \
                     put the rows that draw {device} and {paired} in one frame and make them \
                     each other's images there (in a stick diagram, a mirror_y, or a \
                     half_turn without about, of the frame whose band order pairs the two \
                     rows; in a script, `images` on `frame` or single-frame `place_rows`)"
                )
            }
            (Partner::SameRow | Partner::SameFrame, false) => {
                format!(
                    "nothing makes their rows each other's images: a row of a capacitor has \
                     no axis, so its frame must make its row the image of the row that draws \
                     {paired} (in a stick diagram, a mirror_y, or a half_turn without about, \
                     of the frame whose band order pairs the two rows; in a script, `images` \
                     on `frame` or single-frame `place_rows`)"
                )
            }
        }
    }

    /// Of a capacitor of a row of capacitor units.
    fn of_units(&self) -> String {
        let MissingPair { device, paired, .. } = *self;
        match (self.partner, self.in_subcell) {
            (Partner::Undrawn, true) => {
                format!(
                    "{paired} isn't drawn in the layout: draw it first, in this row with an \
                     axis (`|`), its units opposite {device}'s, or in a second row paired \
                     top to bottom in this subcell's one frame (a whole-frame mirror_y in a \
                     diagram, or `mirrored_fill()` before single-frame `place_rows(..., \
                     images = ...)` in a script)"
                )
            }
            (Partner::Undrawn, false) => {
                format!(
                    "{paired} isn't drawn in the layout: draw it first, in this row with an \
                     axis (`|`), its units opposite {device}'s, or in a row of this frame \
                     that the frame makes this row's image (`images` on `frame` or \
                     single-frame `place_rows`)"
                )
            }
            (Partner::OtherFrame, true) => {
                format!(
                    "{device} and {paired} stand in different frames: put {device} and \
                     {paired} in one row with an axis (`|`), their units opposite each \
                     other, or draw them in two rows of one frame of a top-to-bottom \
                     subcell (a whole-frame mirror_y in a diagram, or `mirrored_fill()` \
                     before single-frame `place_rows(..., images = ...)` in a script)"
                )
            }
            (Partner::SameRow | Partner::SameFrame, true) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row \
                     another's image: put {device} and {paired} in one row with an axis \
                     (`|`), their units opposite each other, or pair their two rows top \
                     to bottom in this subcell's one frame (a whole-frame mirror_y in a \
                     diagram, or `mirrored_fill()` before single-frame `place_rows(..., \
                     images = ...)` in a script)"
                )
            }
            (Partner::OtherFrame, false) => {
                format!(
                    "{device} and {paired} stand in different frames: put {device} and \
                     {paired} in one row with an axis (`|`), their units opposite each other, \
                     or put their rows in one frame and pair those two different rows with \
                     `images` on `frame` or single-frame `place_rows`"
                )
            }
            (Partner::SameRow, false) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row another's \
                     image: put {device} and {paired} in one row with an axis (`|`), their \
                     units opposite each other, or draw them in two different rows in one \
                     frame and pair those rows with `images` on `frame` or single-frame \
                     `place_rows`"
                )
            }
            (Partner::SameFrame, false) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row another's \
                     image: put {device} and {paired} in one row with an axis (`|`), their \
                     units opposite each other, or have their frame make those two different \
                     rows each other's images (`images` on `frame` or single-frame \
                     `place_rows`)"
                )
            }
        }
    }

    /// Of a resistor.
    fn of_resistors(&self) -> String {
        let MissingPair { device, paired, .. } = *self;
        match (self.partner, self.in_subcell) {
            (Partner::Undrawn, true) => {
                format!(
                    "{paired} isn't drawn in the layout: draw it first, in this row with \
                     an axis (`|`), or in a second resistor row with the opposite `tap` \
                     side paired top to bottom in this subcell's one frame (a \
                     whole-frame mirror_y in a diagram, or `mirrored_fill()` before \
                     single-frame `place_rows(..., images = ...)` in a script)"
                )
            }
            (Partner::OtherFrame, true) => {
                format!(
                    "{device} and {paired} stand in different frames: put {device} and \
                     {paired} in one row with an axis (`|`) in one frame, or in two rows \
                     with opposite `tap` sides in one frame of a top-to-bottom subcell \
                     (a whole-frame mirror_y in a diagram, or `mirrored_fill()` before \
                     single-frame `place_rows(..., images = ...)` in a script)"
                )
            }
            (Partner::SameRow | Partner::SameFrame, true) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row \
                     another's image: put {device} and {paired} in one row with an axis \
                     (`|`), or pair their two rows with opposite `tap` sides top to \
                     bottom in this subcell's one frame (a whole-frame mirror_y in a \
                     diagram, or `mirrored_fill()` before single-frame `place_rows(..., \
                     images = ...)` in a script)"
                )
            }
            (Partner::Undrawn, false) => {
                format!(
                    "{paired} isn't drawn in the layout: draw it first, in this row with an \
                     axis (`|`), or in a second resistor row of this frame with the opposite \
                     `tap` side made this row's image (in a stick diagram, a mirror_y, or a \
                     half_turn without about; in a script, `images` on `frame` or \
                     single-frame `place_rows`)"
                )
            }
            (Partner::OtherFrame, false) => {
                format!(
                    "{device} and {paired} stand in different frames: put {device} and \
                     {paired} in one row with an axis (`|`), or in two rows of one frame \
                     with opposite `tap` sides made each other's images"
                )
            }
            (Partner::SameRow, false) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row another's \
                     image: put {device} and {paired} opposite each other about an axis \
                     (`|`), or in two rows of one frame with opposite `tap` sides made each \
                     other's images"
                )
            }
            (Partner::SameFrame, false) => {
                format!(
                    "{device} is in no row with an axis, and nothing makes its row another's \
                     image: put {device} and {paired} in one row with an axis (`|`), or make \
                     their rows each other's images with opposite `tap` sides (in a stick \
                     diagram, a mirror_y, or a half_turn without about; in a script, `images` \
                     on `frame` or single-frame `place_rows`)"
                )
            }
        }
    }
}
