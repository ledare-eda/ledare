// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays' rule's raster: the filters at the edge and against every
//! window, the labels and their order, the closing's joins, grid and
//! clusters, the narrow parts and the cores, on small cases that SciPy
//! answered, and on random masks and arrays of cuts, drawn from their seeds
//! (`py_random`): the masks' labels and filters held to their definitions,
//! and the closings to what a closing holds, their clusters' narrow parts
//! and cores to their definitions, reaching each outcome.

use std::collections::BTreeMap;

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
    // Two cuts whose grown squares meet only at a corner stay apart; a
    // third that each faces across twice the half joins them; and a row
    // joins across 0.4 um but not across 0.42.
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
    // 19,019 by 52,579, refused; and a count past 128 bits, refused too.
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
    // Two cuts 1,000 nm apart, closed by 1 nm below 0, a filter of no size,
    // refused, and by 3,000 nm below 0, whose raster would have fewer than
    // no squares; by 0, a closing that joins nothing. array_rule_tests.rs
    // holds the refusal's words.
    let cuts = [rect(0, 0, 200, 200), rect(1200, 0, 1400, 200)];
    assert_eq!(closing(&cuts, -1, &[]), Err(Refused::BelowZero));
    assert_eq!(closing(&cuts, -3000, &[]), Err(Refused::BelowZero));
    assert_eq!(closed(&cuts, 0), Ok(vec![0, 1]));
}

#[test]
fn a_negative_half_is_refused_before_its_dimensions_are_counted() {
    // With half=-10,000 and step=gcd(10,000, 1)=1, both dimensions
    // computed from this unit cut would be 1 + 4*(-10,000) = -39,999.
    // Their product is 1,599,920,001 > MOST_SQUARES, but negative dimensions
    // do not count squares: the invalid half must win over that limit.
    assert_eq!(
        closing(&[rect(0, 0, 1, 1)], -10_000, &[]),
        Err(Refused::BelowZero)
    );
}

#[test]
#[should_panic(expected = "cuts to close")]
fn closing_needs_at_least_one_cut() {
    let _ = closing(&[], HALF, &[]);
}

/// A dumbbell: two squares 12 across, 4 apart along x, joined by a neck 3
/// wide.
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
    // The neck, 3 squares across and 4 along, is narrower than 4 squares,
    // not than 3 or than 6, along which its edges don't face; and so either
    // way round; a square, of no width.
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
    // window's half: the whole up to a window of 3, the squares without the
    // neck up to 11, none at 13; and whether it keeps any square of a
    // range.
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

/// Labels by their definition: two squares that aren't 0 are of one cluster
/// where a path of such squares, each beside the next along x or y, joins
/// them, and the clusters count from 1 in the order of their first squares
/// in C order, by x and then y. Each square starts with its own place in
/// that order, and takes the least that a neighbour of its cluster holds
/// until none changes, so that each holds its cluster's first square; the
/// clusters are then numbered by those squares' order.
fn labels_by_definition(mask: &Grid<u8>) -> (Grid<u32>, u32) {
    let (w, h) = (mask.width(), mask.height());
    let place = |x: usize, y: usize| x * h + y;
    let mut least: Vec<Option<usize>> = (0..w * h)
        .map(|i| (mask.get(i / h, i % h) != 0).then_some(i))
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for x in 0..w {
            for y in 0..h {
                let Some(here) = least[place(x, y)] else {
                    continue;
                };
                let beside = [
                    (x > 0).then(|| place(x - 1, y)),
                    (x + 1 < w).then(|| place(x + 1, y)),
                    (y > 0).then(|| place(x, y - 1)),
                    (y + 1 < h).then(|| place(x, y + 1)),
                ];
                let found = beside
                    .into_iter()
                    .flatten()
                    .filter_map(|i| least[i])
                    .fold(here, usize::min);
                if found < here {
                    least[place(x, y)] = Some(found);
                    changed = true;
                }
            }
        }
    }
    let mut firsts: Vec<usize> = least.iter().flatten().copied().collect();
    firsts.sort_unstable();
    firsts.dedup();
    let mut labels = Grid::new(w, h);
    for x in 0..w {
        for y in 0..h {
            if let Some(first) = least[place(x, y)] {
                let rank = firsts.binary_search(&first).expect("a first square");
                labels.set(x, y, u32::try_from(rank + 1).expect("a label"));
            }
        }
    }
    (labels, u32::try_from(firsts.len()).expect("a count"))
}

