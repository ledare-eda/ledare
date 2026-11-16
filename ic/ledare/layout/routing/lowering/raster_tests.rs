//! The array rule's raster as NumPy, SciPy and array_rule.py give it: the
//! filters at the edge and against every window, SciPy's labels and their
//! order, the closing's joins, grid and clusters, the narrow parts and the
//! cores, on small cases that SciPy answered, and on seeded random masks
//! and arrays of cuts, drawn from their seeds by Python's generator
//! (`py_random`), whose answers add up to the aggregates that the Python
//! gives on them.

use super::*;
use py_random::Random;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn grid(rows: &[&[u8]]) -> Grid<u8> {
    Grid::from_rows(&rows.iter().map(|row| row.to_vec()).collect::<Vec<_>>())
}

fn rows<T: Copy + Default>(grid: &Grid<T>) -> Vec<Vec<T>> {
    (0..grid.width())
        .map(|x| (0..grid.height()).map(|y| grid.get(x, y)).collect())
        .collect()
}

/// The filter by every window: the extreme of the squares along `axis`
/// within `size / 2` of each, a zero for each beyond the edge.
fn every_window(grid: &Grid<u8>, size: usize, axis: usize, least: bool) -> Grid<u8> {
    let half = size / 2;
    let mut out = Grid::new(grid.width(), grid.height());
    for x in 0..grid.width() {
        for y in 0..grid.height() {
            let (at, length) = if axis == 0 {
                (x, grid.width())
            } else {
                (y, grid.height())
            };
            let mut found: Option<u8> = None;
            for i in at as i64 - half as i64..=(at + half) as i64 {
                let v = if i < 0 || i >= length as i64 {
                    0
                } else if axis == 0 {
                    grid.get(i as usize, y)
                } else {
                    grid.get(x, i as usize)
                };
                found = Some(found.map_or(v, |f| if least { f.min(v) } else { f.max(v) }));
            }
            out.set(x, y, found.expect("a window"));
        }
    }
    out
}

#[test]
fn the_filters_take_zeros_beyond_the_edge() {
    // SciPy's filters of one line, along y and as a column along x: a
    // window of 3, of 5, and of 17, longer than the line.
    let line = grid(&[&[3, 1, 4, 1, 5, 9, 2, 6]]);
    let column = grid(&[&[3], &[1], &[4], &[1], &[5], &[9], &[2], &[6]]);
    for (size, least, most) in [
        (3, [0, 1, 1, 1, 1, 2, 2, 0], [3, 4, 4, 5, 9, 9, 9, 6]),
        (5, [0, 0, 1, 1, 1, 1, 0, 0], [4, 4, 5, 9, 9, 9, 9, 9]),
        (17, [0; 8], [9; 8]),
    ] {
        assert_eq!(rows(&minimum_filter1d(&line, size, 1)), [least]);
        assert_eq!(rows(&maximum_filter1d(&line, size, 1)), [most]);
        let along_x = minimum_filter1d(&column, size, 0);
        assert_eq!((0..8).map(|x| along_x.get(x, 0)).collect::<Vec<_>>(), least);
    }
    // A window of one square leaves the grid as it was.
    assert_eq!(minimum_filter1d(&line, 1, 1), line);
    assert_eq!(maximum_filter1d(&column, 1, 0), column);
}

#[test]
fn the_filters_keep_the_extreme_of_every_window() {
    let mut rng = Random::new(5);
    for _ in 0..300 {
        let (w, h) = (rng.randint(1, 12) as usize, rng.randint(1, 12) as usize);
        let mut g = Grid::new(w, h);
        for x in 0..w {
            for y in 0..h {
                g.set(x, y, rng.randint(0, 4) as u8);
            }
        }
        for size in [1, 3, 5, 7, 25] {
            for axis in [0, 1] {
                assert_eq!(
                    minimum_filter1d(&g, size, axis),
                    every_window(&g, size, axis, true)
                );
                assert_eq!(
                    maximum_filter1d(&g, size, axis),
                    every_window(&g, size, axis, false)
                );
            }
        }
    }
}

