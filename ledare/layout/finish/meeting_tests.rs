//! The sweep's pairs, each against every pair checked by hand, on seeded
//! rectangles of sizes from 1 nm to hundreds of um, of reaches from none to
//! past them; edges that touch, and a reach met exactly; and its steps,
//! counted, bounded by the boxes and the pairs that meet.

use super::*;

/// Every pair, checked by hand: `a`'s grown by `reach` meets `b`'s, edges
/// included.
fn every_pair(a: &[Rect], b: &[Rect], reach: i128) -> Vec<(usize, usize)> {
    let reach = reach.max(0);
    let mut found = Vec::new();
    for (i, r) in a.iter().enumerate() {
        let [x0, y0, x1, y1] = wide(r);
        for (j, s) in b.iter().enumerate() {
            let [u0, v0, u1, v1] = wide(s);
            if u0 <= x1 + reach && x0 - reach <= u1 && v0 <= y1 + reach && y0 - reach <= v1 {
                found.push((i, j));
            }
        }
    }
    found
}

/// A seeded generator of numbers, as the tests need no more.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self, below: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % below as u64) as i64
    }

    fn rect(&mut self) -> Rect {
        let size = [1, 10, 150, 2000, 132_000][self.next(5) as usize];
        let (x, y) = (self.next(400_000) - 200_000, self.next(400_000) - 200_000);
        let (w, h) = (1 + self.next(size), 1 + self.next(size));
        Rect::new(x, y, x + w, y + h)
    }
}

#[test]
fn the_pairs_are_every_pair_whose_boxes_meet() {
    let mut seeded = Seeded(1205);
    for round in 0..200 {
        let a: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let b: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let reach = [0, 1, 140, 5000, -3][round % 5];
        assert_eq!(
            meeting(&a, &b, reach),
            every_pair(&a, &b, reach),
            "round {round}"
        );
        assert_eq!(
            meeting(&a, &a, reach),
            every_pair(&a, &a, reach),
            "round {round}, itself"
        );
    }
}

/// The visitor is handed every pair of `meeting`, each once, and the
/// sweep's steps, which `counted` adds the pairs to.
#[test]
fn each_hands_over_the_pairs_of_meeting() {
    let mut seeded = Seeded(1237);
    for round in 0..100 {
        let a: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let b: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let reach = [0, 1, 140, 5000, -3][round % 5];
        let mut found = Vec::new();
        let steps = each(&a, &b, reach, |i, j| found.push((i, j)));
        found.sort_unstable();
        let (pairs, counted_steps) = counted(&a, &b, reach);
        assert_eq!(found, pairs, "round {round}");
        assert_eq!(steps + pairs.len(), counted_steps, "round {round}");
    }
}

/// A box taken at its first pair has no other visited, and every box
/// not taken has each of its pairs visited, as `each` visits them.
#[test]
fn each_taking_stops_at_a_taken_box() {
    let mut seeded = Seeded(1248);
    for round in 0..100 {
        let a: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let b: Vec<Rect> = (0..seeded.next(40)).map(|_| seeded.rect()).collect();
        let reach = [0, 1, 140][round % 3];
        // Boxes of even index taken at their first pair.
        let mut seen = vec![0usize; a.len()];
        let mut odd = Vec::new();
        each_taking(&a, &b, reach, |i, j| {
            seen[i] += 1;
            if i % 2 == 1 {
                odd.push((i, j));
            }
            i % 2 == 0
        });
        let pairs = meeting(&a, &b, reach);
        for (i, &n) in seen.iter().enumerate() {
            let all = pairs.iter().filter(|p| p.0 == i).count();
            if i % 2 == 0 {
                assert_eq!(n, all.min(1), "round {round}, box {i}");
            }
        }
        odd.sort_unstable();
        let expected: Vec<(usize, usize)> = pairs.into_iter().filter(|p| p.0 % 2 == 1).collect();
        assert_eq!(odd, expected, "round {round}");
    }
}

