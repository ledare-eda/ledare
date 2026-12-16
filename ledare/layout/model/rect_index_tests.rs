// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! rect_index.rs's tests: each query of a tree answers what a scan answers,
//! in the rectangles' order, a point is held half-open, and an inverted
//! rectangle is in every overlap or touch query and no point query. Finger
//! recognition's tests hold the overlap and touch queries' visits
//! (devices/fingers_tests.rs).

use geometry::Rect;

use super::{Query, RectIndex, holds};

/// The places of `rects` that satisfy `kind` against `query`, of a scan.
fn scanned(kind: Query, rects: &[Rect], query: &Rect) -> Vec<usize> {
    (rects.iter().enumerate())
        .filter(|(_, rect)| kind.matches(rect, query))
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn a_point_is_held_as_a_rectangle_holds_its_lower_left_corner() {
    let rect = Rect::new(0, 0, 10, 20);
    assert!(holds(&rect, 0, 0));
    assert!(holds(&rect, 9, 19));
    assert!(!holds(&rect, 10, 0));
    assert!(!holds(&rect, 0, 20));
    assert!(!holds(&rect, -1, 5));
    assert!(!holds(&Rect::new(5, 5, 5, 9), 5, 6));
}

#[test]
fn a_trees_queries_are_a_scans() {
    // A 40 by 40 array of 10 by 20 strips, every other one beside a
    // stacked twin, and a wide plate over a row: each kind of query at
    // each corner and between them, as a scan answers it, in order.
    let mut rects = Vec::new();
    for at in 0..1600 {
        let (i, j) = (at % 40, at / 40);
        let rect = Rect::new(i * 15, j * 25, i * 15 + 10, j * 25 + 20);
        rects.push(rect);
        if at % 2 == 0 {
            rects.push(rect);
        }
    }
    rects.push(Rect::new(0, 500, 600, 505));
    let index = RectIndex::build(rects.iter().copied(), usize::MAX);
    let mut found = Vec::new();
    for x in (-5..620).step_by(5) {
        for y in (-5..1010).step_by(5) {
            for (kind, query) in [
                (Query::Holds, Rect::new(x, y, x, y)),
                (Query::Overlap, Rect::new(x, y, x + 7, y + 7)),
                (Query::Touch, Rect::new(x, y, x + 5, y + 5)),
            ] {
                index.candidates(kind, |at| rects[at], &query, &mut found);
                assert_eq!(found, scanned(kind, &rects, &query), "{kind:?} {query:?}");
            }
        }
    }
}

#[test]
fn an_inverted_rectangle_holds_no_point() {
    // An inverted rectangle among a few, which a scan reads, and among
    // many, which a tree reads: in every overlap and touch query as finger
    // recognition takes it, and in no point query, of a scan or a tree.
    for count in [4, 64] {
        let mut rects: Vec<Rect> = (0..count)
            .map(|at| Rect::new(at * 20, 0, at * 20 + 10, 10))
            .collect();
        rects.insert(1, Rect::new(10, 10, 0, 0));
        for queries in [1, usize::MAX] {
            let index = RectIndex::build(rects.iter().copied(), queries);
            let mut found = Vec::new();
            index.candidates(
                Query::Holds,
                |at| rects[at],
                &Rect::new(5, 5, 5, 5),
                &mut found,
            );
            assert_eq!(found, vec![0], "{count} rectangles, {queries} queries");
            index.candidates(
                Query::Holds,
                |at| rects[at],
                &Rect::new(-5, -5, -5, -5),
                &mut found,
            );
            assert_eq!(found, Vec::<usize>::new());
            index.candidates(
                Query::Overlap,
                |at| rects[at],
                &Rect::new(1, 1, 2, 2),
                &mut found,
            );
            assert_eq!(found, vec![0, 1]);
            index.candidates(
                Query::Touch,
                |at| rects[at],
                &Rect::new(-9, -9, -8, -8),
                &mut found,
            );
            assert_eq!(found, vec![1]);
        }
    }
}
