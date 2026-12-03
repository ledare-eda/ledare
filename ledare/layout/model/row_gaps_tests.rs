// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `adjacent`'s answers where its rows hold what no placement gives, which
//! the Python tests, through placed.py, don't reach.

use super::*;

#[test]
fn adjacent_rows_are_two_neighbours_of_one_frame() {
    let none: [&str; 0] = [];
    assert_eq!(adjacent(&none), vec![]);
    assert_eq!(adjacent(&[""]), vec![]);
    assert_eq!(adjacent(&["", "", ""]), vec![(0, 1), (1, 2)]);
    assert_eq!(
        adjacent(&["a", "a", "b", "b", "b", "a"]),
        vec![(0, 1), (2, 3), (3, 4)]
    );
}

/// Three rows, `c1` over `tie` over `c2`, each offset at its envelope's
/// bottom less 100 nm: `c1` 1 um tall at 2,500 nm, `tie` 0.3 um at 1,100 nm,
/// `c2` 1 um at 0.
fn three() -> Vec<Row<'static>> {
    let row = |name: &'static str, y0: i64, height: i64| Row {
        name,
        offset: y0 - 100,
        bottom: y0,
        top: y0 + height,
    };
    vec![
        row("c1", 2500, 1000),
        row("tie", 1100, 300),
        row("c2", 0, 1000),
    ]
}

#[test]
fn a_bound_bounds_the_gaps_between_its_rows() {
    let rows = three();
    let adjacent = adjacent(&["", "", ""]);
    assert_eq!(bounded(&rows, &adjacent, &[("c1", "c2")]), [true, true]);
    assert_eq!(bounded(&rows, &adjacent, &[("c1", "tie")]), [true, false]);
    assert_eq!(bounded(&rows, &adjacent, &[("c1", "gone")]), [false, false]);
    assert_eq!(bounded(&rows, &adjacent, &[]), [false, false]);
}

#[test]
fn a_free_gap_of_a_bound_is_floored_at_its_least_and_its_stated_length() {
    let rows = three();
    let (c1, tie) = (&rows[0], &rows[1]);
    // As placed, 1,400 nm between the offsets, the envelopes 1,100 apart.
    assert_eq!(
        floor(c1, tie, Some(Stated::AtLeast(0)), Some(300), false),
        1400
    );
    assert_eq!(floor(c1, tie, Some(Stated::Pinned), Some(300), true), 1400);
    assert_eq!(floor(c1, tie, Some(Stated::AtLeast(0)), None, true), 1400);
    // Free in a bound's span: the least, or the stated length between the
    // envelopes as a distance between the offsets: the tie's top stands
    // 400 nm above its offset, c1's bottom 100 nm above its.
    assert_eq!(
        floor(c1, tie, Some(Stated::AtLeast(0)), Some(250), true),
        300
    );
    assert_eq!(
        floor(c1, tie, Some(Stated::AtLeast(0)), Some(500), true),
        500
    );
    assert_eq!(
        floor(c1, tie, Some(Stated::AtLeast(400)), Some(500), true),
        700
    );
    // Back to the width between the envelopes.
    assert_eq!(width_at(c1, tie, 1400), 1100);
    assert_eq!(width_at(c1, tie, 700), 400);
}
