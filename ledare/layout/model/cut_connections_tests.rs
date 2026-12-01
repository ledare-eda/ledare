// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The connections that cuts make, and the pieces of a layer's shapes, as
//! cut_connections.py found them: redundant_cuts_test.py's connections, by
//! sky130A's via1, read here from the connections themselves; and what its
//! callers' tests don't reach, the index's squares at negative coordinates,
//! the pieces' joins, and the conductors below in their order.

use super::*;

// sky130A's via1: its size and space, and the enclosure of it by m1 and by
// m2, the same on its sides and on its ends (redundant_cuts_test.py).
const SIZE: i64 = 150;
const SPACE: i64 = 170;
const SIDES: i64 = 55;
const ENDS: i64 = 85;
const HEIGHT: i64 = SIZE + 2 * SIDES;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// The cut of via1 at `x` across a pad.
fn cut_at(x: i64) -> Rect {
    rect(x, SIDES, x + SIZE, SIDES + SIZE)
}

/// The connections of `cuts` between m1's `lows` and m2's `highs`, each by
/// its cuts.
fn by_cuts(cuts: &[Rect], lows: &[(Rect, &str)], highs: &[(Rect, &str)]) -> Vec<Vec<usize>> {
    connections(cuts, &[("m1", lows)], highs)
        .into_iter()
        .map(|(layer, members)| {
            assert_eq!(layer, "m1");
            members
        })
        .collect()
}

/// m1 and m2 over each other, `length` long and a via1 and its ends'
/// enclosures tall, of net a, with `cuts` via1s from its left end, `gap`
/// apart (redundant_cuts_test.py's `_pad`).
fn pad(length: i64, cuts: i64, gap: i64) -> Vec<Vec<usize>> {
    let metal = [(rect(0, 0, length, HEIGHT), "a")];
    let cuts: Vec<Rect> = (0..cuts).map(|i| cut_at(ENDS + i * (SIZE + gap))).collect();
    by_cuts(&cuts, &metal, &metal)
}

#[test]
fn one_cut_is_a_connection_whether_or_not_two_fit() {
    // A pad long enough for two cuts and one a grid step too short for
    // them each have a single cut.
    let enough = 2 * ENDS + 2 * SIZE + SPACE;
    assert_eq!(pad(enough, 1, SPACE), [vec![0]]);
    assert_eq!(pad(enough - 5, 1, SPACE), [vec![0]]);
}

#[test]
fn a_pad_with_two_cuts_is_one_connection_by_two() {
    assert_eq!(pad(10_000, 2, SPACE), [vec![0, 1]]);
}

#[test]
fn a_piece_of_touching_shapes_is_one_conductor() {
    // Two m2 shapes that touch are one piece, and two via1s between it and
    // one m1 one connection.
    let length = 4000;
    let lows = [(rect(0, 0, length, HEIGHT), "a")];
    let highs = [
        (rect(0, 0, length / 2, HEIGHT), "a"),
        (rect(length / 2, 0, length, HEIGHT), "a"),
    ];
    let cuts = [cut_at(ENDS), cut_at(length - ENDS - SIZE)];
    assert_eq!(by_cuts(&cuts, &lows, &highs), [vec![0, 1]]);
}

#[test]
fn a_cut_that_lands_on_nothing_is_no_connection() {
    let lows = [(rect(0, 0, 2000, 300), "a")];
    assert_eq!(
        by_cuts(&[cut_at(ENDS)], &lows, &[]),
        Vec::<Vec<usize>>::new()
    );
    assert_eq!(
        by_cuts(&[cut_at(ENDS)], &[], &lows),
        Vec::<Vec<usize>>::new()
    );
    assert!(connections(&[], &[("m1", &lows[..])], &lows).is_empty());
}

#[test]
fn shapes_of_two_nets_that_touch_are_two_pieces() {
    // Two pads of two nets that touch, each m1 under m2 with one via1, are
    // two connections, not one by two cuts, in the order of their cuts.
    let length = 2 * ENDS + 2 * SIZE + SPACE;
    let metal = [
        (rect(0, 0, length, HEIGHT), "a"),
        (rect(length, 0, 2 * length, HEIGHT), "b"),
    ];
    let cuts = [cut_at(ENDS), cut_at(length + ENDS)];
    assert_eq!(by_cuts(&cuts, &metal, &metal), [vec![0], vec![1]]);
}

