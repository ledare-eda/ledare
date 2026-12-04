// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of region_rects.rs: each polygon's region within a box, by the
// nonzero rule, their union, as runs carried up while they stay the same,
// and its parts; and, ignored, a benchmark of the sweeps to run in an
// optimized build.

use super::*;

/// What `polygons` cover within `box_nm`, as the sweep gives it.
fn within(polygons: &[&[(i64, i64)]], box_nm: BoxNm) -> Vec<Rect> {
    let mut shapes = Shapes::default();
    for points in polygons {
        shapes.add(points, box_nm);
    }
    shapes.union()
}

/// A comb of 194 vertices: a base 10 nm tall, 30 teeth 37 nm tall on it,
/// and a staircase of 37 steps of 1 nm up its right side, at `dx`.
fn comb(dx: i64) -> Vec<(i64, i64)> {
    let (teeth, steps, pitch, width) = (30, 37, 20, 10);
    let length = (teeth - 1) * pitch + width + steps;
    let mut points = vec![(0, 0), (length, 0)];
    for k in 1..=steps {
        points.extend([(length - k + 1, 10 + k), (length - k, 10 + k)]);
    }
    let last = (teeth - 1) * pitch;
    points.extend([(last, 10 + steps), (last, 10)]);
    for t in (0..teeth - 1).rev() {
        let x = t * pitch;
        points.extend([
            (x + width, 10),
            (x + width, 10 + steps),
            (x, 10 + steps),
            (x, 10),
        ]);
    }
    points.iter().map(|&(x, y)| (x + dx, y)).collect()
}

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
fn a_rectilinear_polygon_is_what_it_covers_within_the_box() {
    // A U across the box's top, either way round: the runs that it covers
    // within the box, carried up.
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
    let found = within(&[&u], box_nm);
    let mut reversed = u.to_vec();
    reversed.reverse();
    assert_eq!(within(&[&reversed], box_nm), found);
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
    assert_eq!(within(&[&stairs], (0, 0, 1, 1)), [rect(0, 0, 1, 1)]);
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
    assert_eq!(within(&[&comb], (0, 0, 1, 1)), [rect(0, 0, 1, 1)]);
    // Its box only touching the box: nothing.
    assert_eq!(
        within(&[&[(0, 0), (5, 0), (0, 3)]], (5, 0, 9, 9)),
        Vec::<Rect>::new()
    );
}

#[test]
fn a_polygon_covers_what_it_winds_other_than_zero() {
    let square = [(0, 0), (10, 0), (10, 10), (0, 10)];
    let box_nm = (-5, -5, 30, 30);
    let solid = [rect(0, 0, 10, 10)];
    // Traced twice, as KLayout and Magic read it: solid metal, where the
    // even-odd rule would leave it out.
    let twice: Vec<(i64, i64)> = square.iter().chain(&square).copied().collect();
    assert_eq!(within(&[&twice], box_nm), solid);
    // Drawn clockwise, alone or over one drawn anticlockwise: metal, no
    // overlap cancelled.
    let mut clockwise = square.to_vec();
    clockwise.reverse();
    assert_eq!(within(&[&clockwise], box_nm), solid);
    let shifted = [(5, 5), (20, 5), (20, 20), (5, 20)];
    assert_eq!(
        within(&[&clockwise, &shifted], box_nm),
        within(&[&square, &shifted], box_nm)
    );
    // A keyhole: an outer contour and, through a slit, an inner one wound
    // the other way, which leaves the hole open.
    let keyhole = [
        (0, 0),
        (30, 0),
        (30, 30),
        (0, 30),
        (0, 15),
        (10, 15),
        (10, 20),
        (20, 20),
        (20, 10),
        (10, 10),
        (10, 15),
        (0, 15),
    ];
    let found = within(&[&keyhole], box_nm);
    for (x, y) in [(15, 15), (12, 18), (19, 11)] {
        assert_eq!(holding(&found, x, y), 0, "the hole at ({x}, {y})");
    }
    for (x, y) in [(5, 5), (25, 25), (5, 16), (15, 25), (15, 5)] {
        assert_eq!(holding(&found, x, y), 1, "the ring at ({x}, {y})");
    }
    let area: i64 = found.iter().map(|r| (r.x1 - r.x0) * (r.y1 - r.y0)).sum();
    assert_eq!(area, 30 * 30 - 10 * 10);
}

