// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What geometry_test.py, which tests the algorithms and the values
//! through geometry.py, doesn't reach: `encloses`' doubled midpoints
//! against Python's floats, the orders that Python's answers keep, how far
//! `covered` reads, lengths at the ends of 64 bits, the methods that no
//! Python calls, as Python computed them, and a transform's points in 128
//! bits.

use std::convert::Infallible;

use super::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// the old geometry.py's `encloses` as Python computed it, with each cell's
/// midpoint a float, `(xs[i] + xs[i + 1]) / 2`, compared with the ints.
fn encloses_by_floats(ring: &[Rect], inner: &Rect) -> bool {
    if ring.is_empty() {
        return false;
    }
    let mut every = ring.to_vec();
    every.push(*inner);
    let (xs, ys) = grid(&every).expect("rectangles");
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    // An int and a float compared exactly, as Python compares them; the
    // ints here are within a float's 53 bits, as are the edges' sums.
    let mid = |edges: &[i128], i: usize| (edges[i] + edges[i + 1]) as f64 / 2.0;
    let inside = |low: i64, c: f64, high: i64| (low as f64) < c && c < (high as f64);
    let filled = |i: usize, j: usize| {
        let (cx, cy) = (mid(&xs, i), mid(&ys, j));
        ring.iter()
            .any(|r| inside(r.x0, cx, r.x1) && inside(r.y0, cy, r.y1))
    };
    let mut seen = std::collections::HashSet::from([(0usize, 0usize)]);
    let mut stack = vec![(0usize, 0usize)];
    while let Some((i, j)) = stack.pop() {
        for di in -1i64..=1 {
            for dj in -1i64..=1 {
                let (k, m) = (i as i64 + di, j as i64 + dj);
                if k < 0 || m < 0 || k >= nx as i64 || m >= ny as i64 {
                    continue;
                }
                let (k, m) = (k as usize, m as usize);
                if !seen.contains(&(k, m)) && !filled(k, m) {
                    seen.insert((k, m));
                    stack.push((k, m));
                }
            }
        }
    }
    for i in 0..nx {
        for j in 0..ny {
            let (cx, cy) = (mid(&xs, i), mid(&ys, j));
            if inside(inner.x0, cx, inner.x1)
                && inside(inner.y0, cy, inner.y1)
                && seen.contains(&(i, j))
            {
                return false;
            }
        }
    }
    true
}

/// A deterministic sequence of numbers, for many small cases.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as i64
    }

    fn rect(&mut self, origin: i64, span: i64) -> Rect {
        let (x, y) = (origin + self.below(span), origin + self.below(span));
        r(
            x,
            y,
            x + 1 + self.below(span / 2),
            y + 1 + self.below(span / 2),
        )
    }
}

#[test]
fn enclosing_uses_exact_doubled_midpoints_at_both_parities() {
    // Edges of both parities, so that midpoints fall on halves, near the
    // origin and as far from it as a float holds every midpoint, the
    // grid's margins too (2^52 nm).
    let mut lcg = Lcg(7);
    let mut enclosed = 0;
    for origin in [-6, 0, (1 << 52) - 40, -(1 << 52) + 2] {
        for _ in 0..4000 {
            let ring: Vec<Rect> = (0..lcg.below(6)).map(|_| lcg.rect(origin, 13)).collect();
            let inner = lcg.rect(origin, 13);
            let found = encloses(&ring, &inner);
            assert_eq!(
                found,
                encloses_by_floats(&ring, &inner),
                "{ring:?} {inner:?}"
            );
            enclosed += usize::from(found);
        }
    }
    // The cases reach both answers.
    assert!(enclosed > 100, "{enclosed}");
}

#[test]
fn beyond_2_52_nm_the_floats_midpoint_rounded_and_the_ints_dont() {
    // Walls 1 nm thick at 2^52 nm: the midpoint of a wall's cell, 2^52 +
    // 0.5, is no float, and Python's rounded to the wall's edge, which left
    // a gap in it.
    let at = 1 << 52;
    let ring = [
        r(at, at, at + 10, at + 1),
        r(at, at + 9, at + 10, at + 10),
        r(at, at, at + 1, at + 10),
        r(at + 9, at, at + 10, at + 10),
    ];
    let inner = r(at + 4, at + 4, at + 6, at + 6);
    assert!(encloses(&ring, &inner));
    assert!(!encloses_by_floats(&ring, &inner));
}

