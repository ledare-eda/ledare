// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The boxes' queries held to a scan of every rectangle, and the work that
//! many queries cost.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// What a scan of every rectangle finds, as the Python's did.
fn scanned(rects: &[Rect], around: &Rect) -> Vec<usize> {
    (0..rects.len())
        .filter(|&k| meet(&rects[k], around))
        .collect()
}

/// A small generator of numbers, seeded, for rectangles made up.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as i64
    }
}

#[test]
fn queries_find_what_a_scan_finds() {
    let mut numbers = Numbers(7);
    for n in [0, 1, 15, 16, 17, 255, 256, 257, 3000] {
        let rects: Vec<Rect> = (0..n)
            .map(|_| {
                let (x, y) = (numbers.below(100_000), numbers.below(100_000));
                rect(
                    x,
                    y,
                    x + 1 + numbers.below(5000),
                    y + 1 + numbers.below(5000),
                )
            })
            .collect();
        let boxes = Boxes::new(rects.clone());
        assert_eq!(boxes.rects(), rects.as_slice());
        for _ in 0..200 {
            let (x, y) = (numbers.below(110_000) - 5000, numbers.below(110_000) - 5000);
            let around = rect(x, y, x + numbers.below(20_000), y + numbers.below(20_000));
            assert_eq!(boxes.meeting(&around), scanned(&rects, &around), "{n}");
        }
    }
}

/// Edges and corners meet, and rectangles at both ends of 64 bits are
/// packed and found.
#[test]
fn edges_and_extremes_meet() {
    let rects = vec![
        rect(0, 0, 10, 10),
        rect(10, 10, 20, 20),
        rect(i64::MIN, i64::MIN, i64::MAX, i64::MAX),
        rect(i64::MAX - 1, 0, i64::MAX, 1),
    ];
    let boxes = Boxes::new(rects);
    assert_eq!(boxes.meeting(&rect(10, 10, 10, 10)), [0, 1, 2]);
    assert_eq!(boxes.meeting(&rect(i64::MAX, 1, i64::MAX, 1)), [2, 3]);
}

/// A thousand queries, each of one of a thousand rectangles apart, and of
/// a thousand stacked in a column: each reads the boxes near it, where a
/// scan of every rectangle for each read a million.
#[test]
fn each_query_reads_the_boxes_near_it() {
    let n: i64 = 1000;
    for column in [false, true] {
        let rects: Vec<Rect> = (0..n)
            .map(|i| {
                if column {
                    rect(0, i * 5000, 100, i * 5000 + 100)
                } else {
                    rect(i * 5000, 0, i * 5000 + 100, 100)
                }
            })
            .collect();
        let boxes = Boxes::new(rects.clone());
        let mut steps = 0;
        for (k, r) in rects.iter().enumerate() {
            let (found, read) = boxes.counted(r);
            assert_eq!(found, [k]);
            steps += read;
        }
        assert!(steps >= n as usize);
        assert!(steps <= 60 * n as usize, "column {column}: read {steps}");
    }
}
