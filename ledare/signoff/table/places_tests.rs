// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use cell_rust_proto::ledare::Rect;

use super::*;

/// A report's box in nanometres as a place's, none of none.
#[test]
fn a_box_of_a_report_s() {
    let rect = Rect {
        x0: -10,
        y0: 20,
        x1: 30,
        y1: 40,
        ..Rect::default()
    };
    let found = box_of(Some(&rect)).unwrap();
    assert_eq!((found.x0, found.y0, found.x1, found.y1), (-10, 20, 30, 40));
    assert_eq!(box_of(None), None);
}

/// A cell that a report names, "" of the top cell.
#[test]
fn a_cell_named_unless_it_is_the_top() {
    assert_eq!(unless_top("ota", "ota"), "");
    assert_eq!(unless_top("X1/X3", "ota"), "X1/X3");
    assert_eq!(unless_top("pair", "ota"), "pair");
    assert_eq!(unless_top("", ""), "");
}