#[test]
fn a_cut_lands_on_the_first_conductor_below_that_holds_it() {
    // A contact on tap and poly, in that order after diffusion, lands on
    // the tap; another on the same tap and m1 piece joins its connection;
    // one on diffusion makes another; one under no m1 none; the
    // connections in the order of their first cuts.
    let highs = [
        (rect(0, 0, 1000, 1000), "a"),
        (rect(2000, 0, 3000, 1000), "b"),
    ];
    let diff = [(rect(2000, 0, 3000, 1000), "b")];
    let tap = [(rect(0, 0, 1000, 1000), "a")];
    let poly = [(rect(0, 0, 500, 500), "a")];
    let lows: [(&str, &[(Rect, &str)]); 3] = [("diff", &diff), ("tap", &tap), ("poly", &poly)];
    let cuts = [
        rect(100, 100, 250, 250),
        rect(2100, 100, 2250, 250),
        rect(600, 600, 750, 750),
        rect(5000, 0, 5150, 150),
        rect(925, 100, 1075, 250),
    ];
    assert_eq!(
        connections(&cuts, &lows, &highs),
        [("tap", vec![0, 2, 4]), ("diff", vec![1])]
    );
    // With poly first, the first contact lands on it.
    let lows: [(&str, &[(Rect, &str)]); 3] = [("poly", &poly), ("diff", &diff), ("tap", &tap)];
    assert_eq!(
        connections(&cuts, &lows, &highs),
        [("poly", vec![0]), ("diff", vec![1]), ("tap", vec![2, 4])]
    );
}

#[test]
fn a_cut_over_two_pieces_takes_the_first_shapes() {
    // A cut across two m2 shapes of two nets, which touch, lands on the
    // piece of the first by index.
    let highs = [(rect(0, 0, 100, 100), "b"), (rect(100, 0, 200, 100), "a")];
    let lows = [(rect(0, 0, 200, 100), "a")];
    let cuts = [rect(50, 0, 150, 100), rect(150, 0, 190, 100)];
    assert_eq!(by_cuts(&cuts, &lows, &highs), [vec![0], vec![1]]);
    let swapped = [highs[1], highs[0]];
    assert_eq!(by_cuts(&cuts, &lows, &swapped), [vec![0, 1]]);
}

#[test]
fn pieces_join_one_nets_shapes_that_touch() {
    // Shapes of one net that share an edge or area join, transitively, but
    // not at a corner alone; a shape of no net is a piece of its own, and
    // so is one of a net of no other; each piece by its first.
    let shapes = [
        (rect(0, 0, 10, 10), "a"),
        (rect(10, 0, 20, 10), "a"),
        (rect(20, 10, 30, 20), "a"),
        (rect(25, 15, 40, 40), "a"),
        (rect(0, 0, 10, 10), ""),
        (rect(5, 5, 15, 15), "b"),
        (rect(30, 0, 35, 5), ""),
        (rect(-30, -30, -20, -20), "a"),
        (rect(-20, -25, 0, 5), "a"),
    ];
    let rects: Vec<Rect> = shapes.iter().map(|&(r, _)| r).collect();
    let nets: Vec<&str> = shapes.iter().map(|&(_, n)| n).collect();
    assert_eq!(pieces(&rects, &nets), [0, 0, 2, 2, 4, 5, 6, 0, 0]);
    assert_eq!(pieces(&[], &[]), Vec::<usize>::new());
}

#[test]
fn the_index_finds_rectangles_by_their_squares_at_every_sign() {
    // Its squares are 2 um, numbered by Python's floor division, so that a
    // rectangle just left of and below 0 is in squares -1, which a query
    // across 0 reads; each found once, in order; one that shares a square
    // but not the query's place is near too.
    let rects = [
        rect(0, 0, 10, 10),
        rect(1990, 0, 2010, 10),
        rect(-10, -10, -5, -5),
        rect(5000, 5000, 5001, 5001),
        rect(-4001, 0, -3999, 1),
    ];
    let index = Index::new(&rects);
    assert_eq!(index.rects(), rects);
    for (query, near) in [
        (rect(0, 0, 1, 1), vec![0, 1]),
        (rect(-3, -3, -1, -1), vec![2]),
        (rect(-1, -1, 1, 1), vec![0, 1, 2]),
        (rect(2000, 0, 2001, 1), vec![1]),
        (rect(-2001, 0, -2000, 1), vec![4]),
        (rect(-6000, 4000, -5000, 5000), vec![]),
        (rect(-10, -10, 6000, 6000), vec![0, 1, 2, 3]),
    ] {
        assert_eq!(index.near(&query), near, "{query:?}");
    }
    assert_eq!(Index::new(&[]).near(&rect(0, 0, 1, 1)), Vec::<usize>::new());
}

#[test]
#[should_panic(expected = "a net for each rectangle")]
fn pieces_need_a_net_for_each_rectangle() {
    pieces(&[rect(0, 0, 1, 1)], &[]);
}

#[test]
fn near_sorts_each_rectangle_once_however_many_squares_it_shares() {
    // 350 coincident rectangles 500 um long, each in 251 squares of the
    // grid with the query's: each index sorted once, 350, where an ordered
    // set took each of the 87,850 hits (commit 917a0628a).
    let rects = vec![Rect::new(0, 0, 500_000, 100); 350];
    let index = Index::new(&rects);
    SORTED.with(|sorted| sorted.set(0));
    let found = index.near(&rects[0]);
    assert_eq!(found, (0..350).collect::<Vec<_>>());
    assert_eq!(SORTED.with(std::cell::Cell::get), 350);
}