#[test]
fn a_ring_encloses_through_its_corners_only_if_they_meet_along_an_edge() {
    let inner = r(400, 400, 600, 600);
    let ring = [
        r(0, 0, 1000, 100),
        r(0, 900, 1000, 1000),
        r(0, 0, 100, 1000),
        r(900, 0, 1000, 1000),
    ];
    assert!(encloses(&ring, &inner));
    // A gap of a nm on one side is a path.
    let mut gapped = ring;
    gapped[3] = r(900, 0, 1000, 899);
    assert!(!encloses(&gapped, &inner));
    // Pieces that meet at a corner's point alone leave a path through it.
    let cornered = [
        r(0, 0, 500, 100),
        r(500, 100, 1000, 200),
        r(0, 900, 1000, 1000),
        r(0, 0, 100, 1000),
        r(900, 100, 1000, 1000),
    ];
    assert!(!encloses(&cornered, &inner));
    assert!(!encloses(&[], &inner));
}

#[test]
fn edges_at_the_ends_of_64_bits_have_a_margin_beyond_them() {
    let (low, high) = (i64::MIN, i64::MAX);
    let ring = [
        r(low, low, high, low + 1),
        r(low, high - 1, high, high),
        r(low, low, low + 1, high),
        r(high - 1, low, high, high),
    ];
    assert!(encloses(&ring, &r(-1, -1, 1, 1)));
}

#[test]
fn regions_keep_groups_by_first_index_and_members_ascending() {
    // The groups in the order of their first index, each ascending, as
    // sorted lists, though a later rectangle joins them.
    let rects = [
        r(100, 0, 110, 10),
        r(0, 0, 10, 10),
        r(50, 0, 60, 10),
        r(10, 0, 50, 10),
        r(110, 0, 120, 10),
        r(500, 500, 510, 510),
    ];
    assert_eq!(regions(&rects), [vec![0, 4], vec![1, 2, 3], vec![5]]);
    assert_eq!(regions(&[]), Vec::<Vec<usize>>::new());
    // A corner alone joins nothing.
    assert_eq!(
        regions(&[r(0, 0, 10, 10), r(10, 10, 20, 20)]),
        [vec![0], vec![1]]
    );
}

