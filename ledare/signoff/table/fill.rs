// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The line of the blocks' fill that gave way under the layout's metal
//! (`fill_removed_line`): each placement of a block below the layout's top
//! cell whose fill gave up squares to the metal that its placers draw over
//! it, by its way down from the top, with its block's cell and how many
//! squares of each fill layer it gave up, as the layout's fill action
//! counted them (ledare/layout/fill/fill_removed.proto) and the sign-off
//! report carries them (`SignoffReport.removed_fill`;
//! proposals/done/fill_under_parents.md, "What the results say"). A layout that
//! places no block, or whose blocks' fill gave nothing up, has no such
//! line: it is Unlisted, as the gaps held equal are where nothing states
//! them.

use report_rust_proto::ledare::{RemovedFill, SignoffReport};
use signoff_table_rust_proto::ledare::signoff::table::{Family, Item, Line, Place, Rating};

use crate::words::{UNLISTED, and, line, note, single};

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;

/// The line's title.
pub const TITLE: &str = "Fill under the parent's metal";

/// What checked it.
const BY: &str = "The layout's fill action, which leaves out of each placement of a block \
                  the squares of the block's own fill that the PDK's generator keeps from the \
                  metal that the placement's placers draw over it on m1 to m5, counted by \
                  fill layer (`<layout>_fill_removed.binpb`)";

/// "1 square" or "<n> squares".
fn squares(n: u64) -> String {
    if n == 1 {
        "1 square".to_string()
    } else {
        format!("{n} squares")
    }
}

/// A placement's words: its path, its cell and its squares by layer,
/// "X1 (unit), 7 squares on m3 and 2 on m4".
fn placement_words(placement: &RemovedFill) -> String {
    let counts: Vec<String> = placement
        .layers
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let count = if k == 0 {
                squares(l.polygons)
            } else {
                l.polygons.to_string()
            };
            format!("{count} on {}", l.layer)
        })
        .collect();
    format!("{} ({}), {}", placement.path, placement.cell, and(&counts))
}

/// The line of the blocks' fill that gave way under the layout's metal, of
/// `report`'s placements (`removed_fill`): rated OK, as a block's fill gives
/// way under its placers' metal by its rule, each placement listed, an item
/// for each of its fill layers, the count its value; Unlisted where none
/// gave anything up.
pub fn fill_removed_line(report: &SignoffReport) -> Line {
    let keyed = |made: Line| Line {
        family: Family::FILL_REMOVED.into(),
        key: "fill_removed".to_string(),
        ..made
    };
    if report.removed_fill.is_empty() {
        return keyed(single(TITLE, "", note(""), UNLISTED));
    }
    let mut items = Vec::new();
    for placement in &report.removed_fill {
        let places = vec![Place {
            cell: placement.path.clone(),
            ..Place::default()
        }];
        // An item for each fill layer: its placement by its path, the
        // layer its quantity, the count its value, and its detail the
        // count and the block's cell, which the view shows of an item that
        // nothing holds, in place of its value.
        items.extend(placement.layers.iter().map(|l| Item {
            item: placement.path.clone(),
            quantity: l.layer.clone(),
            value: l.polygons as f64,
            unit: "squares".to_string(),
            detail: format!("{} of {}", squares(l.polygons), placement.cell),
            places: places.clone(),
            ..Item::default()
        }));
    }
    let placements: Vec<String> = report.removed_fill.iter().map(placement_words).collect();
    let words = format!(
        "Its blocks' fill gave way to its metal over them, in {}: {}",
        if placements.len() == 1 {
            "1 placement".to_string()
        } else {
            format!("{} placements", placements.len())
        },
        placements.join("; ")
    );
    keyed(Line {
        items,
        ..line(TITLE, BY, vec![note(words)], Rating::OK)
    })
}
