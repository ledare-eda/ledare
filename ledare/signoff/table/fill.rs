// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off table's fill lines:
//! - `fill_removed_line` ("Fill under the parent's metal"): each placement of a
//!   block below the layout's top cell whose fill gave up squares to the metal
//!   that its placers draw over it, by its way down from the top, with its
//!   block's cell and how many squares of each fill layer it gave up, as the
//!   layout's fill action counted them (ledare/layout/fill/fill_removed.proto)
//!   and the sign-off report carries them (`SignoffReport.removed_fill`;
//!   proposals/done/fill_under_parents.md, "What the results say"). Unlisted
//!   where no placement gave anything up.
//! - `fill_mirrored_line` ("Fill mirrored across the middle"): where the top
//!   cell's own fill was mirrored across its drawn box's middle row as well as
//!   across its axis (`Cell.top_to_bottom`), how many fill squares the top
//!   cell's own fill holds (excluding placed children's fill) against how many
//!   it would hold mirrored across the axis alone, by fill layer
//!   (ledare/layout/fill/fill_mirrored.proto, `SignoffReport.mirrored_fill`).
//!   Rated `Note` (ungraded observation, left out of the heading's pass tally);
//!   Unlisted where the top cell's fill wasn't mirrored across the middle.

use report_rust_proto::ledare::{MirroredFillLayer, RemovedFill, SignoffReport};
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

/// The title of the mirrored-across-middle fill line.
pub const MIRRORED_TITLE: &str = "Fill mirrored across the middle";

/// What checked the mirrored-across-middle fill line.
const MIRRORED_BY: &str = "The layout's mirrored-fill count action, which counts the top cell's \
                           own fill polygons (excluding placed children's fill) when mirrored \
                           across its drawn box's middle row as well as across its axis \
                           (`Cell.top_to_bottom`) against mirroring across the axis alone, by \
                           fill layer (`<layout>_fill_mirrored.binpb`)";

/// One layer's mirrored-fill words: "44 on m4 (against 46)".
fn mirrored_layer_words(layer: &MirroredFillLayer) -> String {
    format!(
        "{} on {} (against {})",
        layer.across_middle, layer.layer, layer.across_axis
    )
}

/// The line of a layout whose top cell's own fill was mirrored across its
/// drawn box's middle row as well as across its axis
/// (`SignoffReport.mirrored_fill`): rated `Note` (an ungraded observation left
/// out of the heading's pass/fail tally — the count judges no rule and must
/// not look like a pass), listing the top cell's own total and each fill layer
/// where either run placed squares; Unlisted where the top cell's fill wasn't
/// mirrored across the middle.
pub fn fill_mirrored_line(report: &SignoffReport) -> Line {
    let keyed = |made: Line| Line {
        family: Family::FILL_MIRRORED.into(),
        key: "fill_mirrored".to_string(),
        ..made
    };
    let Some(mirrored) = report.mirrored_fill.first() else {
        return keyed(single(MIRRORED_TITLE, "", note(""), UNLISTED));
    };
    let total_middle: u64 = mirrored.layers.iter().map(|l| l.across_middle).sum();
    if !mirrored.comparison_error.is_empty() {
        let items: Vec<Item> = mirrored
            .layers
            .iter()
            .map(|l| Item {
                item: l.layer.clone(),
                quantity: "squares".to_string(),
                value: l.across_middle as f64,
                unit: "squares".to_string(),
                detail: format!(
                    "{} of the top cell's own fill across the middle (the count across the axis \
                     alone couldn't be made)",
                    squares(l.across_middle)
                ),
                ..Item::default()
            })
            .collect();
        let words = format!(
            "the top cell's own fill mirrored across the middle: {}; the count with the fill \
             mirrored across its axis alone couldn't be made: {}",
            squares(total_middle),
            mirrored.comparison_error
        );
        return keyed(Line {
            items,
            ..line(MIRRORED_TITLE, MIRRORED_BY, vec![note(words)], Rating::NOTE)
        });
    }
    let total_axis: u64 = mirrored.layers.iter().map(|l| l.across_axis).sum();
    let items: Vec<Item> = mirrored
        .layers
        .iter()
        .map(|l| Item {
            item: l.layer.clone(),
            quantity: "squares".to_string(),
            value: l.across_middle as f64,
            unit: "squares".to_string(),
            detail: format!(
                "{} of the top cell's own fill across the middle, against {} across the axis alone",
                squares(l.across_middle),
                l.across_axis
            ),
            ..Item::default()
        })
        .collect();
    let words = if mirrored.layers.is_empty() {
        format!(
            "{} of the top cell's own fill mirrored across the middle, against {} across the axis \
             alone",
            squares(0),
            0
        )
    } else {
        let counts: Vec<String> = mirrored.layers.iter().map(mirrored_layer_words).collect();
        format!(
            "{} of the top cell's own fill mirrored across the middle, against {} across the axis \
             alone: {}",
            squares(total_middle),
            total_axis,
            and(&counts)
        )
    };
    keyed(Line {
        items,
        ..line(MIRRORED_TITLE, MIRRORED_BY, vec![note(words)], Rating::NOTE)
    })
}
