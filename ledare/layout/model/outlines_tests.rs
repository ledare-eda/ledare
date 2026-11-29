// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The union's polygons: their form, by hand, on a square, an L, a frame
//! with a hole, an island in a hole, regions and holes that touch at a
//! corner; and on seeded random rectangles of small grids, where holes and
//! touching corners are many, that each polygon fills, by its winding and
//! by its edges' parity alike, the cells that the rectangles cover and no
//! other, in the canonical form, whatever the rectangles' order; and on
//! ten thousand rectangles that share an x span, at a sweep's cost.

use super::*;
use std::cell::Cell;

thread_local! {
    /// How many vertices and edges a hole's slit has read (`slit`).
    pub(super) static VISITS: Cell<usize> = const { Cell::new(0) };
}

fn square(x: i64, y: i64, side: i64) -> Rect {
    [x, y, x + side, y + side]
}

#[test]
fn a_rectangle_from_its_lower_left_corner_counterclockwise() {
    assert_eq!(
        union(&[[0, 0, 10, 5]]),
        [vec![(0, 0), (10, 0), (10, 5), (0, 5)]]
    );
    // Its corners in either order; one of no area covers nothing.
    assert_eq!(
        union(&[[10, 5, 0, 0], [3, 3, 3, 9]]),
        union(&[[0, 0, 10, 5]])
    );
    assert!(union(&[[0, 0, 0, 5]]).is_empty());
    assert!(union(&[]).is_empty());
}

#[test]
fn overlapping_and_abutting_rectangles_are_one_outline() {
    // An L of three: one overlapping, one abutting.
    assert_eq!(
        union(&[[0, 0, 4, 2], [2, 0, 6, 2], [0, 2, 2, 6]]),
        [vec![(0, 0), (6, 0), (6, 2), (2, 2), (2, 6), (0, 6)]]
    );
}

#[test]
fn regions_that_touch_at_a_corner_are_two() {
    assert_eq!(
        union(&[square(0, 0, 2), square(2, 2, 2)]),
        [
            vec![(0, 0), (2, 0), (2, 2), (0, 2)],
            vec![(2, 2), (4, 2), (4, 4), (2, 4)]
        ]
    );
}

#[test]
fn a_hole_is_joined_by_a_slit_to_the_left() {
    // A frame 6 square, its hole 2 to 4.
    let frame = [[0, 0, 6, 2], [0, 4, 6, 6], [0, 2, 2, 4], [4, 2, 6, 4]];
    assert_eq!(
        union(&frame),
        [vec![
            (0, 0),
            (6, 0),
            (6, 6),
            (0, 6),
            (0, 2),
            (2, 2),
            (2, 4),
            (4, 4),
            (4, 2),
            (2, 2),
            (0, 2),
        ]]
    );
    // An island in a hole is a region of its own: a frame 9 square, its
    // hole 3 to 6, and an island 4 to 5.
    let islanded = [
        [0, 0, 9, 3],
        [0, 6, 9, 9],
        [0, 3, 3, 6],
        [6, 3, 9, 6],
        [4, 4, 5, 5],
    ];
    let polygons = union(&islanded);
    assert_eq!(polygons.len(), 2);
    assert_eq!(polygons[1], vec![(4, 4), (5, 4), (5, 5), (4, 5)]);
    assert_filled(&polygons, &islanded, -1..10);
}

#[test]
fn a_hole_that_touches_the_outline_at_its_corner_passes_through_it() {
    // A frame 6 square without its lower left 2 square, so that its hole,
    // 2 to 4, touches the outside at (2, 2): the outline turns into the
    // hole there, around it, and on, with no slit.
    let rects = [[2, 0, 6, 2], [4, 2, 6, 4], [0, 4, 6, 6], [0, 2, 2, 4]];
    assert_eq!(
        union(&rects),
        [vec![
            (2, 0),
            (6, 0),
            (6, 6),
            (0, 6),
            (0, 2),
            (2, 2),
            (2, 4),
            (4, 4),
            (4, 2),
            (2, 2),
        ]]
    );
    assert_filled(&union(&rects), &rects, -1..7);
}

/// The winding of `polygons` around the centre of cell (x, y), and the
/// parity of the edges to its right.
fn filling(polygons: &[Vec<Point>], x: i64, y: i64) -> (i64, bool) {
    let point = (2 * i128::from(x) + 1, 2 * i128::from(y) + 1);
    let mut winding = 0;
    let mut crossings = 0;
    for polygon in polygons {
        let n = polygon.len();
        for k in 0..n {
            let (a, b) = (polygon[k], polygon[(k + 1) % n]);
            if a.0 != b.0 || 2 * i128::from(a.0) < point.0 {
                continue;
            }
            let (low, high) = (2 * i128::from(a.1.min(b.1)), 2 * i128::from(a.1.max(b.1)));
            if low < point.1 && point.1 < high {
                winding += if b.1 > a.1 { 1 } else { -1 };
                crossings += 1;
            }
        }
    }
    (winding, crossings % 2 == 1)
}

