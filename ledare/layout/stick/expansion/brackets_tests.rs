// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a column in brackets stands against the stops written before and
//! after its brackets ([`super::brackets::stand`]), each stop by its index
//! and its x.

use super::brackets::{Stand, Written, stand};

/// Stops of indices from `first`, one at each of `xs`.
fn at(first: usize, xs: &[i64]) -> Vec<Written> {
    (xs.iter().enumerate())
        .map(|(n, &x)| Written {
            index: first + n,
            stop: first + n,
            x,
        })
        .collect()
}

#[test]
fn among_every_member_with_nothing_outside() {
    assert_eq!(
        stand(&at(0, &[30, 10, 20]), &[], &[]),
        Some(Stand::Among(1, 0))
    );
}

#[test]
fn no_members_stand_nowhere() {
    assert_eq!(stand(&[], &at(0, &[10]), &[]), None);
}

#[test]
fn among_the_members_right_of_what_is_written_before() {
    // Members at 10 and 30, a stop written before them at 20: the column
    // stands on the one at 30 alone.
    assert_eq!(
        stand(&at(0, &[10, 30]), &at(5, &[20]), &[]),
        Some(Stand::Among(1, 1))
    );
}

#[test]
fn among_the_members_left_to_right_what_is_written_after() {
    // Members at 10, 30 and 50, a stop written after them at 40.
    assert_eq!(
        stand(&at(0, &[10, 30, 50]), &[], &at(5, &[40])),
        Some(Stand::Among(0, 1))
    );
}

#[test]
fn a_member_at_a_stop_written_before_is_not_right_of_it() {
    assert_eq!(
        stand(&at(0, &[20]), &at(5, &[20]), &[]),
        Some(Stand::Before {
            member: 0,
            before: 5
        })
    );
}

#[test]
fn every_member_left_to_right_what_is_written_before() {
    assert_eq!(
        stand(&at(0, &[10, 20]), &at(5, &[15, 30]), &[]),
        Some(Stand::Before {
            member: 1,
            before: 6
        })
    );
}

#[test]
fn every_member_right_of_what_is_written_after() {
    assert_eq!(
        stand(&at(0, &[30, 20]), &[], &at(5, &[25, 10])),
        Some(Stand::After {
            after: 6,
            member: 1
        })
    );
}

#[test]
fn what_is_written_after_stands_left_to_right_what_is_written_before() {
    assert_eq!(
        stand(&at(0, &[20]), &at(5, &[30]), &at(7, &[10])),
        Some(Stand::Crossed {
            after: 7,
            before: 5
        })
    );
}

#[test]
fn members_on_both_sides_and_none_between() {
    // Members at 10 and 50, stops written before at 20 and after at 40.
    assert_eq!(
        stand(&at(0, &[10, 50]), &at(5, &[20]), &at(7, &[40])),
        Some(Stand::Straddled {
            before: 5,
            after: 7
        })
    );
}

#[test]
fn a_member_stop_that_a_join_after_the_brackets_shares_is_not_left_to_right_it() {
    // One via, kept by the member at 10, that a join written after the
    // brackets shares: its occurrence stands at the same stop.
    let shared = Written {
        index: 1,
        stop: 0,
        x: 10,
    };
    assert_eq!(
        stand(&at(0, &[10]), &[], &[shared]),
        Some(Stand::After {
            after: 1,
            member: 0
        })
    );
}

#[test]
fn a_stop_in_the_brackets_and_written_after_them_lands_on_the_others() {
    // Members at 10 and 30, the one at 30 also written after the brackets,
    // as a contact on the axis is in both halves.
    let again = Written {
        index: 5,
        stop: 1,
        x: 30,
    };
    assert_eq!(
        stand(&at(0, &[10, 30]), &[], &[again]),
        Some(Stand::Among(0, 0))
    );
}
