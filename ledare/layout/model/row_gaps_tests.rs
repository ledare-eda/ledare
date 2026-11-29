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