fn assert_filled(polygons: &[Vec<Point>], rects: &[Rect], cells: std::ops::Range<i64>) {
    for x in cells.clone() {
        for y in cells.clone() {
            let covered = rects.iter().any(|r| {
                let [x0, y0, x1, y1] = [
                    r[0].min(r[2]),
                    r[1].min(r[3]),
                    r[0].max(r[2]),
                    r[1].max(r[3]),
                ];
                x0 <= x && x < x1 && y0 <= y && y < y1
            });
            let (winding, odd) = filling(polygons, x, y);
            assert_eq!(
                winding,
                i64::from(covered),
                "winding at ({x}, {y}) of {rects:?}"
            );
            assert_eq!(odd, covered, "parity at ({x}, {y}) of {rects:?}");
        }
    }
}

/// The canonical form: each polygon counterclockwise, from its lowest
/// vertex, the leftmost of those, its edges axis-parallel, no two in a row
/// on one line, and the polygons in the order of their first points.
fn assert_canonical(polygons: &[Vec<Point>]) {
    for polygon in polygons {
        let n = polygon.len();
        assert!(twice_area(polygon) > 0, "{polygon:?} runs clockwise");
        let lowest = polygon.iter().map(|p| (p.1, p.0)).min().unwrap();
        assert_eq!((polygon[0].1, polygon[0].0), lowest, "{polygon:?}");
        for k in 0..n {
            let (a, b, c) = (polygon[k], polygon[(k + 1) % n], polygon[(k + 2) % n]);
            assert!(a.0 == b.0 || a.1 == b.1, "{polygon:?} has a slanted edge");
            assert_ne!(a, b, "{polygon:?} repeats a point in a row");
            let same_line = (a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1);
            // Only at a slit's ends, which the polygon passes twice: where
            // it turns back along the slit, or goes on along it from a
            // hole's edge on its line, as gdstk's slits did.
            let twice = polygon.iter().filter(|&&p| p == b).count() > 1;
            assert!(!same_line || twice, "{polygon:?} goes straight on at {b:?}");
        }
    }
    let firsts: Vec<(i64, i64)> = polygons.iter().map(|p| (p[0].1, p[0].0)).collect();
    let mut sorted = firsts.clone();
    sorted.sort_unstable();
    assert_eq!(firsts, sorted);
}

/// A seeded generator of numbers, so that the test needs no crate.
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, n: u64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n) as i64
    }
}

#[test]
fn random_rectangles_are_filled_exactly_in_the_canonical_form() {
    let mut random = Seeded(7);
    for _ in 0..20_000 {
        let side = 2 + random.below(7);
        let count = 1 + random.below(10) as usize;
        let rects: Vec<Rect> = (0..count)
            .map(|_| {
                let (x, y) = (random.below(side as u64), random.below(side as u64));
                [x, y, x + random.below(4), y + random.below(4)]
            })
            .collect();
        let polygons = union(&rects);
        assert_filled(&polygons, &rects, -1..side + 4);
        assert_canonical(&polygons);
        // The same, whatever the rectangles' order.
        let mut reversed = rects.clone();
        reversed.reverse();
        assert_eq!(union(&reversed), polygons, "{rects:?}");
    }
}

#[test]
fn ten_thousand_rectangles_that_share_an_x_span() {
    // Stacked, each 1 tall, 2 apart: as many regions; then each touching
    // the next, one region.
    let apart: Vec<Rect> = (0..10_000).map(|k| [0, 2 * k, 10, 2 * k + 1]).collect();
    assert_eq!(union(&apart).len(), 10_000);
    let touching: Vec<Rect> = (0..10_000).map(|k| [k % 3, k, 10 + k % 5, k + 1]).collect();
    let polygons = union(&touching);
    assert_eq!(polygons.len(), 1);
    assert_canonical(&polygons);
}

