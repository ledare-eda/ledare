// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry statements ask of the fill: which frames mirror theirs,
//! and what each frame's axis height is read from.

use std::collections::BTreeSet;

use expansion_rust_proto::ledare::stick::{AxisHeight, FrameFill, RowPair};
use stick_frontend::variant::{Def, Id, Symmetry, SymmetryKind, Variant};

use super::Expander;

/// Whether the variant asks for its fill to be mirrored across the drawn box's
/// middle row as well as across its axis (expansion.proto's
/// `Expanded.top_to_bottom`, copied to `Cell.top_to_bottom`): a layout of one
/// frame, one of whose symmetry statements is a `mirror_y` without `within`.
/// A layout of several frames never sets it, and says it of each frame
/// instead ([`Expander::frame_fills`]). Nothing checks the drawn geometry
/// against the flag; it suits a drawing that is its own image top to bottom or
/// by a half turn.
pub(in crate::expand) fn top_to_bottom(variant: &Variant) -> bool {
    variant.frames.len() == 1
        && variant
            .frames
            .iter()
            .flat_map(|&frame| &variant.frame(frame).symmetry)
            .any(marks_fill)
}

/// Whether statement `s` asks for its frame's fill mirrored top to bottom: a
/// `mirror_y` without `within`, in any frame, which speaks of its whole frame
/// ([`top_to_bottom`] of a layout of one frame, [`Expander::frame_fills`] of
/// several). One with `within` marks nothing.
pub(super) fn marks_fill(s: &Symmetry) -> bool {
    s.kind == SymmetryKind::MirrorY && s.within.is_none()
}

/// Whether a band defined as `def` is a row whose pairs a statement's lines
/// make row images, as `DeclaredFrame.images` holds them: a row of a
/// capacitor, of capacitor units or of resistors.
fn imaged_row(def: &Def) -> bool {
    matches!(
        def,
        Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Resistors(_)
    )
}

impl Expander<'_> {
    /// Of a layout of several frames, what each frame's statements ask of its
    /// fill (`Expanded.frame_fills`), frames left to right: whether a
    /// `mirror_x` without `within` states its wiring mirrored about its axis,
    /// and, of each `mirror_y` without `within` ([`marks_fill`]), what the
    /// drawing reads its axis height from ([`Self::axis_height`]). None of a
    /// layout of one frame, which asks it of the whole cell
    /// ([`top_to_bottom`]).
    pub(in crate::expand) fn frame_fills(&self) -> Vec<FrameFill> {
        let variant = self.variant;
        if variant.frames.len() < 2 {
            return Vec::new();
        }
        (variant.frames.iter())
            .map(|&frame| {
                let name = self.frame_name(frame);
                let statements = &variant.frame(frame).symmetry;
                FrameFill {
                    left_to_right: (statements.iter())
                        .any(|s| s.kind == SymmetryKind::MirrorX && s.within.is_none()),
                    top_to_bottom: (statements.iter())
                        .filter(|s| marks_fill(s))
                        .map(|s| self.axis_height(frame, &name, s))
                        .collect(),
                    frame: name,
                    ..Default::default()
                }
            })
            .collect()
    }

    /// What establishes the axis height of `s`, a `mirror_y` without `within`
    /// of frame `frame`, named `name`, which the expansion alone knows: its
    /// correspondence, where it writes one; each rail, a tap row, that its
    /// lines make their own image, the middle band of an odd number
    /// (`Judged.lines`), but a resistors' or a diodes' body, which is no row;
    /// and each two of its rows of a capacitor that its lines make each
    /// other's images, a row that is its own image among them, its own of
    /// `DeclaredFrame.images`. Each row by its label, its name in the placed
    /// rows.
    pub(in crate::expand) fn axis_height(&self, frame: Id, name: &str, s: &Symmetry) -> AxisHeight {
        let variant = self.variant;
        let bodies: BTreeSet<Id> = (variant.frame(frame).rows.iter())
            .filter_map(|&id| match &variant.thing(id).def {
                Def::Resistors(row) => Some(row.body),
                Def::Diodes(row) => Some(row.body),
                _ => None,
            })
            .collect();
        let label = |id: Id| variant.thing(id).label.clone();
        let rails = (s.judged.lines.iter())
            .filter(|(a, b)| a == b && !bodies.contains(a))
            .filter(|(a, _)| matches!(variant.thing(*a).def, Def::Rail(_)))
            .filter_map(|(a, _)| label(*a))
            .collect();
        let images = (s.judged.lines.iter())
            .filter(|(a, b)| {
                imaged_row(&variant.thing(*a).def) && imaged_row(&variant.thing(*b).def)
            })
            .filter_map(|(a, b)| {
                Some(RowPair {
                    upper: label(*a)?,
                    lower: label(*b)?,
                    ..Default::default()
                })
            })
            .collect();
        let statement = format!("{name}.{}", s.text);
        AxisHeight {
            correspondence: if self.paired.contains(&s.range) {
                statement.clone()
            } else {
                String::new()
            },
            statement,
            start: s.range.start,
            end: s.range.end,
            rails,
            images,
            cells: s.axis_cells.and_then(label).into_iter().collect(),
            ..Default::default()
        }
    }

    /// Of a layout of one frame, each `mirror_y` without `within`
    /// ([`marks_fill`]) with what establishes its axis height
    /// (`Expanded.top_to_bottom_axes`), as [`Self::frame_fills`] says it of
    /// each frame among several, its correspondence named as one frame's
    /// statement names it, by its text: what a subcell's own drawing reads
    /// to record the height about which it is its own image. None of a
    /// layout of several frames.
    pub(in crate::expand) fn top_to_bottom_axes(&self) -> Vec<AxisHeight> {
        let variant = self.variant;
        let [frame] = variant.frames.as_slice() else {
            return Vec::new();
        };
        (variant.frame(*frame).symmetry.iter())
            .filter(|s| marks_fill(s))
            .map(|s| {
                let named = self.axis_height(*frame, "", s);
                AxisHeight {
                    statement: s.text.clone(),
                    correspondence: if named.correspondence.is_empty() {
                        String::new()
                    } else {
                        s.text.clone()
                    },
                    ..named
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;