#[test]
fn no_polygon_cancels_another() {
    // The review's two squares wound against each other and joined by a
    // bridge traced there and back, of no area in all, and a square of its
    // own over the one wound clockwise: both squares are metal, whichever
    // way the joined boundary runs, as KLayout reads them.
    let box_nm = (-1, -1, 20, 20);
    let lobes = [
        (4, 0),
        (4, 4),
        (0, 4),
        (0, 0),
        (4, 0),
        (8, 0),
        (8, 4),
        (12, 4),
        (12, 0),
        (8, 0),
    ];
    let mut reversed = lobes.to_vec();
    reversed.reverse();
    let right = [(8, 0), (12, 0), (12, 4), (8, 4)];
    let expected = [rect(0, 0, 4, 4), rect(8, 0, 12, 4)];
    assert_eq!(within(&[&lobes, &right], box_nm), expected);
    assert_eq!(within(&[&reversed, &right], box_nm), expected);
    assert_eq!(within(&[&lobes], box_nm), expected);
    // A figure eight whose loops are unequal and wound against each other,
    // over a third square that the clockwise loop overlaps: each loop and
    // the square.
    let eight = [
        (6, 0),
        (6, 6),
        (0, 6),
        (0, 0),
        (6, 0),
        (10, 0),
        (10, 3),
        (14, 3),
        (14, 0),
        (10, 0),
    ];
    let third = [(12, 1), (18, 1), (18, 5), (12, 5)];
    let found = within(&[&eight, &third], box_nm);
    for x in -1..20 {
        for y in -1..20 {
            let covered = (0..6).contains(&x) && (0..6).contains(&y)
                || (10..14).contains(&x) && (0..3).contains(&y)
                || (12..18).contains(&x) && (1..5).contains(&y);
            assert_eq!(holding(&found, x, y), usize::from(covered), "({x}, {y})");
        }
    }
}

#[test]
fn a_polygon_with_nothing_left_in_the_box_gives_nothing() {
    // Wholly left of the box, or right, below or above it: nothing, and the
    // union ends.
    let box_nm = (0, 0, 10, 10);
    for points in [
        [(-10, 1), (-5, 1), (-5, 9), (-10, 9)],
        [(11, 1), (16, 1), (16, 8), (11, 8)],
        [(1, -16), (8, -16), (8, -11), (1, -11)],
        [(1, 11), (8, 11), (8, 16), (1, 16)],
    ] {
        assert_eq!(within(&[&points], box_nm), Vec::<Rect>::new(), "{points:?}");
    }
    // Beside one that is in it.
    let left = [(-10, 1), (-5, 1), (-5, 9), (-10, 9)];
    let inside = [(2, 2), (4, 2), (4, 4), (2, 4)];
    assert_eq!(within(&[&left, &inside], box_nm), [rect(2, 2, 4, 4)]);
}

#[test]
fn banks_of_wires_half_a_pitch_apart_meet_at_a_row() {
    // The review's two banks: wires 500 nm wide at a pitch of 1 um below a
    // row, and wires offset half a pitch above it: each wire a rectangle.
    let n = 8000;
    let mut wires: Vec<Rect> = (0..n)
        .map(|i| rect(1000 * i, 0, 1000 * i + 500, 10_000))
        .collect();
    wires.extend((0..n).map(|i| rect(1000 * i + 500, 10_000, 1000 * i + 1000, 20_000)));
    let found = union(&wires);
    let mut expected = wires.clone();
    expected.sort_unstable_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    assert_eq!(found, expected);
}

#[test]
fn combs_with_a_staircase_side_are_what_they_cover() {
    // A comb of 194 vertices, whose slabs cut its teeth at each step of its
    // staircase: what it covers, cell by cell, as runs carried up, a
    // rectangle for its base, each tooth and each step; and 2,000 of them
    // apart, as many each.
    let one = comb(0);
    assert_eq!(one.len(), 194);
    let box_nm = (-5, -5, 700, 60);
    let found = within(&[&one], box_nm);
    // Whether the comb covers the cell at (x, y), by its shape.
    let covers = |x: i64, y: i64| {
        (0..627).contains(&x)
            && ((0..10).contains(&y)
                || (10..47).contains(&y)
                    && (x % 20 < 10 && x < 580 || x >= 580 && x < 627 - (y - 10)))
    };
    for x in -5..700 {
        for y in -5..60 {
            assert_eq!(
                holding(&found, x, y),
                usize::from(covers(x, y)),
                "({x}, {y})"
            );
        }
    }
    assert_eq!(found.len(), 1 + 29 + 37);
    let combs: Vec<Vec<(i64, i64)>> = (0..2000).map(|k| comb(1000 * k)).collect();
    let refs: Vec<&[(i64, i64)]> = combs.iter().map(Vec::as_slice).collect();
    assert_eq!(
        within(&refs, (0, 0, 2_000_000, 100)).len(),
        2000 * found.len()
    );
}

/// The review's comb of 198 vertices: 48 teeth 2 nm tall and 1 nm wide on a
/// base 1 nm tall, at `dx`.
fn uniform_comb(dx: i64) -> Vec<(i64, i64)> {
    let n = 49;
    let mut points = vec![
        (0, 0),
        (2 * n, 0),
        (2 * n, 3),
        (2 * n - 1, 3),
        (2 * n - 1, 1),
    ];
    for j in (1..n).rev() {
        points.extend([(2 * j, 1), (2 * j, 3), (2 * j - 1, 3), (2 * j - 1, 1)]);
    }
    points.push((0, 1));
    points.iter().map(|&(x, y)| (x + dx, y)).collect()
}