#[test]
fn regions_swept_by_x_are_those_of_every_pair() {
    let mut lcg = Lcg(11);
    for _ in 0..4000 {
        let rects: Vec<Rect> = (0..lcg.below(12)).map(|_| lcg.rect(0, 30)).collect();
        // Every pair's joins, the groups by their least index.
        let mut first: Vec<usize> = (0..rects.len()).collect();
        loop {
            let mut moved = false;
            for i in 0..rects.len() {
                for j in 0..rects.len() {
                    if rects[i].touches(&rects[j]) && first[j] < first[i] {
                        first[i] = first[j];
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..rects.len() {
            match groups.iter_mut().find(|g| first[g[0]] == first[i]) {
                Some(group) => group.push(i),
                None => groups.push(vec![i]),
            }
        }
        assert_eq!(regions(&rects), groups, "{rects:?}");
    }
}

#[test]
fn regions_scales_to_100k_same_x_abutting_strips_and_disjoint_stacks() {
    let mut lcg = Lcg(99);
    for _ in 0..80 {
        let n = 65 + lcg.below(45);
        let rects: Vec<Rect> = (0..n).map(|_| lcg.rect(0, 60)).collect();
        let mut first: Vec<usize> = (0..rects.len()).collect();
        loop {
            let mut moved = false;
            for i in 0..rects.len() {
                for j in 0..rects.len() {
                    if rects[i].touches(&rects[j]) && first[j] < first[i] {
                        first[i] = first[j];
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..rects.len() {
            match groups.iter_mut().find(|g| first[g[0]] == first[i]) {
                Some(group) => group.push(i),
                None => groups.push(vec![i]),
            }
        }
        assert_eq!(regions(&rects), groups);
    }

    let n = 100_000i64;
    let abutting: Vec<Rect> = (0..n).map(|i| r(0, i, 100, i + 1)).collect();
    let groups = regions(&abutting);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].len(), n as usize);

    let disjoint: Vec<Rect> = (0..n).map(|i| r(0, 2 * i, 100, 2 * i + 1)).collect();
    let d_groups = regions(&disjoint);
    assert_eq!(d_groups.len(), n as usize);
}

#[test]
fn a_regions_part_is_its_first_rectangle() {
    let wells = Region::new(vec![
        r(200, 0, 300, 100),
        r(0, 0, 50, 100),
        r(250, 50, 400, 100),
        r(50, 0, 100, 100),
    ]);
    assert_eq!(wells.lying(&r(60, 10, 70, 20)), (Within::In, Some(1)));
    assert_eq!(wells.lying(&r(350, 60, 360, 70)), (Within::In, Some(0)));
    assert_eq!(wells.lying(&r(90, 10, 210, 20)), (Within::Across, None));
    assert_eq!(wells.lying(&r(120, 10, 130, 20)), (Within::Out, None));
}

#[test]
fn union_area_counts_each_point_once() {
    assert_eq!(union_area(&[]), Some(0));
    // Nested, overlapping and touching spans in one slab.
    let rects = [
        r(0, 0, 10, 10),
        r(0, 2, 10, 4),
        r(0, 8, 10, 15),
        r(0, 15, 10, 20),
        r(5, 30, 10, 40),
    ];
    assert_eq!(union_area(&rects), Some(10 * 20 + 5 * 10));
    // The area of lengths of 64 bits, past 64 bits itself.
    let wide = r(0, 0, i64::MAX, i64::MAX);
    let side = i128::from(i64::MAX);
    assert_eq!(union_area(&[wide]), Some(side * side));
    // Past 128 bits.
    assert_eq!(
        union_area(&[r(i64::MIN, i64::MIN, i64::MAX, i64::MAX)]),
        None
    );
}

/// A seeded generator of numbers, as the union's tests need no more.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self, below: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % below as u64) as i64
    }

    /// A rectangle of one of several sizes, empty or inverted in x or in y
    /// where `odd`, as `Rect::new` makes them.
    fn rect(&mut self, odd: bool) -> Rect {
        let size = [1, 10, 150, 2000, 132_000][self.next(5) as usize];
        let (x, y) = (self.next(40_000) - 20_000, self.next(40_000) - 20_000);
        let (w, h) = (1 + self.next(size), 1 + self.next(size));
        match if odd { self.next(5) } else { 0 } {
            1 => Rect::new(x, y, x, y + h),
            2 => Rect::new(x, y, x + w, y),
            3 => Rect::new(x + w, y, x, y + h),
            4 => Rect::new(x, y + h, x + w, y),
            _ => Rect::new(x, y, x + w, y + h),
        }
    }
}

#[test]
fn the_unions_area_is_the_scans() {
    // Seeded rectangles, the sweep's area against the scan's, bit for bit;
    // of rectangles empty or inverted too, as `Rect::new` makes them.
    let mut seeded = Seeded(1215);
    for round in 0..600 {
        let odd = round % 2 == 1;
        let rects: Vec<Rect> = (0..seeded.next(60)).map(|_| seeded.rect(odd)).collect();
        assert_eq!(
            union_area(&rects),
            scanned_union_area(&rects),
            "round {round}"
        );
    }
    // At and past 128 bits, of one rectangle and of several, None where
    // the scan's was.
    let max = i64::MAX;
    for rects in [
        vec![r(i64::MIN, i64::MIN, max, max)],
        vec![r(0, 0, max, max)],
        vec![r(0, 0, max, max), r(-max, 0, 0, max)],
        vec![r(0, 0, max, max), r(-max, 0, 0, max), r(-max, -max, max, 0)],
        vec![r(i64::MIN, 0, max, 1), r(i64::MIN, 1, max, max)],
        vec![r(0, 0, 0, max), r(5, max, 0, 0)],
    ] {
        assert_eq!(union_area(&rects), scanned_union_area(&rects), "{rects:?}");
    }
    assert_eq!(union_area(&[]), Some(0));
}

#[test]
fn the_unions_area_is_read_in_n_log_n() {
    // n rectangles each over every stretch in x of the others, where a scan
    // of every rectangle for each stretch read n² of them.
    let steps = |n: i64| {
        let rects: Vec<Rect> = (0..n)
            .map(|k| Rect::new(k, k, 10 * n + k, 10 * n + k))
            .collect();
        let (area, steps) = union_area_steps(&rects);
        assert!(area.is_some());
        steps
    };
    // Of rectangles of which one is inverted in y, the scan's n², saturated
    // past the count's bits.
    let inverted = [r(0, 1, 1, 0), r(0, 0, 2, 2)];
    assert_eq!(union_area_steps(&inverted).1, 4);
    assert_eq!(scan_steps(usize::MAX), usize::MAX);
    assert_eq!(scan_steps(1 << 32), usize::MAX);
    let (fewer, more) = (steps(500), steps(2000));
    assert!(fewer > 0, "the union's work is counted");
    assert!(
        more <= 5 * fewer,
        "{more} steps of 2,000 against {fewer} of 500"
    );
}

#[test]
fn covered_reads_no_further_than_its_answer() {
    // Also core_extension_test.py's
    // `test_covered_reads_no_further_than_its_answer`, cited after F-1b's
    // review, its values last: its refusal of an object for a rectangle was
    // the binding's reading.
    let rect = r(0, 0, 100, 100);
    let read = [
        Ok(r(0, 0, 60, 100)),
        Ok(r(50, 0, 100, 100)),
        Err("past the answer"),
    ];
    assert_eq!(covered(&rect, read), Ok(true));
    let short = [Ok(r(0, 0, 60, 100)), Err("before the answer")];
    assert_eq!(covered(&rect, short), Err("before the answer"));
    let none: [Result<Rect, Infallible>; 0] = [];
    assert_eq!(covered(&rect, none), Ok(false));
    let python = r(0, 0, 10, 10);
    let covering = [Ok(r(0, 0, 10, 10)), Err("read past the answer")];
    assert_eq!(covered(&python, covering), Ok(true));
    let half = [Ok(r(0, 0, 5, 10)), Err("read past the answer")];
    assert_eq!(covered(&python, half), Err("read past the answer"));
}

#[test]
fn a_rectangle_lies_in_out_of_or_across_a_region() {
    // In a region that covers it, however fractured; out of one that it
    // only touches, or of none; across one that covers a part.
    let rect = r(0, 0, 100, 100);
    assert_eq!(within(&rect, &[r(-10, -10, 110, 110)]), Within::In);
    assert_eq!(
        within(&rect, &[r(-10, -10, 50, 110), r(50, -10, 110, 110)]),
        Within::In
    );
    assert_eq!(within(&rect, &[r(100, 0, 200, 100)]), Within::Out);
    assert_eq!(within(&rect, &[]), Within::Out);
    assert_eq!(within(&rect, &[r(50, -10, 110, 110)]), Within::Across);
    assert_eq!(
        within(&rect, &[r(-10, -10, 40, 110), r(60, -10, 110, 110)]),
        Within::Across
    );
}

/// Rectangles that need no reading, for `covered` and `joined`.
fn read(rects: &[Rect]) -> impl Iterator<Item = Result<Rect, Infallible>> + '_ {
    rects.iter().map(|r| Ok(*r))
}

#[test]
fn squared_clearance_keeps_the_strict_integer_boundary_at_large_offsets() {
    let dx = 1_i64 << 27;
    let dy = 1_i64 << 14;
    let space = dx + 1;
    let a = r(0, 0, 1, 1);
    let b = r(1 + dx, 1 + dy, 2 + dx, 2 + dy);
    // Unit rectangles leave exactly dx,dy between their nearest edges.
    // dx^2+dy^2 = 2^54+2^28; (dx+1)^2 = 2^54+2^28+1.
    // Thus they are strictly under the required space by one square nm,
    // while space-1=dx is too small. No floating root decides this.
    let squared = a.squared_distance(&b).expect("distance fits in u128");
    let required = (space as u128) * (space as u128);
    assert_eq!(squared, (1_u128 << 54) + (1_u128 << 28));
    assert_eq!(squared + 1, required);
    assert!(squared < required);
    assert!(squared > (dx as u128) * (dx as u128));
    assert_eq!(b.squared_distance(&a), Some(squared));
}

#[test]
fn a_gap_is_joined_where_filled_and_a_corner_by_the_bounding_rectangle() {
    let (arm, strap, rail) = (
        r(0, 0, 1000, 200),
        r(1100, 100, 1300, 2000),
        r(0, 0, 1500, 200),
    );
    assert_eq!(joined(&arm, &strap, read(&[arm, strap, rail])), Ok(true));
    assert_eq!(joined(&arm, &strap, read(&[arm, strap])), Ok(false));
    // Diagonal neighbours: their bounding rectangle must be filled.
    let (a, b) = (r(0, 0, 10, 10), r(20, 20, 30, 30));
    assert_eq!(joined(&a, &b, read(&[a, b])), Ok(false));
    assert_eq!(joined(&a, &b, read(&[r(0, 0, 30, 30)])), Ok(true));
}

#[test]
fn joined_reads_nothing_where_the_rectangles_touch() {
    // Also core_extension_test.py's
    // `test_joined_reads_nothing_where_the_rectangles_touch`, on its values,
    // cited after F-1b's review: its refusal of an object for a rectangle
    // was the binding's reading.
    let (a, b) = (r(0, 0, 10, 10), r(10, 0, 20, 10));
    assert_eq!(joined(&a, &b, [Err("read")]), Ok(true));
    let apart = r(30, 0, 40, 10);
    assert_eq!(joined(&a, &apart, [Err("read")]), Err("read"));
    // Apart, it reads no further than to the gap's being filled.
    let filled = [Ok(r(0, 0, 40, 10)), Err("past the answer")];
    assert_eq!(joined(&a, &apart, filled), Ok(true));
}

#[test]
fn one_rectangles_arithmetic_holds_at_the_ends_of_64_bits() {
    let (low, high) = (
        r(i64::MIN, 0, i64::MIN + 1, 1),
        r(i64::MAX - 1, 0, i64::MAX, 1),
    );
    let dx = u128::from(u64::MAX - 2);
    assert_eq!(low.squared_distance(&high), Some(dx * dx));
    assert_eq!(high.squared_distance(&low), Some(dx * dx));
    let corner = r(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX);
    let far = r(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1);
    assert_eq!(corner.squared_distance(&far), None);
    assert!(!low.touches(&high));
    assert!(r(0, 0, 10, 10).touches(&r(10, 5, 20, 20)));
    assert!(!r(0, 0, 10, 10).touches(&r(10, 10, 20, 20)));
    assert_eq!(
        r(0, 0, 10, 10).squared_distance(&r(13, 14, 20, 20)),
        Some(25)
    );
}

#[test]
fn rectangle_arithmetic_floors_centres_and_preserves_odd_sizes() {
    // Odd sizes put the extra nm on the high side; a centre rounds down,
    // below 0 and at the ends of 64 bits, as Python's ints do.
    assert_eq!(Rect::centered(-3, 0, 5, 4), Ok(Rect::new(-5, -2, 0, 2)));
    assert_eq!(Rect::new(-3, -3, 0, 0).cx(), -2);
    assert_eq!(Rect::new(i64::MAX - 1, 0, i64::MAX, 1).cx(), i64::MAX - 1);
    assert_eq!(
        Rect::new(i64::MIN, i64::MIN, i64::MIN + 1, 0).cy(),
        i64::MIN / 2
    );
    let refused = Rect::new(0, 0, 10, 10).grown(-5, 0);
    assert_eq!(refused, Err(Empty(Rect::new(5, 0, 5, 10))));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "empty rectangle (0.005, 0)-(0.005, 0.01) um"
    );
    assert_eq!(Rect::bounding(Vec::new()), None);
    let mut sorted = [
        Rect::new(1, 0, 2, 1),
        Rect::new(0, 5, 1, 6),
        Rect::new(0, 1, 2, 2),
    ];
    sorted.sort();
    assert_eq!(sorted[0], Rect::new(0, 1, 2, 2));
}

/// Every rectangle with corners in 0..4, for each order of two rectangles'
/// edges, ties too.
fn small() -> Vec<Rect> {
    let spans: Vec<(i64, i64)> = (0..4)
        .flat_map(|a| (a + 1..4).map(move |b| (a, b)))
        .collect();
    spans
        .iter()
        .flat_map(|&(x0, x1)| spans.iter().map(move |&(y0, y1)| r(x0, y0, x1, y1)))
        .collect()
}

#[test]
fn meeting_includes_edges_and_corners_at_any_magnitude() {
    // As Python's taps.py compared them: share area, an edge or a corner.
    let meets =
        |a: &Rect, b: &Rect| a.x0.max(b.x0) <= a.x1.min(b.x1) && a.y0.max(b.y0) <= a.y1.min(b.y1);
    for a in small() {
        for b in small() {
            assert_eq!(a.meets(&b), meets(&a, &b), "{a:?} {b:?}");
        }
    }
    let (low, high) = (r(i64::MIN, 0, 0, 1), r(0, 1, i64::MAX, 2));
    assert!(low.meets(&high) && high.meets(&low));
    assert!(!low.meets(&r(1, 0, i64::MAX, 1)));
}

#[test]
fn floats_and_middles_round_as_pythons_ints_do() {
    let big = 1_i64 << 53;
    // Each int to the nearest float, ties to even, as float() makes it.
    assert_eq!(
        r(big + 1, big + 3, i64::MAX, i64::MAX).floats()[..2],
        [big as f64, (big + 4) as f64]
    );
    assert_eq!(
        r(i64::MIN, 0, 1, 1).floats(),
        [-9.223_372_036_854_776e18, 0.0, 1.0, 1.0]
    );
    // The sum exact, rounded once, then halved: (2^53 + 2^53 + 3) / 2 is
    // 2^53 + 1.5, which rounds to 2^53 + 2.
    assert_eq!(r(big, 0, big + 3, 1).middle(), ((big + 2) as f64, 0.5));
    assert_eq!(r(i64::MIN, -3, i64::MAX, 0).middle(), (-0.5, -1.5));
    assert_eq!(r(0, 0, 3, 4).diagonal(), 5.0);
    assert_eq!(r(0, 0, 1 << 62, 1).diagonal(), 2f64.powi(62));
}

#[test]
fn a_middle_is_held_exactly_where_a_float_would_round_it() {
    // Near the origin a float holds every middle, as taps.py compared it.
    for a in small() {
        for b in small() {
            let (x, y) = ((b.x0 + b.x1) as f64 / 2.0, (b.y0 + b.y1) as f64 / 2.0);
            let held = a.x0 as f64 <= x && x <= a.x1 as f64 && a.y0 as f64 <= y && y <= a.y1 as f64;
            assert_eq!(a.holds_middle(&b), held, "{a:?} {b:?}");
        }
    }
    // 2^53 + 1.5 is past 2^53 + 1 and short of 2^53 + 2, where its float
    // stands.
    let big = 1_i64 << 53;
    let other = r(big, 0, big + 3, 1);
    assert!(r(big + 1, 0, big + 2, 1).holds_middle(&other));
    assert!(!r(big + 2, 0, big + 3, 1).holds_middle(&other));
    assert!(r(i64::MIN, i64::MIN, i64::MAX, i64::MAX).holds_middle(&r(i64::MIN, 0, i64::MAX, 1)));
}

/// The eight ways of a placement: each turn, unmirrored and mirrored.
const ORIENTATIONS: [(i32, bool); 8] = [
    (0, false),
    (90, false),
    (180, false),
    (270, false),
    (0, true),
    (90, true),
    (180, true),
    (270, true),
];

fn t(x: i64, y: i64, rotation: i32, mirror: bool) -> Transform {
    Transform {
        x,
        y,
        rotation,
        mirror,
    }
}

#[test]
fn a_transform_mirrors_then_turns_then_moves() {
    // Mirroring is conjugation, a quarter turn multiplication by i.
    let expected = |tf: &Transform, x: i64, y: i64| {
        let (mut x, mut y) = (x, if tf.mirror { -y } else { y });
        for _ in 0..tf.rotation / 90 {
            (x, y) = (-y, x);
        }
        (x + tf.x, y + tf.y)
    };
    for (rotation, mirror) in ORIENTATIONS {
        let tf = t(100, -200, rotation, mirror);
        for (x, y) in [(0, 0), (3, 1), (-7, 5)] {
            assert_eq!(tf.point(x, y), expected(&tf, x, y), "{tf:?}");
        }
    }
    // Turned in 128 bits, so that only the answer must hold in 64.
    assert_eq!(
        t(-1, 0, 180, false).point(i64::MIN + 1, 0),
        (i64::MAX - 1, 0)
    );
    assert_eq!(t(0, 0, 90, true).point(i64::MIN, 0), (0, i64::MIN));
}

#[test]
fn then_applies_both_and_the_inverse_undoes() {
    let identity = t(0, 0, 0, false);
    for (r1, m1) in ORIENTATIONS {
        for (r2, m2) in ORIENTATIONS {
            let (inner, outer) = (t(3, -11, r1, m1), t(-20, 50, r2, m2));
            let both = inner.then(&outer);
            for (x, y) in [(0, 0), (1, 0), (0, 1), (13, -4)] {
                let (ix, iy) = inner.point(x, y);
                assert_eq!(both.point(x, y), outer.point(ix, iy), "{inner:?} {outer:?}");
            }
        }
        let tf = t(17, -30, r1, m1);
        assert_eq!(tf.then(&tf.inverse()), identity, "{tf:?}");
        assert_eq!(tf.inverse().then(&tf), identity, "{tf:?}");
    }
    assert_eq!(
        t(i64::MIN + 1, 0, 0, false).inverse(),
        t(i64::MAX, 0, 0, false)
    );
}

#[test]
fn a_transform_turns_by_quarters_alone() {
    assert_eq!(Transform::checked(1, 2, 270, true), Ok(t(1, 2, 270, true)));
    for rotation in [45, -90, 360, i64::MAX] {
        let refused = Transform::checked(0, 0, rotation, false).unwrap_err();
        assert_eq!(
            refused.to_string(),
            format!("rotation must be a multiple of 90, not {rotation}")
        );
    }
    assert_eq!(t(1, 2, 90, true).moved(10, -20), t(11, -18, 90, true));
}

#[test]
#[should_panic(expected = "a length past 64 bits")]
fn a_transforms_point_past_64_bits_panics() {
    t(i64::MAX, 0, 0, false).point(1, 0);
}

#[test]
#[should_panic(expected = "a length past 64 bits")]
fn a_transforms_inverse_past_64_bits_panics() {
    t(i64::MIN, 0, 0, false).inverse();
}

#[test]
fn checked_forms_say_none_past_64_bits_and_wide_forms_hold_it() {
    let top = i64::MAX;
    let edge = r(top - 1, 0, top, 1);
    assert_eq!(edge.checked_moved(1, 0), None);
    assert_eq!(edge.checked_moved(-1, 0), Some(r(top - 2, 0, top - 1, 1)));
    assert_eq!(edge.checked_grown(1, 0), None);
    assert_eq!(Rect::checked_centered(top, 0, 2, 2), None);
    assert_eq!(
        Rect::checked_centered(0, 0, 0, 2),
        Some(Err(Empty(r(0, -1, 0, 1))))
    );
    let whole = r(i64::MIN, i64::MIN, i64::MAX, i64::MAX);
    let span = i128::from(u64::MAX);
    assert_eq!(whole.spans(), (span, span));
    assert_eq!(
        whole.wide_area(),
        u128::from(u64::MAX) * u128::from(u64::MAX)
    );
    let far = t(top, 0, 0, false);
    assert_eq!(far.wide_point(1, 0), Some((i128::from(top) + 1, 0)));
    // A point of 128 bits, as a point that it put past 64 takes it back.
    let (x, y) = far.wide_point(1, 0).unwrap();
    assert_eq!(far.inverse().wide_point(x, y), Some((1, 0)));
    assert_eq!(t(0, 0, 180, false).wide_point(i128::MIN, 0), None);
    assert_eq!(t(1, 0, 0, false).wide_point(i128::MAX, 0), None);
    assert_eq!(
        t(0, 0, 90, true).wide_point(i128::MAX, 7),
        Some((7, i128::MAX))
    );
    assert_eq!(far.checked_point(1, 0), None);
    assert_eq!(far.checked_rect(&r(0, 0, 1, 1)), None);
    assert_eq!(far.checked_moved(1, 0), None);
    assert_eq!(t(i64::MIN, 0, 0, false).checked_inverse(), None);
    assert_eq!(t(1, 0, 0, false).checked_then(&far), None);
    let tall = (i64::MIN, i64::MAX);
    let found = r(0, tall.0, 1, tall.1).facing_strip(&r(3, tall.0, 4, tall.1), 10);
    assert_eq!(found, Some((2, r(1, tall.0, 3, tall.1), span)));
}

#[test]
fn the_unit_images_are_where_the_transform_turns_the_unit_vectors() {
    for rotation in [0, 90, 180, 270] {
        for mirror in [false, true] {
            let transform = Transform::checked(7, -3, rotation, mirror).unwrap();
            let origin = transform.wide_point(0, 0).unwrap();
            let image = |x: i128, y: i128| {
                let (px, py) = transform.wide_point(x, y).unwrap();
                (px - origin.0, py - origin.1)
            };
            assert_eq!(
                transform.unit_images(),
                Ok([image(1, 0), image(0, 1)]),
                "{rotation} {mirror}"
            );
        }
    }
    let unturned = Transform {
        x: 0,
        y: 0,
        rotation: 45,
        mirror: false,
    };
    assert_eq!(unturned.unit_images(), Err(Unturned(45)));
}

#[test]
fn a_facing_gap_and_its_strip() {
    // connectivity_test.py's FacingGapTest.test_a_facing_gap_and_its_strip,
    // ported (F-1a): the gap, the strip between the facing edges within
    // their common extent, and that extent, which connectivity.py's
    // `facing_gap` made its `Facing` of; none past the space.
    assert_eq!(
        r(0, 0, 10, 10).facing_strip(&r(13, 5, 20, 20), 5),
        Some((3, r(10, 5, 13, 10), 5))
    );
    assert_eq!(r(0, 0, 10, 10).facing_strip(&r(13, 5, 20, 20), 3), None);
}

#[test]
fn the_extent_across_past_64_bits_is_pythons_int() {
    // connectivity_test.py's
    // FacingGapTest.test_the_extent_across_past_64_bits_is_pythons_int,
    // ported (F-1a): the extent across two rectangles as tall as 64 bits
    // hold is 2^64 - 1, exact.
    let tall = (i64::MIN, i64::MAX);
    let found = r(0, tall.0, 1, tall.1).facing_strip(&r(3, tall.0, 4, tall.1), 10);
    let (gap, _, across) = found.expect("they face");
    assert_eq!((gap, across), (2, (1i128 << 64) - 1));
}

// geometry_test.py's cases of `union_area`, `covered`, `Region.lying` and
// `joined`, ported (F-1b), before F-2 deleted their Python.

fn ok(rects: &[Rect]) -> impl Iterator<Item = Result<Rect, std::convert::Infallible>> + '_ {
    rects.iter().copied().map(Ok)
}

#[test]
fn the_union_area_counts_each_point_once_as_the_python_did() {
    // geometry_test.py's RectTest.test_union_area_counts_each_point_once.
    let (a, b) = (r(0, 0, 10, 10), r(5, 5, 15, 15));
    assert_eq!(union_area(&[]), Some(0));
    assert_eq!(union_area(&[a]), Some(100));
    assert_eq!(union_area(&[a, a]), Some(100));
    assert_eq!(union_area(&[a, b]), Some(175));
    assert_eq!(union_area(&[a, r(2, 2, 3, 3)]), Some(100));
    assert_eq!(union_area(&[a, r(10, 0, 20, 10)]), Some(200));
    // A cross: two bars over each other, and a third under both.
    let bars = [r(0, 4, 10, 6), r(4, 0, 6, 10), r(3, 3, 7, 7)];
    assert_eq!(union_area(&bars), Some(20 + 20 - 4 + 16 - 12));
}

#[test]
fn covered_by_fractured_or_coalesced_rects() {
    // geometry_test.py's ConductorTest.test_covered_by_fractured_or_coalesced_rects.
    let rect = r(0, 0, 100, 100);
    let covers = |rects: &[Rect]| covered(&rect, ok(rects)).unwrap_or_else(|never| match never {});
    assert!(covers(&[r(-10, -10, 110, 110)]));
    assert!(covers(&[r(0, 0, 60, 100), r(50, 0, 100, 100)]));
    assert!(!covers(&[r(0, 0, 60, 100), r(70, 0, 100, 100)]));
    assert!(!covers(&[]));
}

#[test]
fn the_part_of_a_region_that_holds_a_rectangle() {
    // geometry_test.py's ConductorTest.test_the_part_of_a_region_that_holds_a_rectangle.
    let wells = Region::new(vec![
        r(0, 0, 50, 100),
        r(50, 0, 100, 100),
        r(200, 0, 300, 100),
    ]);
    assert_eq!(wells.lying(&r(40, 10, 60, 20)), (Within::In, Some(0)));
    assert_eq!(wells.lying(&r(60, 10, 70, 20)), (Within::In, Some(0)));
    assert_eq!(wells.lying(&r(210, 10, 220, 20)), (Within::In, Some(2)));
    assert_eq!(wells.lying(&r(90, 10, 210, 20)), (Within::Across, None));
    assert_eq!(wells.lying(&r(120, 10, 130, 20)), (Within::Out, None));
}

#[test]
fn a_filled_facing_gap_is_a_join_but_an_unfilled_notch_is_not() {
    // geometry_test.py's
    // ConductorTest.test_filled_facing_gap_is_a_join_but_unfilled_notch_is_not.
    let joins = |a: &Rect, b: &Rect, rects: &[Rect]| {
        joined(a, b, ok(rects)).unwrap_or_else(|never| match never {})
    };
    let arm = r(0, 0, 1000, 200);
    let strap = r(1100, 100, 1300, 2000);
    let rail = r(0, 0, 1500, 200);
    assert!(joins(&arm, &strap, &[arm, strap, rail]));
    assert!(joins(&strap, &arm, &[arm, strap, rail]));
    assert!(!joins(&arm, &strap, &[arm, strap]));
    // The same relation rotated through 90 degrees.
    let vertical = r(0, 0, 200, 1000);
    let horizontal = r(100, 1100, 2000, 1300);
    let bridge = r(0, 0, 200, 1500);
    assert!(joins(
        &vertical,
        &horizontal,
        &[vertical, horizontal, bridge]
    ));
    assert!(!joins(&vertical, &horizontal, &[vertical, horizontal]));
}

#[test]
fn the_union_area_of_lengths_of_64_bits_is_past_64_bits() {
    // core_extension_test.py's
    // `test_rectangles_cross_by_their_attributes`' area, after review
    // (F-1b): a square 2^62 on a side is 2^124, exact. Its `covered` of two
    // rectangles is `covered_by_fractured_or_coalesced_rects`' second case;
    // its refusals of a side past 64 bits and of a tuple for a rectangle
    // were the bindings' reading of Python values.
    let side = 1 << 62;
    assert_eq!(union_area(&[r(0, 0, side, side)]), Some(1i128 << 124));
}

/// A deterministic stream of numbers, for the intervals that a test
/// generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }
}

