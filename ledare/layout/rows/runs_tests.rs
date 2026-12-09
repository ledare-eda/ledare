// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn bounds_between_neighbours_are_their_gaps_and_the_rest_beyond() {
    let bound = |lower, upper, least| Bound {
        lower,
        upper,
        least,
    };
    let (neighbours, beyond) = split(
        vec![
            (bound(0, 1, 300), "a".into()),
            (bound(0, 1, 400), "b".into()),
            (bound(0, 2, 450), "c".into()),
            (bound(0, 2, 420), "d".into()),
            (bound(1, 3, 100), "e".into()),
        ],
        3,
    );
    assert_eq!(neighbours, vec![Some(400), None, None]);
    assert_eq!(
        beyond,
        vec![
            (bound(0, 2, 450), "c".into()),
            (bound(1, 3, 100), "e".into())
        ]
    );
}