#[test]
fn random_masks_label_and_filter_by_their_definitions() {
    // 500 masks of up to 30 by 30 squares, each square a value from 1 to
    // 255 or 0, drawn from seed 3: their labels are the clusters that their
    // definition gives (`labels_by_definition`), and their filters the
    // extreme of every window (`every_window`).
    let mut rng = Random::new(3);
    let mut clusters = 0;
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
        let found = label(&mask);
        assert_eq!(found, labels_by_definition(&mask), "{:?}", rows(&mask));
        clusters += found.1;
        for size in [3, 7] {
            for axis in [0, 1] {
                assert_eq!(
                    minimum_filter1d(&mask, size, axis),
                    every_window(&mask, size, axis, true)
                );
                assert_eq!(
                    maximum_filter1d(&mask, size, axis),
                    every_window(&mask, size, axis, false)
                );
            }
        }
    }
    // The masks hold clusters, so that the labels are compared where they
    // number some.
    assert!(clusters > 0);
}

/// How many of `grid`'s squares from (x0, y0) up to (x1, y1) aren't 0,
/// by a table of the counts below and left of each corner.
struct Counted {
    height: usize,
    below: Vec<usize>,
}

impl Counted {
    fn of(grid: &Grid<u8>) -> Counted {
        let (w, h) = (grid.width(), grid.height());
        // below[x * (h + 1) + y]: the squares that aren't 0 left of x and
        // below y.
        let mut below = vec![0; (w + 1) * (h + 1)];
        for x in 0..w {
            for y in 0..h {
                below[(x + 1) * (h + 1) + y + 1] = usize::from(grid.get(x, y) != 0)
                    + below[x * (h + 1) + y + 1]
                    + below[(x + 1) * (h + 1) + y]
                    - below[x * (h + 1) + y];
            }
        }
        Counted { height: h, below }
    }

    fn within(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> usize {
        let at = |x: usize, y: usize| self.below[x * (self.height + 1) + y];
        at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0)
    }
}

/// A cluster's cores by their definition: the squares that a square window
/// `2 * k + 1` squares across, wholly within the grid and wholly within the
/// cluster, covers, wherever it stands.
fn cores_by_definition(mask: &Grid<u8>, k: usize) -> Grid<u8> {
    let (w, h) = (mask.width(), mask.height());
    let side = 2 * k + 1;
    let inside = Counted::of(mask);
    // Where a whole window's bottom-left square stands.
    let mut whole = Grid::new(w, h);
    for x in 0..w.saturating_sub(side - 1) {
        for y in 0..h.saturating_sub(side - 1) {
            if inside.within(x, y, x + side, y + side) == side * side {
                whole.set(x, y, 1);
            }
        }
    }
    // A square is covered where a whole window's bottom-left square stands
    // fewer than `side` squares below and left of it, or at it.
    let windows = Counted::of(&whole);
    let mut kept = Grid::new(w, h);
    for x in 0..w {
        for y in 0..h {
            let (x0, y0) = ((x + 1).saturating_sub(side), (y + 1).saturating_sub(side));
            if windows.within(x0, y0, x + 1, y + 1) > 0 {
                kept.set(x, y, 1);
            }
        }
    }
    kept
}

