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

#[test]
fn a_pin_at_its_edge_stands_where_the_parameters_state() {
    let edges = [("a", "top"), ("c", "left"), ("d", "right"), ("e", "bottom")];
    // e's pin doesn't reach the bottom, and q has no edge: neither is read.
    let positions = [("a", 250), ("c", 5500), ("d", 700), ("e", 3), ("q", 1)];
    assert_eq!(misplaced(&pins(), &BOX, &edges, &positions), Ok(vec![]));
    assert_eq!(
        misplaced(&pins(), &BOX, &edges, &[("d", 801), ("a", 251)]),
        Ok(vec![
            "port a's pins at the cell's top edge are centred at x = 0.25 um, but the \
             parameters state x = 0.251 um (Layout.pins_at)"
                .to_owned(),
            "port d's pins at the cell's right edge are centred at y = 0.7 um, but the \
             parameters state y = 0.801 um (Layout.pins_at)"
                .to_owned(),
        ])
    );
}

#[test]
fn an_edge_of_no_side_is_an_error_where_a_pin_of_its_port_is_read() {
    assert_eq!(
        misplaced(&pins(), &BOX, &[("a", "up")], &[("a", 1)]),
        Err(UnknownEdge("up".to_owned()))
    );
    assert_eq!(
        misplaced(&pins(), &BOX, &[("zz", "up")], &[("zz", 1)]),
        Ok(vec![])
    );
}

#[test]
fn a_centre_past_64_bits_is_written_as_pythons_division() {
    let wide = r(0, 0, i64::MAX, 1);
    assert_eq!(
        misplaced(
            &[("h", r(i64::MAX - 2, 0, i64::MAX, 1))],
            &wide,
            &[("h", "right")],
            &[("h", 5)],
        ),
        Ok(vec![
            "port h's pins at the cell's right edge are centred at y = 0.0005 um, but the \
             parameters state y = 0.005 um (Layout.pins_at)"
                .to_owned()
        ])
    );
    assert_eq!(
        misplaced(
            &[("h", r(1 << 62, 0, i64::MAX, 1))],
            &wide,
            &[("h", "top")],
            &[("h", 5)],
        ),
        Ok(vec![
            "port h's pins at the cell's top edge are centred at x = 6.91753e+15 um, but the \
             parameters state x = 0.005 um (Layout.pins_at)"
                .to_owned()
        ])
    );
}

#[test]
fn any_pin_at_the_edge_may_stand_where_stated_and_a_refusal_names_each_centre() {
    // Both reach the right edge; only the second is centred where the
    // parameters state, which keeps the rule.
    let pins = [
        ("d", r(9900, 2500, 10000, 3800)),
        ("d", r(9950, 100, 10000, 1300)),
    ];
    let edges = [("d", "right")];
    assert_eq!(misplaced(&pins, &BOX, &edges, &[("d", 700)]), Ok(vec![]));
    // Neither: both centres, in the pins' order.
    assert_eq!(
        misplaced(&pins, &BOX, &edges, &[("d", 801)]),
        Ok(vec![
            "port d's pins at the cell's right edge are centred at y = 3.15, 0.7 um, but the \
             parameters state y = 0.801 um (Layout.pins_at)"
                .to_owned()
        ])
    );
}