#[test]
#[should_panic(expected = "an odd size")]
fn a_window_of_an_even_size_panics() {
    minimum_filter1d(&grid(&[&[1, 0]]), 2, 1);
}

#[test]
fn clusters_join_along_x_and_y_and_count_in_c_order() {
    // SciPy's labels of a mask: squares that share an edge join, a corner
    // alone doesn't, and the clusters count from 1 in the order that a
    // scan by x and then y meets their first squares.
    let mask = grid(&[
        &[0, 0, 1, 1, 0, 0, 0, 1],
        &[1, 0, 0, 1, 0, 1, 0, 1],
        &[1, 1, 0, 0, 0, 1, 0, 0],
        &[0, 1, 1, 1, 1, 1, 0, 1],
        &[0, 0, 0, 0, 0, 0, 0, 1],
        &[1, 0, 1, 0, 1, 0, 1, 1],
    ]);
    let (labels, count) = label(&mask);
    assert_eq!(count, 7);
    assert_eq!(
        rows(&labels),
        [
            [0, 0, 1, 1, 0, 0, 0, 2],
            [3, 0, 0, 1, 0, 3, 0, 2],
            [3, 3, 0, 0, 0, 3, 0, 0],
            [0, 3, 3, 3, 3, 3, 0, 4],
            [0, 0, 0, 0, 0, 0, 0, 4],
            [5, 0, 6, 0, 7, 0, 4, 4],
        ]
    );
    // A cluster whose first square is at a lower y but a greater x counts
    // after one first met at a lower x; any value but 0 is in one.
    let (labels, count) = label(&grid(&[&[0, 0, 7], &[200, 0, 0]]));
    assert_eq!(
        (rows(&labels), count),
        (vec![vec![0, 0, 1], vec![2, 0, 0]], 2)
    );
    assert_eq!(label(&grid(&[&[0, 0], &[0, 0]])).1, 0);
    assert_eq!(label(&grid(&[&[1, 1], &[1, 1]])).1, 1);
    assert_eq!(label(&Grid::new(0, 0)).1, 0);
}

/// via1's cuts on gf180mcuD, 0.26 um, and their reach's half, 0.2 um.
const CUT: i64 = 260;
const HALF: i64 = 200;

fn cut(x: i64, y: i64) -> Rect {
    rect(x, y, x + CUT, y + CUT)
}

#[test]
fn cuts_close_across_a_gap_they_face_but_not_at_a_corner() {
    // As array_rule.py's closing finds them: two cuts whose grown squares
    // meet only at a corner stay apart; a third that each faces across
    // twice the half joins them; and a row joins across 0.4 um but not
    // across 0.42.
    let (a, b, c) = (cut(0, 0), cut(660, 660), cut(0, 660));
    for (rects, of, size, clusters) in [
        (vec![a, b], vec![0, 1], (86, 86), 2),
        (vec![a, b, c], vec![0, 0, 0], (86, 86), 1),
        (
            vec![cut(0, 0), cut(660, 0), cut(1340, 0)],
            vec![0, 0, 1],
            (120, 53),
            2,
        ),
    ] {
        let closing = closing(&rects, HALF, &[]).expect("a closing");
        assert_eq!(closing.of, of);
        assert_eq!((closing.x0, closing.y0, closing.step), (-400, -400, 20));
        assert_eq!((closing.labels.width(), closing.labels.height()), size);
        assert_eq!(closing.labels.cells().iter().max(), Some(&clusters));
        assert_eq!(closed(&rects, HALF), Ok(of));
    }
    // The grid's step divides the lengths given too, as the decks' core
    // and narrow figures.
    let closing = closing(&[cut(0, 0), cut(620, 0)], HALF, &[905, 1860]).expect("a closing");
    assert_eq!(
        (
            closing.of.clone(),
            closing.step,
            closing.labels.width(),
            closing.labels.height()
        ),
        (vec![0, 0], 5, 336, 212)
    );
    // A cut's squares, on that grid.
    assert_eq!(closing.squares(&cut(620, 0)), (204..256, 80..132));
}