/// Whether a cluster has a part narrower than `width` squares by its
/// definition, along y or along x: a line between squares where its inside
/// starts and another, fewer than `width` squares on, where it ends, both
/// along `width` lines side by side or more.
fn narrow_by_definition(mask: &Grid<bool>, width: i64) -> bool {
    let along = |w: usize, h: usize, inside: &dyn Fn(usize, usize) -> bool| {
        // Inside, where a square stands on the grid and in the cluster;
        // `at` is the line between squares at - 1 and at.
        let inside_at = |x: usize, at: i64| at >= 0 && (at as usize) < h && inside(x, at as usize);
        // Each line's pairs of a start and an end fewer than `width` on,
        // with the lines along which both stand.
        let mut pairs: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for x in 0..w {
            let starts = (0..=h as i64).filter(|&at| inside_at(x, at) && !inside_at(x, at - 1));
            for low in starts {
                for high in low + 1..low + width {
                    if inside_at(x, high - 1) && !inside_at(x, high) {
                        pairs.entry((low, high)).or_default().push(x);
                    }
                }
            }
        }
        pairs.values().any(|lines| {
            // `width` lines side by side, each after the one before.
            lines
                .windows(width as usize)
                .any(|run| run[run.len() - 1] - run[0] + 1 == run.len())
        })
    };
    let (w, h) = (mask.width(), mask.height());
    along(w, h, &|x, y| mask.get(x, y)) || along(h, w, &|x, y| mask.get(y, x))
}

#[test]
fn random_arrays_close_with_each_outcome() {
    // 100 arrays of cuts 0.24 um across, one or two of up to 6 by 6, some
    // with cuts missing, drawn from seed 4, closed by half 0.2 um with the
    // lengths 0.9 and 1.86 um. A closing holds what it closes, so each
    // cut's squares are all of its own cluster; each cluster's narrow parts
    // at 1.86 and 0.5 um, and its cores by 0.9 um, are what their
    // definitions give (`narrow_by_definition`, `cores_by_definition`); and
    // the cases reach each outcome of what the rule reads of a cluster, so
    // that each is read both ways: cuts closed into one cluster and into
    // several, a cluster with a part narrower than one of the widths and
    // one without, and a cut of a cluster that its cores meet and one that
    // they don't.
    let mut rng = Random::new(4);
    let (mut into_one, mut into_several) = (false, false);
    let mut narrows = [false; 2];
    let mut cores = [false; 2];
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
        let labels = &closing.labels;
        for (r, &of) in rects.iter().zip(&closing.of) {
            let (xs, ys) = closing.squares(r);
            for x in xs {
                for y in ys.clone() {
                    assert_eq!(labels.get(x, y) as usize, of + 1, "{r:?}");
                }
            }
        }
        let count = labels.cells().iter().copied().max().unwrap_or(0);
        if rects.len() > 1 {
            into_one |= count == 1;
            into_several |= count > 1;
        }
        for cluster in 1..=count {
            let mask = labels.map(|v| v == cluster);
            for width in [1860 / closing.step, 500 / closing.step] {
                let width = i64::try_from(width).expect("a width of the grid");
                let found = narrow(&mask, width);
                assert_eq!(found, narrow_by_definition(&mask, width), "{width}");
                narrows[usize::from(found)] = true;
            }
            let k = (900 / closing.step) as usize;
            let kept = opened(&mask.map(u8::from), k);
            assert_eq!(kept, cores_by_definition(&mask.map(u8::from), k));
            let own = rects
                .iter()
                .zip(&closing.of)
                .filter(|&(_, &of)| of + 1 == cluster as usize);
            for (r, _) in own {
                cores[usize::from(any_of(&kept, &closing.squares(r)))] = true;
            }
        }
    }
    assert!(into_one && into_several);
    assert_eq!(narrows, [true, true]);
    assert_eq!(cores, [true, true]);
}

#[test]
fn closing_keeps_its_origin_past_64_bits_and_uses_the_shared_grid() {
    // Two cuts at the left edge of 64 bits, whose closing's margin passes
    // it: the grid's origin twice the half left of and below the cuts,
    // past 64 bits, its step the greatest common divisor of the half and of
    // the edges' offsets from the origin, 20 nm, and the cuts, 0.26 um
    // apart, more than twice the half, apart.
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
