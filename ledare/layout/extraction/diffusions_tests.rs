// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The regions as gdstk's booleans give their polygons, and the diffusions'
//! figures as extraction.py's `_diffusions` gives them.

use std::collections::HashMap;

use crate::diffusions::{Failure, Shapes, diffusions, shapes};
use crate::regions::{Box4, Region, rectangles};

#[test]
fn a_rectilinear_polygon_is_its_rectangles() {
    // An L, anticlockwise, and the same clockwise.
    let l = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 3), (0, 3)];
    assert_eq!(
        rectangles(&l).expect("rectilinear"),
        [(0, 0, 4, 1), (0, 1, 1, 3)]
    );
    let mut reversed = l;
    reversed.reverse();
    assert_eq!(rectangles(&reversed).expect("rectilinear").len(), 2);
    assert!(rectangles(&[(0, 0), (2, 1), (0, 2)]).is_err());
}

#[test]
fn pieces_that_share_an_edge_are_one_and_a_corner_two() {
    let joined = Region::of_rects(&[(0, 0, 2, 2), (2, 0, 4, 1), (0, 2, 1, 3)]);
    let pieces = joined.components();
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].bounding_box(), (0, 0, 4, 3));
    assert_eq!(pieces[0].area(), 4 + 2 + 1);
    let cornered = Region::of_rects(&[(0, 0, 1, 1), (1, 1, 2, 2)]);
    assert_eq!(cornered.components().len(), 2);
}

#[test]
fn a_boolean_is_its_slabs() {
    let diffusion = Region::of_rects(&[(0, 0, 10, 4)]);
    let poly = Region::of_rects(&[(3, -1, 5, 5), (7, -1, 8, 5)]);
    let channels = diffusion.intersection(&poly).components();
    assert_eq!(
        channels
            .iter()
            .map(|c| c.bounding_box())
            .collect::<Vec<_>>(),
        [(3, 0, 5, 4), (7, 0, 8, 4)]
    );
    let regions = diffusion.difference(&poly).components();
    assert_eq!(
        regions.iter().map(|c| c.bounding_box()).collect::<Vec<_>>(),
        [(0, 0, 3, 4), (5, 0, 7, 4), (8, 0, 10, 4)]
    );
    assert_eq!(diffusion.union(&poly).components().len(), 1);
    assert_eq!(diffusion.clipped((2, 1, 4, 9)), [(2, 1, 4, 4)]);
    // A ring is one piece, its hole in it.
    let ring = Region::of_rects(&[(0, 0, 3, 3)]).difference(&Region::of_rects(&[(1, 1, 2, 2)]));
    let pieces = ring.components();
    assert_eq!((pieces.len(), pieces[0].area()), (1, 8));
    assert!(!pieces[0].contains((1.5, 1.5)));
    assert!(pieces[0].contains((0.5, 1.5)));
}

