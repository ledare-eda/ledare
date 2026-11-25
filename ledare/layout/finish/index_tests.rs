//! The crate's index's own: the union's area against geometry's on seeded
//! rectangles, past 128 bits None as there, and in O(n log n), counted; and
//! the corners within a query against every corner checked by hand.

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
fn the_unions_area_is_geometrys() {
    let mut seeded = Seeded(1215);
    for round in 0..300 {
        let rects: Vec<Rect> = (0..seeded.next(60)).map(|_| seeded.rect()).collect();
        assert_eq!(
            union_area(&rects),
            geometry::union_area(&rects),
            "round {round}"
        );
    }
    // Past 128 bits, None, as geometry's.
    let all = [Rect::new(i64::MIN, i64::MIN, i64::MAX, i64::MAX)];
    assert_eq!(union_area(&all), geometry::union_area(&all));
    assert_eq!(union_area(&[]), Some(0));
}

#[test]
fn the_unions_area_is_read_in_n_log_n() {
    // n rectangles each over every stretch in x of the others, where a scan
    // of every rectangle for each stretch read n² of them.
    let reads = |n: i64| {
        let rects: Vec<Rect> = (0..n)
            .map(|k| Rect::new(k, k, 10 * n + k, 10 * n + k))
            .collect();
        READ.with(|read| read.set(0));
        assert!(union_area(&rects).is_some());
        READ.with(std::cell::Cell::get)
    };
    let (fewer, more) = (reads(500), reads(2000));
    assert!(fewer > 0, "the union's work is counted");
    assert!(
        more <= 5 * fewer,
        "{more} read of 2,000 against {fewer} of 500"
    );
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
