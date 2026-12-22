// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! rect_index.rs's tests: each query of a tree answers what a scan answers,
//! in the rectangles' order, a point is held half-open, and an inverted
//! rectangle is in every overlap or touch query and no point query; and the
//! lookup of the rectangles that hold a point (`PointLookup`), of touching
//! and overlapping ones and of many, as a scan finds them, its index built
//! at its first lookup. Finger recognition's tests hold the overlap and
//! touch queries' visits (devices/fingers_tests.rs).

use geometry::Rect;

use super::{PointLookup, Query, RectIndex, holds};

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

/// The rectangles of `lookup` that hold `point`, held to a scan of them.
fn looked_up(lookup: &PointLookup, point: (i64, i64)) -> Vec<usize> {
    let mut found = vec![usize::MAX];
    lookup.holding(point, &mut found);
    let query = Rect::new(point.0, point.1, point.0, point.1);
    assert_eq!(found, scanned(Query::Holds, &lookup.rects, &query));
    found
}

#[test]
fn a_lookup_gives_each_rectangle_that_holds_a_point() {
    // Two rectangles that touch along an edge, two stacked twins, and one
    // over part of another: a point on the shared edge is the one whose
    // lower or left edge it is, and a point in two is in both, ascending.
    let lookup = PointLookup::new(vec![
        Rect::new(0, 0, 10, 20),
        Rect::new(10, 0, 20, 20),
        Rect::new(100, 0, 110, 20),
        Rect::new(100, 0, 110, 20),
        Rect::new(200, 0, 220, 20),
        Rect::new(210, 10, 230, 30),
    ]);
    assert_eq!(looked_up(&lookup, (9, 5)), vec![0]);
    assert_eq!(looked_up(&lookup, (10, 5)), vec![1]);
    assert_eq!(looked_up(&lookup, (20, 5)), Vec::<usize>::new());
    assert_eq!(looked_up(&lookup, (10, 20)), Vec::<usize>::new());
    assert_eq!(looked_up(&lookup, (105, 5)), vec![2, 3]);
    assert_eq!(looked_up(&lookup, (215, 15)), vec![4, 5]);
    assert_eq!(looked_up(&lookup, (205, 15)), vec![4]);
    assert_eq!(looked_up(&lookup, (225, 25)), vec![5]);
    assert_eq!(looked_up(&lookup, (220, 15)), vec![5]);
}

#[test]
fn a_lookup_of_many_rectangles_is_a_scans() {
    // A 50 by 50 array of 10 by 20 strips that touch in rows, every third
    // under a plate that overlaps it and its neighbour: each corner and a
    // point between them, as a scan finds them.
    let mut rects = Vec::new();
    for at in 0..2500 {
        let (i, j) = (at % 50, at / 50);
        rects.push(Rect::new(i * 10, j * 30, i * 10 + 10, j * 30 + 20));
        if at % 3 == 0 {
            rects.push(Rect::new(i * 10 + 5, j * 30 + 5, i * 10 + 15, j * 30 + 15));
        }
    }
    let lookup = PointLookup::new(rects.clone());
    let mut several = false;
    for rect in &rects {
        looked_up(&lookup, (rect.x0, rect.y0));
        several |= looked_up(&lookup, (rect.x0 + 7, rect.y0 + 7)).len() > 1;
    }
    assert!(several);
    assert!(looked_up(&lookup, (-1, 0)).is_empty());
}

#[test]
fn the_index_is_built_at_the_first_lookup() {
    // A reader that looks no point up, as the symmetry check's comparison
    // of sizes alone, builds no index; the first lookup builds the one that
    // every later lookup reads.
    let lookup = PointLookup::new(vec![Rect::new(0, 0, 10, 20)]);
    assert!(lookup.index.get().is_none());
    assert_eq!(looked_up(&lookup, (0, 0)), vec![0]);
    let built = lookup.index.get().map(std::ptr::from_ref);
    assert!(built.is_some());
    looked_up(&lookup, (5, 5));
    assert_eq!(lookup.index.get().map(std::ptr::from_ref), built);
}
