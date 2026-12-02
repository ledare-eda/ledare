// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of region_rects.rs: a polygon's rectangles within a box, a union as
// its runs carried up while they stay the same, and its parts.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// How many of `rects` hold the unit cell at (x, y).
fn holding(rects: &[Rect], x: i64, y: i64) -> usize {
    (rects.iter())
        .filter(|r| r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1)
        .count()
}

#[test]
fn disjoint_wires_with_staggered_ends_are_a_rectangle_each() {
    // The review's 2,000 wires, each starting 5 nm above the one before: a
    // rectangle each, as many as the wires, where cutting every row at
    // every start gave 2,001,000.
    let wires: Vec<Rect> = (0..2000)
        .map(|i| rect(1000 * i, 5 * i, 1000 * i + 400, 40_000))
        .collect();
    let found = union(&wires);
    assert_eq!(found.len(), 2000);
    let mut sorted = wires.clone();
    sorted.sort_unstable_by_key(|r| (r.y0, r.x0));
    assert_eq!(found, sorted);
}

#[test]
fn a_union_depends_on_what_it_covers_alone() {
    // An L and a T, drawn as overlapping rectangles in every order and as
    // abutting ones: one decomposition, covering each cell once.
    let ell_t = [
        rect(0, 0, 60, 20),
        rect(0, 10, 20, 70),
        rect(40, 30, 100, 40),
        rect(65, 25, 75, 60),
    ];
    let expected = union(&ell_t);
    let mut reversed = ell_t.to_vec();
    reversed.reverse();
    assert_eq!(union(&reversed), expected);
    let abutting = [
        rect(0, 0, 60, 20),
        rect(0, 20, 20, 70),
        rect(40, 30, 65, 40),
        rect(65, 25, 75, 60),
        rect(75, 30, 100, 40),
    ];
    assert_eq!(union(&abutting), expected);
    for x in -2..102 {
        for y in -2..72 {
            let covered = ell_t.iter().any(|r| holding(&[*r], x, y) == 1);
            assert_eq!(holding(&expected, x, y), usize::from(covered), "({x}, {y})");
        }
    }
    // Each run carried up while it stays the same: the L's two, the T's
    // stem below and above its bar, the bar.
    assert_eq!(
        expected,
        [
            rect(0, 0, 60, 20),
            rect(0, 20, 20, 70),
            rect(65, 25, 75, 30),
            rect(40, 30, 100, 40),
            rect(65, 40, 75, 60),
        ]
    );
}

#[test]
fn runs_that_meet_join_and_part_again() {
    // Two wires that a bar joins for a while: their runs end where the bar
    // begins, one run across it, and begin again above it.
    let found = union(&[
        rect(0, 0, 10, 100),
        rect(20, 0, 30, 100),
        rect(10, 40, 20, 60),
    ]);
    assert_eq!(
        found,
        [
            rect(0, 0, 10, 40),
            rect(20, 0, 30, 40),
            rect(0, 40, 30, 60),
            rect(0, 60, 10, 100),
            rect(20, 60, 30, 100),
        ]
    );
    assert_eq!(parts(&found).len(), 1);
    // Rectangles that touch at a corner alone are parts of their own.
    let corner = union(&[rect(0, 0, 10, 10), rect(10, 10, 20, 20)]);
    assert_eq!(parts(&corner).len(), 2);
}

#[test]
fn a_rectilinear_polygon_is_its_slabs_within_the_box() {
    // A U across the box's top, either way round: the runs of its slabs
    // within the box, by the even-odd rule.
    let u = [
        (12, 8),
        (24, 8),
        (24, 25),
        (20, 25),
        (20, 12),
        (16, 12),
        (16, 25),
        (12, 25),
    ];
    let box_nm = (0, 0, 30, 20);
    let found = within_box(&u, box_nm);
    let mut reversed = u.to_vec();
    reversed.reverse();
    assert_eq!(union(&within_box(&reversed, box_nm)), union(&found));
    assert_eq!(
        found,
        [
            rect(12, 8, 24, 12),
            rect(12, 12, 16, 20),
            rect(20, 12, 24, 20)
        ]
    );
    // A staircase of 192 vertices over a box of 1 nm: one slab, one cell,
    // its edges read once.
    let m = 95;
    let mut stairs = vec![(0, 0), (m, 0)];
    for i in 1..=m {
        stairs.extend([(m - i + 1, i), (m - i, i)]);
    }
    assert_eq!(stairs.len(), 192);
    assert_eq!(within_box(&stairs, (0, 0, 1, 1)), [rect(0, 0, 1, 1)]);
}

#[test]
fn a_polygon_with_an_edge_aslant_is_its_box_within_the_box() {
    // The review's sheared comb of 197 vertices and 65 teeth over a box of
    // 1 nm, whose clipped contour rounded outward held 260 vertices: one
    // rectangle, the box.
    let mut comb: Vec<(i64, i64)> = vec![(-300, -1)];
    for k in 0..65 {
        comb.extend([(-300 + 3 * k, 0), (301 + 3 * k, 1), (-298 + 3 * k, 0)]);
    }
    comb.push((-106, -1));
    assert_eq!(comb.len(), 197);
    assert_eq!(within_box(&comb, (0, 0, 1, 1)), [rect(0, 0, 1, 1)]);
    // Its box only touching the box: nothing.
    assert_eq!(
        within_box(&[(0, 0), (5, 0), (0, 3)], (5, 0, 9, 9)),
        Vec::<Rect>::new()
    );
}