#[test]
fn one_cut_closes_alone() {
    // With no half, on a grid of the cut's own size.
    let closing = closing(&[cut(-1000, 500)], 0, &[]).expect("a closing");
    assert_eq!(closing.of, [0]);
    assert_eq!(closing.step, i128::from(CUT));
    assert_eq!((closing.labels.width(), closing.labels.height()), (1, 1));
}

#[test]
fn a_raster_past_its_squares_is_refused() {
    // At the limit, 31,250 by 32,000 squares, held; a square past it,
    // 19,019 by 52,579, refused; and a count past 128 bits, refused too
    // (array_rule.py's `_squares_held`).
    assert_eq!(held(31_250, 32_000, 1), Ok(()));
    let past = Unbounded {
        width: 19_019,
        height: 52_579,
        step: 1,
    };
    assert_eq!(held(19_019, 52_579, 1), Err(past));
    assert!(held(i128::MAX, 2, 1).is_err());
    // A closing that would pass it is refused before its raster is built:
    // a cut and one far from it, closed by a half that the grid's step, 1,
    // doesn't divide.
    let far = closing(
        &[rect(0, 0, 1, 1), rect(40_000, 40_000, 40_001, 40_001)],
        3,
        &[],
    );
    assert_eq!(
        far,
        Err(Refused::Unbounded(Unbounded {
            width: 40_013,
            height: 40_013,
            step: 1
        }))
    );
}

#[test]
fn a_closing_by_a_half_below_0_is_refused() {
    // cluster_gaps_test.py's `test_a_closing_by_a_half_below_0_is_refused`,
    // the Python's answers (its words there and in array_rule_tests.rs): two
    // cuts 1,000 apart, closed by 1 nm below 0, refused, where NumPy's
    // filter of no size raised, and by 3,000 nm below 0, whose raster would
    // have fewer than no squares, where NumPy's zeros raised; by 0, a
    // closing that joins nothing.
    let cuts = [rect(0, 0, 200, 200), rect(1200, 0, 1400, 200)];
    assert_eq!(closing(&cuts, -1, &[]), Err(Refused::BelowZero));
    assert_eq!(closing(&cuts, -3000, &[]), Err(Refused::BelowZero));
    assert_eq!(closed(&cuts, 0), Ok(vec![0, 1]));
}

#[test]
#[should_panic(expected = "cuts to close")]
fn no_cuts_panic_where_the_python_raises() {
    let _ = closing(&[], HALF, &[]);
}

/// The dumbbell of array_rule.py's narrow test: two squares 12 across, 4
/// apart along x, joined by a neck 3 wide.
fn dumbbell() -> Grid<bool> {
    let mut bell = Grid::new(30, 14);
    for (xs, ys) in [(1..13, 1..13), (17..29, 1..13), (13..17, 5..8)] {
        for x in xs {
            for y in ys.clone() {
                bell.set(x, y, true);
            }
        }
    }
    bell
}

fn transposed<T: Copy + Default>(grid: &Grid<T>) -> Grid<T> {
    let mut out = Grid::new(grid.height(), grid.width());
    for x in 0..grid.width() {
        for y in 0..grid.height() {
            out.set(y, x, grid.get(x, y));
        }
    }
    out
}

#[test]
fn a_neck_is_narrow_where_its_edges_face_along_the_width() {
    // As array_rule.py's `_narrow` reads them: the neck, 3 squares across
    // and 4 along, is narrower than 4 squares, not than 3 or than 6, along
    // which its edges don't face; and so either way round; a square, of no
    // width.
    let bell = dumbbell();
    let found: Vec<bool> = [2, 3, 4, 6].map(|w| narrow(&bell, w)).to_vec();
    assert_eq!(found, [false, false, true, false]);
    let turned = transposed(&bell);
    assert_eq!([3, 4].map(|w| narrow(&turned, w)), [false, true]);
    let mut square = Grid::new(14, 14);
    for x in 1..13 {
        for y in 1..13 {
            square.set(x, y, true);
        }
    }
    assert_eq!([5, 12, 13].map(|w| narrow(&square, w)), [false; 3]);
    assert!(!narrow(&Grid::new(3, 3), 2));
}