#[test]
fn edges_that_touch_and_a_reach_met_exactly_meet() {
    let a = [Rect::new(0, 0, 10, 10)];
    // Touching at an edge, at a corner, and apart by exactly the reach.
    let b = [
        Rect::new(10, 0, 20, 10),
        Rect::new(10, 10, 20, 20),
        Rect::new(15, 0, 25, 10),
        Rect::new(16, 0, 26, 10),
    ];
    assert_eq!(meeting(&a, &b, 0), vec![(0, 0), (0, 1)]);
    assert_eq!(meeting(&a, &b, 5), vec![(0, 0), (0, 1), (0, 2)]);
    assert_eq!(near(&a, &b, 5), vec![vec![0, 1, 2]]);
    assert_eq!(counted(&[], &b, 5), (Vec::new(), 0));
    assert_eq!(counted(&a, &[], 5), (Vec::new(), 0));
}

/// `count` crosses all on one centre, each a thin horizontal and a thin
/// vertical rectangle of its own length, and a square of each in the
/// diagonal quadrant, past the reach of every arm.
fn crosses(count: i64) -> (Vec<Rect>, Vec<Rect>) {
    let mut arms = Vec::new();
    let mut squares = Vec::new();
    for k in 0..count {
        let length = 100_000 + k;
        arms.push(Rect::new(-length, -50, length, 50));
        arms.push(Rect::new(-50, -length, 50, length));
        let at = 2000 + 300 * k;
        squares.push(Rect::new(at, at, at + 100, at + 100));
    }
    (arms, squares)
}

/// The pairs and the steps of one sweep of `a` against `b`.
fn reads(a: &[Rect], b: &[Rect], reach: i128) -> (usize, usize) {
    let (found, steps) = counted(a, b, reach);
    (found.len(), steps)
}

/// Holds the steps of `case(n)`, of `pairs(n)` pairs, to at most 60 for
/// each box and at most five times as many for four times the boxes.
fn linear(
    case: impl Fn(i64) -> (Vec<Rect>, Vec<Rect>),
    pairs: impl Fn(usize) -> usize,
    reach: i128,
    what: &str,
) {
    let (queries, indexed) = case(512);
    let (found, fewer) = reads(&queries, &indexed, reach);
    assert_eq!(found, pairs(512), "{what}");
    let (queries, indexed) = case(2048);
    let (found, steps) = reads(&queries, &indexed, reach);
    assert_eq!(found, pairs(2048), "{what}");
    let boxes = queries.len() + indexed.len();
    assert!(
        steps <= 60 * boxes,
        "{what}: {steps} steps of {boxes} boxes"
    );
    assert!(
        steps <= 5 * fewer,
        "{what}: {steps} steps against {fewer} of a quarter"
    );
}

#[test]
fn the_steps_are_bounded_by_the_boxes_and_the_pairs_that_meet() {
    // !1205's re-checks. Crosses all on one centre, their arms indexed,
    // against squares in their diagonal quadrant: a tree of bounds, every
    // node of which holds both arms, read every node for each square.
    linear(
        |n| {
            let (arms, squares) = crosses(n);
            (squares, arms)
        },
        |_| 0,
        100,
        "crosses",
    );
    // Many short extents of one start and one long one, all in the same
    // nodes, the short ones gone before the queries, each inside the long
    // one's extent in y, so that each walks its node and meets it alone: a
    // node's walk reads its active extents, not the slots that those gone
    // left, as a hash set's walk read its capacity (!1205's re-checks).
    linear(
        |n| {
            let long = Rect::new(0, 0, 10 * n, 1000);
            let mut indexed: Vec<Rect> = (0..n).map(|k| Rect::new(0, 0, k + 1, 1000)).collect();
            indexed.push(long);
            let queries = (0..n)
                .map(|k| Rect::new(2 * n + 2 * k, 100, 2 * n + 2 * k + 1, 200))
                .collect();
            (queries, indexed)
        },
        |n| n,
        0,
        "expired",
    );
}

#[test]
fn a_reach_past_any_two_coordinates_reaches_as_far() {
    // The largest reach of all: no sum past 128 bits, and every pair.
    let r = [Rect::new(-2, -2, 2, 2)];
    assert_eq!(meeting(&r, &r, i128::MAX), vec![(0, 0)]);
    let far = [Rect::new(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1)];
    let other = [Rect::new(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX)];
    assert_eq!(meeting(&far, &other, i128::MAX), vec![(0, 0)]);
    assert_eq!(meeting(&far, &other, 0), Vec::new());
}
