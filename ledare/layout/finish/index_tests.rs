// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's index's own: the corners within a query against every
//! corner checked by hand.

use super::*;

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
        let (x, y) = (self.next(40_000) - 20_000, self.next(40_000) - 20_000);
        Rect::new(x, y, x + 1 + self.next(size), y + 1 + self.next(size))
    }
}

#[test]
fn the_corners_within_a_query_are_every_one_there() {
    let mut seeded = Seeded(1216);
    for round in 0..200 {
        let rects: Vec<Rect> = (0..seeded.next(60)).map(|_| seeded.rect()).collect();
        let corners = Corners::new(&rects);
        for _ in 0..10 {
            let query = seeded.rect();
            let expected: Vec<usize> = (0..rects.len())
                .filter(|&i| {
                    let r = &rects[i];
                    query.x0 <= r.x0 && r.x0 <= query.x1 && query.y0 <= r.y0 && r.y0 <= query.y1
                })
                .collect();
            assert_eq!(corners.within(&query), expected, "round {round}");
        }
    }
}