/// The process's peak resident memory in MiB, of Linux's /proc.
fn peak_mib() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    (status.lines())
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| {
            rest.trim()
                .trim_end_matches(" kB")
                .trim()
                .parse::<f64>()
                .ok()
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

#[test]
#[ignore = "a benchmark, to run in an optimized build: bazel test -c opt \
            //ledare/toolbox/fill:fill_rust_test --test_arg=--ignored \
            --test_arg=region_rects --test_output=all"]
fn bench_region_rects() {
    // Each case's polygons, made first; then timed, each polygon's own
    // region and the union.
    let time = |what: &str, polygons: Vec<Vec<(i64, i64)>>, box_nm: BoxNm| {
        let started = std::time::Instant::now();
        let mut shapes = Shapes::default();
        for points in &polygons {
            shapes.add(points, box_nm);
        }
        let added = started.elapsed();
        let found = shapes.union();
        println!(
            "{what}: {} polygons, {} rectangles, {:?} in all, {added:?} of it their own \
             regions, peak {:.0} MiB",
            polygons.len(),
            found.len(),
            started.elapsed(),
            peak_mib()
        );
    };
    let of = |r: Rect| vec![(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    let n = 32_000;
    let banks: Vec<Vec<(i64, i64)>> = (0..n)
        .map(|i| of(rect(1000 * i, 0, 1000 * i + 500, 10_000)))
        .chain((0..n).map(|i| of(rect(1000 * i + 500, 10_000, 1000 * i + 1000, 20_000))))
        .collect();
    time(
        "32,000 wires a bank, half a pitch apart",
        banks,
        (0, 0, 32_000_000, 20_000),
    );
    let staggered: Vec<Vec<(i64, i64)>> = (0..2000)
        .map(|i| of(rect(1000 * i, 5 * i, 1000 * i + 400, 40_000)))
        .collect();
    time(
        "2,000 staggered wires",
        staggered,
        (0, 0, 2_000_000, 40_000),
    );
    for (what, count) in [("2,000 combs", 2000), ("20,000 combs", 20_000)] {
        let combs = (0..count).map(|k| comb(1000 * k)).collect();
        time(what, combs, (0, 0, 1000 * count, 100));
    }
    // 20,000 combs over each other, each 1 nm right of the one before:
    // one cluster, as wide as all.
    let combs = (0..20_000).map(comb).collect();
    time("20,000 combs over each other", combs, (0, 0, 30_000, 100));
    // The review's: 19,999 combs of 198 vertices and a rectangle across all
    // of them, one cluster.
    let frame = (-5, -5, 300_000_000, 10_000_000);
    let mut combs: Vec<Vec<(i64, i64)>> = (0..19_999)
        .map(|k| {
            (uniform_comb(1000 * k).into_iter())
                .map(|(x, y)| (5 * x, 5 * y))
                .collect()
        })
        .collect();
    combs.push(of(rect(0, 500, 100_000_000, 505)));
    time(
        "19,999 combs of 198 vertices and a rectangle across them",
        combs,
        frame,
    );
    // The review's: 20,000 combs of 194 vertices, each 20,000 times as wide,
    // each 1 nm right of and above the one before, one cluster.
    let combs = (0..20_000)
        .map(|k| {
            (comb(0).into_iter())
                .map(|(x, y)| (5 * (20_000 * x + k), 5 * (y + k)))
                .collect()
        })
        .collect();
    time("20,000 wide combs, staggered in x and y", combs, frame);
    // The review's probe of mixed signs: 10,000 boundaries, each a column
    // traced twice anticlockwise and one beside it twice clockwise, and
    // 10,000 strips across all.
    let n = 10_000;
    let mut polygons = Vec::new();
    for i in 0..n {
        let x = 10 * i;
        let left = [(x + 5, 0), (x + 5, 10 * n), (x, 10 * n), (x, 0)];
        let right = [(x + 5, 0), (x + 5, 10 * n), (x + 10, 10 * n), (x + 10, 0)];
        polygons.push(
            left.into_iter()
                .chain(left)
                .chain(right)
                .chain(right)
                .collect(),
        );
        polygons.push(of(rect(0, 10 * i, 10 * n, 10 * i + 5)));
    }
    time(
        "10,000 columns wound both ways and 10,000 strips",
        polygons,
        (0, 0, 10 * n, 10 * n),
    );
    // 20,000 staircases of 199 vertices, every one over the same place.
    let m = 98;
    let mut stairs = vec![(0, 0), (m, 0)];
    for i in 1..=m {
        stairs.extend([(m - i + 1, i), (m - i, i)]);
    }
    stairs.push((0, m));
    let staircases = (0..20_000)
        .map(|k| stairs.iter().map(|&(x, y)| (x + k % 7, y)).collect())
        .collect();
    time(
        "20,000 staircases of 199 vertices, overlapping",
        staircases,
        (0, 0, 200, 200),
    );
}
