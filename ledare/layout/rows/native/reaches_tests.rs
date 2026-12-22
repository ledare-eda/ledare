// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A reach's words and rows where two tap rows hold a row alike (their hold
//! is taps_tests.rs's), and the integer square root that a step's space
//! reads.

use super::*;
use crate::native::fixtures::tech;

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower_whatever_its_name() {
    // The lower tap row, "z", which names would order after the upper,
    // "a", holds the row: its reach is from "z".
    let hold = Hold {
        row: 1,
        lower: 0,
        upper: 1,
        slack: 1234,
        taps: vec![0],
        limit: 6000,
    };
    let names: Vec<String> = ["z", "row", "a"].iter().map(|n| n.to_string()).collect();
    let found = reaches_of(&tech("sky130A"), &[hold], &[0, 2000, 4000], &names);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].lower.as_str(), found[0].upper.as_str()),
        ("z", "row")
    );
    assert_eq!(found[0].most, 2000 + 1234);
    assert_eq!(
        found[0].reason,
        "row row within sky130A's latch-up distance, 6 um, of tap row z: z and row at most \
         1.234 um further apart than at their least"
    );
}

#[test]
fn a_ceiling_square_root_is_exact() {
    for square in [0, 1, 2, 3, 4, 5, 15, 16, 17, 99, 100, 101] {
        let root = ceil_sqrt(square);
        assert!(root * root >= square && (root == 0 || (root - 1) * (root - 1) < square));
    }
    let big = i128::from(i64::MAX) * i128::from(i64::MAX);
    assert_eq!(ceil_sqrt(big), i128::from(i64::MAX));
    assert_eq!(ceil_sqrt(big + 1), i128::from(i64::MAX) + 1);
}
