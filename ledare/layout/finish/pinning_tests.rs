// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of pins on a cell 10 um by 20 um, each answer the words that
//! pinning.py gave on the same pins before its port; pinning_test.py tests
//! them through `finish` on drawn cells.

use super::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

const BOX: Rect = Rect {
    x0: 0,
    y0: 0,
    x1: 10000,
    y1: 20000,
};

fn pins() -> Vec<(&'static str, Rect)> {
    vec![
        ("a", r(0, 19000, 500, 20000)),
        ("b", r(0, 0, 500, 19500)),
        ("c", r(-3, 5000, 700, 6000)),
        ("d", r(9900, 100, 10000, 1300)),
        ("d", r(9800, 300, 9950, 1500)),
        ("e", r(1, 1, 2, 2)),
    ]
}

#[test]
fn a_port_short_of_its_edge_is_reported_by_its_name() {
    let edges = [
        ("z", "top"),
        ("e", "bottom"),
        ("d", "right"),
        ("c", "left"),
        ("b", "top"),
        ("a", "top"),
        ("b2", "top"),
    ];
    assert_eq!(
        unreached(&pins(), &BOX, &edges),
        [
            "port b's pins don't reach the cell's top edge, at y = 20 um, where the schematic \
             says that a parent joins it: they reach y = 19.5 um at most",
            "port e's pins don't reach the cell's bottom edge, at y = 0 um, where the schematic \
             says that a parent joins it: they reach y = 0.001 um at least",
        ]
    );
}

#[test]
fn a_port_short_of_its_left_or_right_edge_is_reported_by_its_name() {
    let pins = [
        ("a", r(500, 1000, 10000, 1300)),
        ("y", r(0, 3000, 9000, 3300)),
        ("y", r(2000, 5000, 8500, 5300)),
    ];
    assert_eq!(
        unreached(&pins, &BOX, &[("a", "left"), ("y", "right")]),
        [
            "port a's pins don't reach the cell's left edge, at x = 0 um, where the schematic \
             says that a parent joins it: they reach x = 0.5 um at least",
            "port y's pins don't reach the cell's right edge, at x = 10 um, where the schematic \
             says that a parent joins it: they reach x = 9 um at most",
        ]
    );
    // Each reaches the other side.
    assert!(unreached(&pins, &BOX, &[("a", "right"), ("y", "left")]).is_empty());
}

#[test]
fn an_edge_of_no_side_is_taken_for_the_left() {
    assert_eq!(
        unreached(&[("w", r(5, 5, 6, 6))], &BOX, &[("w", "middle")]),
        [
            "port w's pins don't reach the cell's middle edge, at x = 0 um, where the schematic \
          says that a parent joins it: they reach x = 0.005 um at least"
        ]
    );
}
