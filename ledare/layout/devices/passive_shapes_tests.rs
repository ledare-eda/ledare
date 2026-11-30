// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `strips` and `plates` on gf180mcuD's layers (resistor bodies on
//! "resistor", their heads on "poly", MIM top plates on "capm" over bottom
//! plates on "m4"), each answer what passive_shapes.py's Python gave on the
//! same shapes before its port; passive_shapes_test.py tests the calls from
//! Python, and a scratch differential check held both to each other on
//! random shapes and rules.

use super::*;

const RESISTORS: [(&str, &str); 2] = [("resistor", "poly"), ("resistor", "poly")];
const CAPACITORS: [(&str, &str); 1] = [("capm", "m4")];

fn s<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

/// A body 1 um wide and 5 um long, upright, without a net.
fn body() -> Shape<'static> {
    s("resistor", 0, 0, 1000, 5000, "")
}

fn strip(body: usize, direction: Direction, start: &[usize], end: &[usize]) -> Strip {
    Strip {
        body,
        direction,
        start: start.to_vec(),
        end: end.to_vec(),
    }
}

fn problem(k: usize, words: &str) -> Vec<(usize, String)> {
    vec![(k, words.to_owned())]
}

#[test]
fn heads_that_abut_or_overlap_the_body_make_a_strip() {
    // passive_shapes_test.py's StripsTest.test_heads_that_abut_the_body and
    // StripsTest.test_a_head_that_overlaps_into_the_body.
    let abutting = [
        body(),
        s("poly", 0, -1000, 1000, 0, "b"),
        s("poly", 0, 5000, 1000, 6000, "a"),
    ];
    assert_eq!(
        strips(&abutting, &RESISTORS),
        (vec![strip(0, Direction::Y, &[1], &[2])], vec![])
    );
    let overlapping = [
        body(),
        s("poly", 0, -1000, 1000, 200, "b"),
        s("poly", 0, 4800, 1000, 6000, "a"),
    ];
    assert_eq!(
        strips(&overlapping, &RESISTORS),
        (vec![strip(0, Direction::Y, &[1], &[2])], vec![])
    );
}

#[test]
fn a_strip_across_runs_from_its_left_head() {
    let shapes = [
        s("resistor", 0, 0, 5000, 1000, ""),
        s("poly", 5000, 0, 6000, 1000, "b"),
        s("poly", -1000, 0, 0, 1000, "a"),
    ];
    assert_eq!(
        strips(&shapes, &RESISTORS),
        (vec![strip(0, Direction::X, &[2], &[1])], vec![])
    );
}

#[test]
fn several_heads_of_one_net_on_an_end_are_its_head() {
    // passive_shapes_test.py's StripsTest.test_several_heads_of_one_net_on_an_end.
    let mut shapes = vec![
        body(),
        s("poly", 0, -1000, 500, 0, "b"),
        s("poly", 500, -1000, 1000, 0, "b"),
        s("poly", 0, 5000, 1000, 6000, "a"),
    ];
    assert_eq!(
        strips(&shapes, &RESISTORS),
        (vec![strip(0, Direction::Y, &[1, 2], &[3])], vec![])
    );
    shapes[2] = s("poly", 500, -1000, 1000, 0, "c");
    assert_eq!(
        strips(&shapes, &RESISTORS),
        (vec![], problem(0, "heads of b and c on its lower end"))
    );
    let upper = [
        body(),
        s("poly", 0, -1000, 1000, 0, "b"),
        s("poly", 0, 5000, 500, 6000, "z"),
        s("poly", 500, 5000, 1000, 6000, "a"),
    ];
    assert_eq!(
        strips(&upper, &RESISTORS),
        (vec![], problem(0, "heads of a and z on its upper end"))
    );
}