#[test]
fn the_cores_are_what_a_square_window_keeps() {
    // How many squares of the dumbbell the cores' opening keeps, by its
    // window's half, as `_decks`' filters keep them: the whole up to a
    // window of 3, the squares without the neck up to 11, none at 13; and
    // whether it keeps any square of a range.
    let bell = dumbbell().map(u8::from);
    for (k, kept) in [(0, 300), (1, 300), (2, 288), (5, 288), (6, 0)] {
        let cores = opened(&bell, k);
        let count: usize = cores.cells().iter().map(|&v| usize::from(v)).sum();
        assert_eq!(count, kept, "{k}");
    }
    let cores = opened(&bell, 5);
    assert!(any_of(&cores, &(0..2, 0..2)));
    assert!(!any_of(&cores, &(13..17, 5..8)));
    assert!(!any_of(&cores, &(0..0, 0..14)));
}

const K: u64 = 0x9E37_79B9_7F4A_7C15;
const C: u64 = 0x632B_E59B_D9B4_E019;

/// The probe's digest of a grid: each square's value by a weight of its
/// place in C order, summed in 64 bits, as the Python sums NumPy's.
fn digest(cells: impl Iterator<Item = u64>) -> u64 {
    cells.enumerate().fold(0_u64, |h, (i, v)| {
        h.wrapping_add(v.wrapping_mul((i as u64).wrapping_mul(K).wrapping_add(C)))
    })
}

fn mixed(aggregate: u64, value: u64) -> u64 {
    aggregate.wrapping_mul(31).wrapping_add(value)
}

#[test]
fn random_masks_label_and_filter_as_scipy_does() {
    // 500 masks of up to 30 by 30 squares, each square a value from 1 to
    // 255 or 0, drawn from Python's seed 3, whose labels and filters add up
    // as SciPy's do.
    let mut rng = Random::new(3);
    let (mut aggregate, mut total) = (0_u64, 0_u32);
    for _ in 0..500 {
        let (w, h) = (rng.randint(1, 30) as usize, rng.randint(1, 30) as usize);
        let p = rng.random();
        let mut mask = Grid::new(w, h);
        for x in 0..w {
            for y in 0..h {
                if rng.random() < p {
                    mask.set(x, y, rng.randint(1, 255) as u8);
                }
            }
        }
        let (labels, count) = label(&mask);
        total += count;
        aggregate = mixed(aggregate, digest(labels.cells().iter().map(|&v| v.into())));
        for size in [3, 7] {
            for axis in [0, 1] {
                for filtered in [
                    minimum_filter1d(&mask, size, axis),
                    maximum_filter1d(&mask, size, axis),
                ] {
                    let cells = filtered.cells().iter().map(|&v| v.into());
                    aggregate = mixed(aggregate, digest(cells));
                }
            }
        }
    }
    assert_eq!((total, aggregate), (7841, 8_075_352_531_516_082_524));
}

