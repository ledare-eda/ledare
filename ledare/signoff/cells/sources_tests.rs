// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the source taps' Python tests gave their Python alone as made-up data,
//! given here as data: a source's side by its gate's axis, where a tap stands
//! of a source's region, and a distance and a turn at the edges of 64 bits,
//! which no drawing reaches.

use super::*;

/// A source's low side by its gate's axis: left of one along y, below one
/// along x; a side of the other axis is the high side's, as the Python read
/// it (the Python test `test_a_source_s_side_by_its_gate_s_axis`).
#[test]
fn a_source_s_side_by_its_gate_s_axis() {
    assert!(low_side(true, Some("left")));
    assert!(!low_side(true, Some("right")));
    assert!(!low_side(true, Some("bottom")));
    assert!(low_side(false, Some("bottom")));
    assert!(!low_side(false, Some("top")));
    assert!(!low_side(false, Some("left")));
    assert!(!low_side(true, None));
}

/// A tap beside a region across its row stands on that side, one beyond
/// its end or at a corner by its centre, of a gate along y and along x.
#[test]
fn a_tap_stands_on_its_side_of_the_row() {
    let region = Rect::new(0, 0, 400, 1000);
    assert_eq!(
        side_of(true, &region, &Rect::new(-500, 200, -100, 800)),
        "left"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(500, 200, 900, 800)),
        "right"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(0, 1500, 400, 1900)),
        "top"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(-500, -900, -100, -500)),
        "bottom"
    );
    let region = Rect::new(0, 0, 1000, 400);
    assert_eq!(
        side_of(false, &region, &Rect::new(200, -500, 800, -100)),
        "bottom"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(200, 500, 800, 900)),
        "top"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(1500, 0, 1900, 400)),
        "right"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(-900, 500, -500, 900)),
        "left"
    );
}

/// Two rectangles at the corners of 64 bits, whose gaps' squares sum past
/// 128 bits: the distance is the square root of the float nearest their
/// sum, as Python's ints sum them and its float rounds them once, 2^129.
#[test]
fn a_distance_past_128_bits_rounds_once() {
    let low = Rect::new(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1);
    let high = Rect::new(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX);
    assert_eq!(low.distance(&high), None);
    assert_eq!(distance(&low, &high), 2f64.powi(129).sqrt());
    let near = Rect::new(10, 0, 20, 5);
    assert_eq!(distance(&Rect::new(0, 0, 4, 1), &near), 6.0);
}

/// A rectangle turned over or a quarter whose edge's negation passes 64
/// bits: refused in the words of Python's `Rect`, of the edge 2^63
/// (OverflowError), commit f70c56c76.
#[test]
fn a_turn_past_64_bits_is_refused() {
    let low = Rect::new(0, i64::MIN, 10, 0);
    let words = "9223372036854775808: an edge past the 64 bits that a Rect holds";
    assert_eq!(
        Turn::Bottom.rect(&low),
        Err(Failure::Edge(words.to_string()))
    );
    let left = Rect::new(i64::MIN, 0, 0, 10);
    assert_eq!(
        Turn::Right.rect(&left.clone()),
        Ok(Rect::new(-10, i64::MIN, 0, 0))
    );
    assert_eq!(
        Turn::Left.rect(&Rect::new(-10, 0, 0, 10)),
        Ok(Rect::new(0, 0, 10, 10))
    );
    assert_eq!(
        Turn::Left.rect(&Rect::new(i64::MIN, 0, 0, 10)),
        Err(Failure::Edge(words.to_string()))
    );
    assert_eq!(Turn::Top.rect(&low), Ok(low));
    assert_eq!(
        Turn::Right.rect(&Rect::new(0, 0, 10, 20)),
        Ok(Rect::new(-20, 0, 0, 10))
    );
}
