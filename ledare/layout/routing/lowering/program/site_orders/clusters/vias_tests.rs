// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the bounds of a layer's vias over an orbit's alternatives.

use super::*;

#[test]
fn hull_and_intersect_boxed_and_anchor_rel_combine_orbit_bounds() {
    let a: Boxed = [
        (Some(100), Some(200)),
        (Some(0), None),
        (Some(300), Some(400)),
        (None, Some(500)),
    ];
    let b: Boxed = [
        (Some(150), Some(250)),
        (Some(50), Some(80)),
        (Some(280), Some(350)),
        (Some(10), Some(600)),
    ];
    assert_eq!(
        hull_boxed(&a, &b),
        [
            (Some(100), Some(250)),
            (Some(0), None),
            (Some(280), Some(400)),
            (None, Some(600)),
        ]
    );
    assert_eq!(
        intersect_boxed(&a, &b),
        [
            (Some(150), Some(200)),
            (Some(50), Some(80)),
            (Some(300), Some(350)),
            (Some(10), Some(500)),
        ]
    );

    let ra = vec![(0, Some(10), Some(50)), (1, Some(0), None)];
    let rb = vec![(0, Some(20), Some(40)), (2, Some(-5), Some(5))];
    assert_eq!(hull_anchor_rel(&ra, &rb), vec![(0, Some(10), Some(50))]);
    let mut dst = vec![(0, Some(10), Some(60))];
    intersect_anchor_rel(&mut dst, &[(0, Some(15), Some(55)), (2, Some(-5), Some(5))]);
    assert_eq!(dst, vec![(0, Some(15), Some(55)), (2, Some(-5), Some(5))]);
}