#[test]
fn the_intervals_find_every_interval_that_reaches_into_a_span() {
    // Intervals of every length, from none to past 2^40, and spans
    // anywhere: each that starts before the span's end and ends after its
    // start is found, once.
    let mut stream = Stream(3);
    for _ in 0..200 {
        let count = stream.below(60);
        let intervals: Vec<(i128, i128)> = (0..count)
            .map(|_| {
                let lo = i128::from(stream.below(20_000) - 10_000);
                let length = match stream.below(4) {
                    0 => 0,
                    1 => i128::from(stream.below(50)),
                    2 => i128::from(stream.below(5_000)),
                    _ => 1 << (20 + stream.below(21)),
                };
                (lo, lo + length)
            })
            .collect();
        let index = Intervals::of(
            intervals
                .iter()
                .map(|&(a, b)| (i64::try_from(a).unwrap(), i64::try_from(b).unwrap())),
        );
        for _ in 0..20 {
            let lo = i128::from(stream.below(24_000) - 12_000);
            let hi = lo + i128::from(stream.below(3_000));
            let mut found = Vec::new();
            index.within(lo, hi, |k| found.push(k));
            found.sort_unstable();
            let mut unique = found.clone();
            unique.dedup();
            assert_eq!(found, unique, "found twice");
            for (k, &(a, b)) in intervals.iter().enumerate() {
                if a < hi && b > lo {
                    assert!(found.contains(&k), "{k} {a}..{b} reaches {lo}..{hi}");
                }
            }
        }
    }
}
