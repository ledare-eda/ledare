// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A capacitor unit's foot, the end of its leg, which the rows place as the
//! unit's terminal b (`<row>.<capacitor>.b.<k>`, docs/layout.md, "Rows of
//! capacitor units"), and what holds a pad off its own plate
//! (proposals/done/expressivity_gaps.md, "What holds a pad off its own plate").
//! The lowering takes a pad and the plate that a stub joins it to as one
//! conductor, and its last proof keeps no space between a shape and a
//! netless bound that it overlaps, so an order against the row's bound is
//! what holds the pad the plate's space from the plate as its decks take
//! it; the host holds a script to one:
//!
//! - at its call, a via that stands on a foot, and an access or a collector
//!   that escapes from one, whose via the lowering stands as near as it
//!   lets it ([`at_foot`]);
//! - after the run, each segment that leaves a foot, a stub, which ends at a
//!   via, or at a point that a via stands at whose stack takes the bottom
//!   plates' metal, at an end of it or within it, that one order holds
//!   beyond the row's bound, on its legs' side: an order that names the
//!   bound and, next to it, the via or a segment that ends at the via or at
//!   the point that it stands at, that orders their shapes with their
//!   pads (no `own`), from the top down with the via below the bound where
//!   the legs leave down, above it where they leave up, on every layer or
//!   on the bottom plates' ([`check`]), by the graph's rule, the crate
//!   `unit_feet`'s, which holds Stick's expansion's graph alike. The
//!   lowering holds apart only an order's neighbours, each two by the space
//!   of the metal that both stand on, so a thing between the bound and the
//!   via, a shield on other metal, or a chain of orders through a third
//!   thing, holds nothing on the plates' metal.

use std::collections::BTreeMap;

use procedural_host::Diagnostic;
use rows::native::Native;

use crate::host::Inputs;
use crate::recorder::{Declared, Recorder};
use crate::things::Kind;

/// The row of capacitor units whose foot the rows' pin `source` is, and
/// whether its legs leave down; None of any other pin.
pub(crate) fn foot<'r>(rows: &'r [Declared], source: &str) -> Option<(&'r str, bool)> {
    let parts: Vec<&str> = source.split('.').collect();
    let [row, _, "b", _] = parts.as_slice() else {
        return None;
    };
    let declared = rows.iter().find(|r| r.name == *row)?;
    let Native::CapacitorUnits(units) = &declared.row else {
        return None;
    };
    Some((declared.name.as_str(), units.legs.str() != Some("up")))
}

/// Why `word` can't stand at, or escape from, the route point `name` at the
/// rows' pin `source`, a foot of the row `row`, whose legs leave down where
/// `down`; None where `source` is no foot.
pub(crate) fn at_foot(rows: &[Declared], word: &str, name: &str, source: &str) -> Option<String> {
    let (row, down) = foot(rows, source)?;
    Some(format!(
        "`{word}` stands a via's pad on `{name}`, the foot of a unit of `{row}` (`{source}`), \
         where it stands within the plate's space of its own plate, as the decks take the plate \
         to reach to the foot: leave the foot by a segment on its metal, `segment(..., {name}, \
         via, ...)`, to a via that an order holds beyond the row's bound, `{}`",
        unit_feet::wanted(row, "via", down)
    ))
}

/// Each stub that leaves a foot of `recorder`'s rows of capacitor units
/// whose via no order holds beyond the row's bound, and each that ends at
/// no via, nor at a point that one stands at with a pad on the plates'
/// metal, at the stub's call, in the order of the things; of `inputs`'
/// PDK's metals. The rule is the graph's (the crate `unit_feet`), which
/// Stick's expansion holds a diagram's graph to too; the host reads it of
/// the graph that the script's things wrote, each foot by its route point's
/// source, on the metal that the rows place it on.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    // A script with no row of capacitor units has no foot to hold.
    if !(recorder.rows.iter()).any(|r| matches!(r.row, Native::CapacitorUnits(_))) {
        return Vec::new();
    }
    let metals = &inputs.tech().pdk().layout.metals;
    let routing = &recorder.routing;
    // Each route point's metal, by its source, as the rows place it.
    let layers: BTreeMap<&str, &str> = (routing.things.iter())
        .filter_map(|thing| match &thing.kind {
            Kind::Terminal(terminal) => Some((terminal.source.as_str(), terminal.layer.as_str())),
            _ => None,
        })
        .collect();
    let found = unit_feet::check(&routing.graph, metals, |source| {
        let (row, down) = foot(&recorder.rows, source)?;
        Some(unit_feet::Foot {
            row: row.to_string(),
            down,
            layer: layers.get(source)?.to_string(),
        })
    });
    // At each stub's call, in the order of the things that the script
    // made, as the graph may hold a thing written after another made later.
    let mut placed: Vec<(usize, Diagnostic)> = found
        .into_iter()
        .filter_map(|unheld| {
            let thing = routing.thing(&unheld.stub)?;
            Some((thing.index, Diagnostic::at(&thing.place, unheld.message)))
        })
        .collect();
    placed.sort_by_key(|(index, _)| *index);
    placed
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .collect()
}

#[cfg(test)]
#[path = "feet_tests.rs"]
mod tests;
