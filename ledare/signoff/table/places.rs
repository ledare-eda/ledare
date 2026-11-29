// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What an item's places take of a report's, as DRC's lines, G13's and the
//! guideline deck's write them (`Place`): a box in nanometres, and a cell
//! that the report names, "" of the top cell.

use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

/// A box of a report's in nanometres, as a place's.
pub(crate) fn box_of(rect: Option<&cell_rust_proto::ledare::Rect>) -> Option<BoxNm> {
    rect.map(|r| BoxNm {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..BoxNm::default()
    })
}

/// What a report names by `cell`, as a place names it: "" where that is
/// the top cell, `top`, else `cell` as it is. Of DRC's antenna violations,
/// which name the top cell or an instance in it, the instance path that
/// holds the gate (`Place.cell`); of G13's findings and a guideline deck's,
/// the cell whose own frame a box is in (`Place.frame`), the top cell's
/// frame being the table's.
pub(crate) fn unless_top(cell: &str, top: &str) -> String {
    if cell == top {
        String::new()
    } else {
        cell.to_string()
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