/// The diffusions' shapes of `layers`, each a rectangle in nm.
fn drawn(layers: &[(&'static str, &[Box4])]) -> Shapes {
    (layers.iter())
        .map(|&(name, boxes)| {
            let polygons = (boxes.iter())
                .map(|&(x0, y0, x1, y1)| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
                .collect();
            (name, polygons)
        })
        .collect()
}

/// The figures of the transistor at `at` of `shapes`.
fn figured(shapes: &Shapes, at: (i64, i64)) -> crate::diffusions::Diffusion {
    let found = diffusions(shapes, &[("X0".to_string(), at.0, at.1)]).expect("figured");
    found[0].1
}

#[test]
fn a_hole_is_read_whole_however_its_diffusion_is_drawn() {
    // The review's case: a 5 by 2 µm diffusion with a hole right of its
    // gate, drawn as four rectangles, which gdstk's union linked into its
    // outline along y = 1000, across the gate, so that Python read its
    // channel as two of 1 µm (nrd 1.41991 and nrs 0.72836, against the
    // slabs' 0.79687 and 0.575257). The slabs read it as one polygon drawn
    // round the hole reads, the keyhole of the parity's fixtures, whose
    // figures were Python's (python_cases_tests.rs's recorded case of
    // diffusion_parity_test's).
    let poly: &[Box4] = &[(1400, -300, 1600, 2100)];
    let cuts: &[Box4] = &[(500, 200, 720, 420), (3000, 200, 3220, 420)];
    let rectangles = drawn(&[
        (
            "diff",
            &[
                (0, 0, 5000, 700),
                (0, 1000, 5000, 2000),
                (0, 700, 2200, 1000),
                (3200, 700, 5000, 1000),
            ],
        ),
        ("poly", poly),
        ("contact", cuts),
    ]);
    let mut keyhole = drawn(&[("poly", poly), ("contact", cuts)]);
    keyhole.insert(
        "diff",
        vec![vec![
            (0, 0),
            (5000, 0),
            (5000, 2000),
            (0, 2000),
            (0, 1000),
            (3200, 1000),
            (3200, 700),
            (2200, 700),
            (2200, 1000),
            (0, 1000),
        ]],
    );
    let whole = figured(&keyhole, (1400, 0));
    assert_eq!(figured(&rectangles, (1400, 0)), whole);
    assert_eq!((whole.sa_nm, whole.sb_nm), (1400, 600));
    assert!(
        (whole.nrd - 0.79687).abs() < 1e-5 && (whole.nrs - 0.575257).abs() < 1e-6,
        "{whole:?}"
    );
}

#[test]
fn a_depth_of_zero_raises_as_python_divides_by_it() {
    // The review's case: a contacted 1 nm² source, which the area's filter
    // leaves no depth of; Python raised ZeroDivisionError.
    let found = diffusions(
        &drawn(&[
            ("diff", &[(1400, 0, 4000, 2000), (1399, 0, 1400, 1)]),
            ("poly", &[(1400, -300, 1600, 2100)]),
            (
                "contact",
                &[
                    (1399, 0, 1400, 1),
                    (500, 200, 720, 420),
                    (3000, 200, 3220, 420),
                ],
            ),
        ]),
        &[("X0".to_string(), 1400, 0)],
    );
    assert_eq!(
        found,
        Err(Failure::Raised(
            "ZeroDivisionError".to_string(),
            "division by zero".to_string()
        ))
    );
}

#[test]
fn shapes_of_another_unit_than_a_nm_are_refused() {
    let layers = HashMap::from([("diff", (65, 0))]);
    let mut library = crate::flat_tests::library(vec![(
        "top",
        vec![crate::flat_tests::square(65, 0, 0, 100)],
    )]);
    let read = shapes(&library, &layers, "flat.gds").expect("of 1 nm");
    assert_eq!(read["diff"], [vec![(0, 0), (100, 0), (100, 100), (0, 100)]]);
    library.units.metres_per_database_unit = crate::flat_tests::real_of(1e-8);
    library.units.user_units_per_database_unit = crate::flat_tests::real_of(1e-2);
    assert_eq!(
        shapes(&library, &layers, "flat.gds"),
        Err(Failure::Raised(
            "refused".to_string(),
            "flat.gds is of 0.00000001 m and 0.01 user units a unit, where the extraction reads \
             a GDS of 1 nm in µm, as Ledare writes one"
                .to_string()
        ))
    );
}

/// Each stretch of a width from 0 to `width` that none of `cuts` (d,
/// start, end) covers: its length, and the distance to the nearer of the
/// cuts beside it, within the width or beyond it, which feed it
/// (extraction_test.py's `_stretches`).
fn stretches(cuts: &[(f64, i64, i64)], width: i64) -> Vec<(i64, i64)> {
    let mut edges: Vec<i64> = [0, width]
        .into_iter()
        .chain(cuts.iter().flat_map(|&(_, s, e)| [s, e]))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let covered: Vec<(i64, i64)> = (edges.windows(2))
        .map(|p| (p[0], p[1]))
        .filter(|&(s, e)| cuts.iter().any(|&(_, c0, c1)| c0 <= s && c1 >= e))
        .collect();
    (edges.windows(2))
        .map(|p| (p[0], p[1]))
        .filter(|&(s, e)| s >= 0 && e <= width && !covered.contains(&(s, e)))
        .map(|(s, e)| {
            let near = (covered.iter())
                .filter(|&&(_, c1)| c1 <= s)
                .map(|&(_, c1)| s - c1)
                .chain(
                    covered
                        .iter()
                        .filter(|&&(c0, _)| c0 >= e)
                        .map(|&(c0, _)| c0 - e),
                )
                .min()
                .expect("a stretch is fed from a side");
            (e - s, near)
        })
        .collect()
}

/// Cuts of a piece of diffusion: each its distance, its start and its end.
type Cuts = Vec<(f64, i64, i64)>;

const WIDTH: i64 = 1000;
const DEPTH: f64 = 800.0;
const SIZE: i64 = 170;

/// The squares of `cuts` over the fixtures' width and depth.
fn squares(cuts: &[(f64, i64, i64)]) -> f64 {
    crate::diffusions::strips_of(cuts, 0, WIDTH, DEPTH).expect("squares") / (WIDTH * WIDTH) as f64
}

/// What moving a cut of `cuts` 1 nm along the width, to `moved`, may move
/// the squares by: each of the cut's two ends exchanges, between a cut's
/// distance and the stretch beside it's potential, at most the largest
/// distance and g (g + x) / D of the stretches beside, and as much again
/// for the potentials that feed the stretches nearby.
fn bound(cuts: &[(f64, i64, i64)], moved: &[(f64, i64, i64)]) -> f64 {
    let largest = cuts.iter().map(|&(d, _, _)| d).fold(f64::MIN, f64::max) + 1.0;
    let stretched = ([cuts, moved].iter())
        .flat_map(|c| stretches(c, WIDTH))
        .map(|(g, x)| g * (g + x))
        .max()
        .unwrap_or(0);
    4.0 * (largest + stretched as f64 / DEPTH) / (WIDTH * WIDTH) as f64
}

/// A generator of the cases, xorshift64*, of a seed of its own.
struct Draw(u64);

impl Draw {
    /// A number of `low..high` by `step`, from `low`.
    fn range(&mut self, low: i64, high: i64, step: i64) -> i64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let drawn = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        let count = (high - low + step - 1) / step;
        low + (drawn % count as u64) as i64 * step
    }
}

#[test]
fn a_cut_moved_a_nanometre_moves_the_squares_a_bounded_amount() {
    // `_strips` moves continuously as any cut moves, within the width,
    // across its ends and beyond them, by 1 nm: along the channel's length,
    // by at most that nanometre of every point's potential, W in all; along
    // the width, by at most `bound`. A jump doesn't shrink with the step, as
    // these do (extraction_test.py's StripsTest, in the recorded cases too).
    let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
    for case in 0..300 {
        let cuts: Vec<(f64, i64, i64)> = (0..draw.range(1, 5, 1))
            .map(|_| {
                // Within the width, across either end, or past it.
                let start = draw.range(-WIDTH / 2, WIDTH + WIDTH / 2 - SIZE + 1, 5);
                (draw.range(55, 600, 5) as f64, start, start + SIZE)
            })
            .collect();
        let before = squares(&cuts);
        for (k, &(d, start, end)) in cuts.iter().enumerate() {
            for (moved, along) in [
                ((d + 1.0, start, end), false),
                ((d - 1.0, start, end), false),
                ((d, start + 1, end + 1), true),
                ((d, start - 1, end - 1), true),
            ] {
                let mut after = cuts.clone();
                after[k] = moved;
                // Along the length, every point's potential moves by at most
                // the nanometre, which rounding may just pass.
                let most = if along {
                    bound(&cuts, &after)
                } else {
                    1.0 / WIDTH as f64 + 1e-12
                };
                let change = (squares(&after) - before).abs();
                assert!(
                    change <= most,
                    "case {case}, cut {k} to {moved:?}: {change} > {most}"
                );
            }
        }
    }
}

#[test]
fn a_cut_moved_off_the_widths_end() {
    // A cut slid off either end of the width, a nanometre at a time, from a
    // sliver within it to past it: the stretch beside it moves as little as
    // within the width, where dropping the cut at the end would cost the
    // stretch g^3 / (4 D) at once, 0.040 squares of the 505 nm stretch.
    let other = (55.0, 505, 505 + SIZE);
    for low in [true, false] {
        let series: Vec<(Cuts, f64)> = (-3..=3)
            .rev()
            .map(|k| {
                let cut = if low {
                    (55.0, k - SIZE, k)
                } else {
                    (55.0, WIDTH - k, WIDTH - k + SIZE)
                };
                let cuts = vec![cut, other];
                let found = squares(&cuts);
                (cuts, found)
            })
            .collect();
        for pair in series.windows(2) {
            let ((before_cuts, before), (after_cuts, after)) = (&pair[0], &pair[1]);
            let change = (after - before).abs();
            assert!(
                change <= bound(before_cuts, after_cuts),
                "{after_cuts:?}: {change}"
            );
            assert!(change < 0.001, "{after_cuts:?}: {change}");
        }
    }
}