#[test]
fn random_arrays_close_as_the_python_does() {
    // 100 arrays of cuts 0.24 um across, one or two of up to 6 by 6, some
    // with cuts missing, drawn from Python's seed 4, closed by half 0.2 um
    // with the lengths 0.9 and 1.86 um: the grid, each cut's cluster, the
    // labels, each cluster's narrow parts at 1.86 and 0.5 um and its cores
    // by 0.9 um, and the cuts that a core meets add up as array_rule.py's
    // do; and both outcomes of each are among them.
    let mut rng = Random::new(4);
    let (mut aggregate, mut clusters, mut narrows, mut cores) = (0_u64, 0, 0, 0);
    for _ in 0..100 {
        let pitch = 240 + 20 * rng.randint(3, 15);
        let missing = if rng.random() < 0.5 { 0.15 } else { 0.0 };
        let mut rects = Vec::new();
        for _ in 0..rng.randint(1, 2) {
            let (columns, rows) = (rng.randint(1, 6), rng.randint(1, 6));
            let (bx, by) = (20 * rng.randint(-100, 100), 20 * rng.randint(-100, 100));
            for i in 0..columns {
                for j in 0..rows {
                    if rng.random() < missing {
                        continue;
                    }
                    let x = bx + i * pitch + 20 * rng.randint(-1, 1);
                    let y = by + j * pitch + 20 * rng.randint(-1, 1);
                    rects.push(rect(x, y, x + 240, y + 240));
                }
            }
        }
        if rects.is_empty() {
            rects.push(rect(0, 0, 240, 240));
        }
        let closing = closing(&rects, HALF, &[900, 1860]).expect("a closing");
        let of = closing.of.iter().map(|&o| o as u64);
        for v in [closing.step, closing.x0, closing.y0]
            .map(|v| v as u64)
            .into_iter()
            .chain(of)
        {
            aggregate = mixed(aggregate, v);
        }
        let labels = &closing.labels;
        aggregate = mixed(aggregate, digest(labels.cells().iter().map(|&v| v.into())));
        let count = labels.cells().iter().copied().max().unwrap_or(0);
        for cluster in 1..=count {
            clusters += 1;
            let mask = labels.map(|v| v == cluster);
            for width in [1860 / closing.step, 500 / closing.step] {
                let width = i64::try_from(width).expect("a width of the grid");
                let found = narrow(&mask, width);
                narrows += usize::from(found);
                aggregate = mixed(aggregate, u64::from(found));
            }
            let kept = opened(&mask.map(u8::from), (900 / closing.step) as usize);
            aggregate = mixed(aggregate, digest(kept.cells().iter().map(|&v| v.into())));
            for r in &rects {
                let hit = any_of(&kept, &closing.squares(r));
                cores += usize::from(hit);
                aggregate = mixed(aggregate, u64::from(hit));
            }
        }
    }
    assert_eq!(
        (clusters, narrows, cores, aggregate),
        (144, 34, 164, 6_735_101_408_071_820_667)
    );
}

#[test]
fn a_closing_past_the_edge_of_64_bits_is_the_pythons() {
    // Two cuts at the left edge of 64 bits, whose closing's margin passes
    // it: array_rule.py's `_closing`, from a scratch run of it.
    let m = i64::MIN;
    let closing = closing(
        &[
            rect(m + 10, 0, m + 270, 260),
            rect(m + 530, 0, m + 790, 260),
        ],
        100,
        &[],
    )
    .expect("a closing");
    assert_eq!(
        (closing.x0, closing.y0, closing.step, closing.of),
        (-9_223_372_036_854_775_998, -200, 20, vec![0, 1])
    );
}

#[test]
fn two_eight_cut_blocks_join_only_across_a_facing_reach() {
    let block = |x: i64, y: i64| {
        (0..2)
            .flat_map(move |i| {
                (0..4).map(move |j| {
                    rect(
                        x + i * 520,
                        y + j * 520,
                        x + i * 520 + 260,
                        y + j * 520 + 260,
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    for (x, y, joined) in [
        (780 + 400, 0, true),
        (780 + 405, 0, false),
        (780 + 300, 1820 + 300, false),
    ] {
        let mut cuts = block(0, 0);
        cuts.extend(block(x, y));
        let labels = closed(&cuts, 200).unwrap();
        // Growth by 200 on each side bridges the facing 400-nm gap.
        // At 405 a gap remains. With 300-nm gaps on both axes, shrinking
        // removes the diagonal bridge: there is no facing row or column.
        // Each eight-cut block stays one component in every case.
        for (i, &label) in labels.iter().enumerate() {
            assert_eq!(label == labels[0], i < 8 || joined);
            if i >= 8 {
                assert_eq!(label, labels[8]);
            }
        }
    }
}