#[test]
fn a_comb_is_cut_through_the_middle_of_its_vertices_xs() {
    // A spine 0 to 9 wide, 1 tall, with five teeth 1 wide, 2 apart, from
    // x 0 to 9: 20 vertices. At most 12: cut at x 5, the 5th of its xs 0
    // to 9; the left, 12 vertices, its last tooth against the cut, and the
    // right, 10, stay.
    let mut comb = vec![[0, 0, 9, 1]];
    comb.extend((0..5).map(|k| [2 * k, 1, 2 * k + 1, 3]));
    assert_eq!(union(&comb)[0].len(), 20);
    assert_eq!(
        fractured(&comb, 12),
        [
            vec![
                (0, 0),
                (5, 0),
                (5, 3),
                (4, 3),
                (4, 1),
                (3, 1),
                (3, 3),
                (2, 3),
                (2, 1),
                (1, 1),
                (1, 3),
                (0, 3),
            ],
            vec![
                (5, 0),
                (9, 0),
                (9, 3),
                (8, 3),
                (8, 1),
                (7, 1),
                (7, 3),
                (6, 3),
                (6, 1),
                (5, 1),
            ],
        ]
    );
    // None cut, or none over the limit: the union.
    assert_eq!(fractured(&comb, 0), union(&comb));
    assert_eq!(fractured(&comb, 20), union(&comb));
}

#[test]
fn random_pieces_are_small_and_fill_exactly() {
    let mut random = Seeded(11);
    for _ in 0..5_000 {
        let side = 4 + random.below(9);
        let count = 1 + random.below(14) as usize;
        let rects: Vec<Rect> = (0..count)
            .map(|_| {
                let (x, y) = (random.below(side as u64), random.below(side as u64));
                [x, y, x + 1 + random.below(4), y + 1 + random.below(4)]
            })
            .collect();
        for most in [4, 6, 8, 12] {
            let pieces = fractured(&rects, most);
            assert!(
                pieces.iter().all(|p| p.len() <= most),
                "{rects:?} at {most}"
            );
            assert_filled(&pieces, &rects, -1..side + 5);
            assert_canonical(&pieces);
            let mut reversed = rects.clone();
            reversed.reverse();
            assert_eq!(fractured(&reversed, most), pieces, "{rects:?} at {most}");
        }
    }
}

#[test]
fn many_starts_over_many_gaps_gather_each_gap_once() {
    // 2,000 bars 1 apart, then 2,000 tall rectangles that start at one
    // place, each spanning every gap: at that place each gap is a piece of
    // the outline once, not once a start.
    let n = 2_000;
    let mut rects: Vec<Rect> = (0..n).map(|k| [0, 2 * k, 10, 2 * k + 1]).collect();
    rects.extend((0..n).map(|k| [10, 0, 20 + k, 2 * n]));
    let spans: Vec<[i64; 4]> = rects
        .iter()
        .map(|&[x0, y0, x1, y1]| [x0, x1, y0, y1])
        .collect();
    let mut across: Vec<i64> = spans.iter().flat_map(|s| [s[2], s[3]]).collect();
    across.sort_unstable();
    across.dedup();
    let index = |value: i64| across.binary_search(&value).expect("an edge");
    let mut tree = Cover::new(across.len() - 1);
    // The bars, then the place where the tall rectangles start and the
    // bars end.
    for s in &spans[..n as usize] {
        tree.add(index(s[2]), index(s[3]), 1);
    }
    let here: Vec<Event> = spans
        .iter()
        .map(|s| {
            let starts = s[0] == 10;
            (10, starts, index(s[2]), index(s[3]))
        })
        .collect();
    let (starting, ending) = pieces_at(&mut tree, &here);
    // The gaps between the bars and none else; the bars' ends, all covered
    // by the starts, none.
    assert_eq!(starting.len(), n as usize);
    assert!(ending.is_empty());
    let polygons = union(&rects);
    assert_eq!(polygons.len(), 1);
}

#[test]
fn a_row_of_holes_costs_each_hole_one_scan() {
    // A strip with 400 square holes in a row, each slit meeting the last
    // hole's corner: each hole reads its outline once and its candidate
    // edges once, at most twice the final outline's vertices, where a scan
    // of the outline for each candidate corner read the square of them.
    let holes = 400;
    let mut rects = vec![[0, 0, 4 * holes + 2, 2], [0, 3, 4 * holes + 2, 5]];
    rects.extend((0..=holes).map(|k| [4 * k, 2, 4 * k + 2, 3]));
    VISITS.with(|visits| visits.set(0));
    let polygons = union(&rects);
    assert_eq!(polygons.len(), 1);
    let visits = VISITS.with(Cell::get);
    assert!(
        visits <= 2 * holes as usize * polygons[0].len(),
        "{visits} visits for {holes} holes of an outline of {}",
        polygons[0].len()
    );
    assert_filled(&polygons, &rects, -1..8);
}