#[test]
fn heads_not_on_two_opposite_ends_make_no_strip() {
    // passive_shapes_test.py's StripsTest.test_heads_not_on_two_opposite_ends.
    let one = [body(), s("poly", 0, 5000, 1000, 6000, "a")];
    assert_eq!(
        strips(&one, &RESISTORS),
        (
            vec![],
            problem(0, "heads on upper end, not on two opposite ends")
        )
    );
    let three = [
        body(),
        s("poly", 0, -1000, 1000, 0, "b"),
        s("poly", 0, 5000, 1000, 6000, "a"),
        s("poly", 1000, 2000, 2000, 3000, "a"),
    ];
    assert_eq!(
        strips(&three, &RESISTORS),
        (
            vec![],
            problem(
                0,
                "heads on right, lower end and upper end, not on two opposite ends"
            )
        )
    );
    let four = [
        body(),
        s("poly", 0, -1000, 1000, 0, "b"),
        s("poly", 0, 5000, 1000, 6000, "a"),
        s("poly", 1000, 2000, 2000, 3000, "a"),
        s("poly", -1000, 2000, 0, 3000, "a"),
    ];
    assert_eq!(
        strips(&four, &RESISTORS),
        (
            vec![],
            problem(
                0,
                "heads on left, right, lower end and upper end, not on two opposite ends"
            )
        )
    );
}

#[test]
fn a_corner_a_head_without_a_net_and_a_body_with_one_are_passed_over() {
    let shapes = [
        body(),
        s("poly", 1000, 5000, 2000, 6000, "b"),
        s("poly", 0, -1000, 1000, 0, ""),
        s("resistor", 0, 0, 1000, 5000, "n"),
    ];
    assert_eq!(
        strips(&shapes, &RESISTORS),
        (
            vec![],
            problem(0, "heads on no side, not on two opposite ends")
        )
    );
    assert_eq!(
        strips(&[body()], &RESISTORS),
        (
            vec![],
            problem(0, "heads on no side, not on two opposite ends")
        )
    );
}

#[test]
fn a_top_plate_over_bottom_plates_of_one_net_is_a_plate() {
    let mut shapes = vec![
        s("capm", 0, 0, 5000, 5000, "a"),
        s("m4", -600, -600, 2500, 5600, "b"),
        s("m4", 2500, -600, 5600, 5600, "b"),
    ];
    assert_eq!(
        plates(&shapes, &CAPACITORS),
        (
            vec![Plate {
                top: 0,
                bottoms: vec![1, 2]
            }],
            vec![]
        )
    );
    shapes[2] = s("m4", 2500, -600, 5600, 5600, "c");
    assert_eq!(
        plates(&shapes, &CAPACITORS),
        (
            vec![],
            problem(0, "over b and c m4 of a net, its bottom plate, not one")
        )
    );
}

#[test]
fn a_top_plate_over_no_bottom_plate_is_none() {
    // A plate without a net is passed over; one beside its bottom plate,
    // touching, is over none, as is one over metal of no net.
    let none = [s("capm", 0, 0, 5000, 5000, "a"), s("capm", 0, 0, 1, 1, "")];
    assert_eq!(
        plates(&none, &CAPACITORS),
        (
            vec![],
            problem(0, "over no m4 of a net, its bottom plate, not one")
        )
    );
    let beside = [
        s("capm", 0, 0, 5000, 5000, "a"),
        s("m4", 5000, 0, 6000, 5000, "b"),
        s("m4", -600, -600, 5600, 5600, ""),
    ];
    assert_eq!(
        plates(&beside, &CAPACITORS),
        (
            vec![],
            problem(0, "over no m4 of a net, its bottom plate, not one")
        )
    );
}

#[test]
fn a_head_on_the_lower_end_alone_makes_no_strip() {
    // passive_shapes_test.py's
    // BoundaryTest.test_they_take_exactly_the_types_that_they_state's
    // answer, ported (F-1b): a body with a head on its lower end alone is
    // no strip; its refusals of Python types were the binding's.
    let shapes = [body(), s("poly", 0, -1000, 1000, 0, "b")];
    assert_eq!(
        strips(&shapes, &RESISTORS),
        (
            vec![],
            problem(0, "heads on lower end, not on two opposite ends")
        )
    );
}
