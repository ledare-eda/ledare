// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The source's taps' kernels on shapes made up for them, and the work
//! that many taps, sources, fingers and shapes cost.
//! source_taps_fixtures_test holds the rest, on rows that the rows draw.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn reset() {
    COUNT.with(|c| c.set(0));
}

fn read() -> usize {
    COUNT.with(std::cell::Cell::get)
}

#[test]
fn taps_by_their_implants_and_wells() {
    let taps = [rect(0, 0, 10, 10), rect(20, 0, 30, 10), rect(40, 0, 50, 10)];
    let pplus = [rect(0, 0, 10, 10), rect(40, 0, 50, 10)];
    let nplus = [rect(20, 0, 30, 10)];
    let nwell = [rect(15, -5, 55, 15)];
    // The first under pplus outside a well, the second under nplus in one;
    // the third under pplus but in a well.
    assert_eq!(taps_of(&taps, &pplus, &nplus, &nwell), [0, 1]);
}

/// The nearest of a group, the first of the nearest in its order.
#[test]
fn the_nearest_tap_first_of_equals() {
    let groups = vec![vec![
        rect(100, 0, 110, 10),
        rect(-110, 0, -100, 10),
        rect(50, 0, 60, 10),
    ]];
    let found = nearest(
        &[(rect(0, 0, 10, 10), 0), (rect(80, 0, 90, 10), 0)],
        &groups,
    );
    assert_eq!(found, [2, 0]);
    let tied = vec![vec![rect(20, 0, 30, 10), rect(-20, 0, -10, 10)]];
    assert_eq!(nearest(&[(rect(0, 0, 10, 10), 0)], &tied), [0]);
    let far = vec![vec![rect(1 << 40, 0, (1 << 40) + 10, 10)]];
    assert_eq!(nearest(&[(rect(0, 0, 10, 10), 0)], &far), [0]);
    assert_eq!(nearest(&[(rect(0, 0, 10, 10), 0)], &[vec![]]), [usize::MAX]);
}

/// A row of three fingers along y in one run: each source from its gate
/// to the next gate on its side, or to the run's end.
#[test]
fn sources_between_gates() {
    let run = rect(0, 0, 1000, 100);
    let fingers = [
        (rect(100, 0, 150, 100), run, true, true),
        (rect(400, 0, 450, 100), run, true, false),
        (rect(700, 0, 750, 100), run, true, true),
    ];
    assert_eq!(
        source_edges(&fingers),
        [[0, 0, 100, 100], [450, 0, 700, 100], [450, 0, 700, 100],]
    );
}

#[test]
fn a_row_holds_its_fingers() {
    let actives = [rect(0, 0, 100, 10), rect(0, 0, 1000, 10)];
    let channels = [
        rect(10, 0, 20, 10),
        rect(500, 0, 510, 10),
        rect(2000, 0, 2010, 10),
    ];
    assert_eq!(
        partitioned(&actives, &channels),
        (vec![vec![0], vec![1]], vec![2])
    );
}

#[test]
fn a_row_drawn_again_held_to_the_drawing() {
    let drawing = Drawing::new(vec![
        (
            "diff".to_owned(),
            vec![rect(0, 0, 100, 10), rect(100, 0, 150, 10)],
        ),
        ("poly".to_owned(), vec![rect(10, -5, 20, 15)]),
    ]);
    let ok = [
        ("diff".to_owned(), rect(0, 0, 150, 10)),
        ("poly".to_owned(), rect(10, 0, 20, 10)),
    ];
    assert_eq!(drawing.held(&ok, &["diff".to_owned()]), []);
    let short = [
        ("diff".to_owned(), rect(0, 0, 100, 10)),
        ("poly".to_owned(), rect(10, 0, 30, 10)),
    ];
    assert_eq!(
        drawing.held(&short, &["diff".to_owned()]),
        [
            Wrong::Exact("diff".to_owned()),
            Wrong::Undrawn("poly".to_owned(), rect(10, 0, 30, 10)),
        ]
    );
}

/// A thousand taps, each under its own pplus: each reads the implant over
/// it, where the Python held each tap to every implant, a million.
#[test]
fn each_tap_reads_the_implants_over_it() {
    let n: i64 = 1000;
    let taps: Vec<Rect> = (0..n).map(|i| rect(i * 100, 0, i * 100 + 50, 50)).collect();
    reset();
    assert_eq!(taps_of(&taps, &taps, &[], &[]).len(), n as usize);
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// A thousand sources in a row, each with its own tap beside it, all of
/// one region: each reads the taps near it, where the Python held each to
/// every tap, a million.
#[test]
fn each_source_finds_its_nearest_tap() {
    let n: i64 = 1000;
    let taps: Vec<Rect> = (0..n)
        .map(|i| rect(i * 10_000, 200, i * 10_000 + 100, 300))
        .collect();
    let queries: Vec<(Rect, usize)> = (0..n)
        .map(|i| (rect(i * 10_000, 0, i * 10_000 + 100, 100), 0))
        .collect();
    reset();
    let found = nearest(&queries, &[taps]);
    assert!(found.iter().enumerate().all(|(i, &k)| k == i));
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// A thousand recorded rows, each holding its own finger: each finger is
/// held to the rows that meet it, where the Python held each row to every
/// finger left, half a million.
#[test]
fn each_row_reads_its_own_fingers() {
    let n: i64 = 1000;
    let actives: Vec<Rect> = (0..n)
        .map(|i| rect(i * 1000, 0, i * 1000 + 500, 100))
        .collect();
    let channels: Vec<Rect> = (0..n)
        .map(|i| rect(i * 1000 + 100, 0, i * 1000 + 150, 100))
        .collect();
    reset();
    let (rows, left) = partitioned(&actives, &channels);
    assert!(left.is_empty() && rows.iter().all(|r| r.len() == 1));
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// A drawing of a thousand shapes, and a thousand drawn again: each reads
/// the drawing near it, where the Python held each to every shape of its
/// layer, a million.
#[test]
fn each_shape_reads_the_drawing_near_it() {
    let n: i64 = 1000;
    let poly: Vec<Rect> = (0..n)
        .map(|i| rect(i * 5000, 0, i * 5000 + 100, 100))
        .collect();
    let drawing = Drawing::new(vec![("poly".to_owned(), poly.clone())]);
    let shapes: Vec<(String, Rect)> = poly.iter().map(|&r| ("poly".to_owned(), r)).collect();
    reset();
    assert_eq!(drawing.held(&shapes, &[]), []);
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// One shape of 40 mm square on a layer that no holding reads, beside a
/// row's shapes: a holding reads the drawing of its own layers alone, and
/// a large shape costs no more than a small one, where an index of every
/// layer's squares held a 2 um square of it each.
#[test]
fn a_huge_shape_costs_its_count() {
    let huge = rect(-20_000_000, -20_000_000, 20_000_000, 20_000_000);
    let drawing = Drawing::new(vec![
        ("nwell".to_owned(), vec![huge]),
        ("poly".to_owned(), vec![rect(0, 0, 100, 100)]),
    ]);
    reset();
    assert_eq!(
        drawing.held(&[("poly".to_owned(), rect(0, 0, 100, 100))], &[]),
        []
    );
    assert!(read() <= 20, "read {}", read());
    let wide = [("nwell".to_owned(), huge)];
    reset();
    assert_eq!(drawing.held(&wide, &[]), []);
    assert!(read() <= 20, "read {}", read());
}

/// A thousand holdings, each of one shape, against a drawing of a thousand
/// on one layer: the layer is packed once and each holding reads the
/// shapes near its own, where packing or scanning the layer for each read
/// a million.
#[test]
fn many_holdings_read_their_own_shapes() {
    let n: i64 = 1000;
    let poly: Vec<Rect> = (0..n)
        .map(|i| rect(i * 5000, 0, i * 5000 + 100, 100))
        .collect();
    let drawing = Drawing::new(vec![("poly".to_owned(), poly.clone())]);
    reset();
    for r in &poly {
        assert_eq!(drawing.held(&[("poly".to_owned(), *r)], &[]), []);
    }
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
    // The exact layer's holding, by the shapes' bound, reads as few.
    reset();
    for r in &poly {
        assert_eq!(
            drawing.held(&[("poly".to_owned(), *r)], &["poly".to_owned()]),
            []
        );
    }
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// Four thousand fingers, each in its own run apart from the others: each
/// run reads the gates near it, where reading every gate for each run read
/// sixteen million.
#[test]
fn runs_apart_read_their_own_gates() {
    let n: i64 = 4000;
    let fingers: Vec<Finger> = (0..n)
        .map(|i| {
            let x = i * 10_000;
            (
                rect(x + 400, 0, x + 450, 100),
                rect(x, 0, x + 1000, 100),
                true,
                i % 2 == 0,
            )
        })
        .collect();
    reset();
    let edges = source_edges(&fingers);
    assert_eq!(edges[0], [0, 0, 400, 100]);
    assert_eq!(edges[1], [10_450, 0, 11_000, 100]);
    assert!(read() >= n as usize);
    assert!(read() <= 60 * n as usize, "read {}", read());
}

/// A row of a thousand fingers in one run: the run's gates are read once
/// and each source's nearest found by a search, where the Python held each
/// finger to every other, a million.
#[test]
fn a_long_row_reads_its_gates_once() {
    let n: i64 = 1000;
    let run = rect(0, 0, n * 1000, 100);
    let fingers: Vec<Finger> = (0..n)
        .map(|i| {
            (
                rect(i * 1000 + 400, 0, i * 1000 + 450, 100),
                run,
                true,
                i % 2 == 0,
            )
        })
        .collect();
    reset();
    let edges = source_edges(&fingers);
    assert_eq!(edges[2], [1450, 0, 2400, 100]);
    assert_eq!(edges[1], [1450, 0, 2400, 100]);
    // Each gate once, and the boxes that hold them, a sixteenth as many
    // and theirs.
    assert!(read() >= n as usize);
    assert!(read() <= 2 * n as usize, "read {}", read());
}

/// A thousand fingers whose runs all differ and all overlap: each run's
/// gates are held while its own sources are found, and no more, where
/// holding every run's at once held a million.
#[test]
fn runs_apart_hold_their_own_edges() {
    let n: i64 = 1000;
    let fingers: Vec<Finger> = (0..n)
        .map(|i| {
            let run = rect(-i, 0, n * 1000 + i, 100);
            (
                rect(i * 1000 + 400, 0, i * 1000 + 450, 100),
                run,
                true,
                true,
            )
        })
        .collect();
    ALLOCATED.with(|c| c.set(0));
    let edges = source_edges(&fingers);
    assert_eq!(edges[1], [450, 0, 1400, 100]);
    assert_eq!(ALLOCATED.with(std::cell::Cell::get), 2 * n as usize);
}

/// A source's region by its gate's axis, from its gate to its run's end on
/// its source's side: left or right of a gate along y, below or above one
/// along x, a side of the other axis the high side's, as the cells read
/// the low side (signoff/cells/sources_tests.rs's
/// `a_source_s_side_by_its_gate_s_axis`; the Python test of the same name).
#[test]
fn a_sources_region_by_its_gates_axis() {
    let (run_y, run_x) = (rect(0, 0, 1000, 100), rect(0, 0, 100, 1000));
    let (along_y, along_x) = (rect(400, 0, 450, 100), rect(0, 400, 100, 450));
    for (channel, run, y, low, region) in [
        (along_y, run_y, true, true, rect(0, 0, 400, 100)),
        (along_y, run_y, true, false, rect(450, 0, 1000, 100)),
        (along_x, run_x, false, true, rect(0, 0, 100, 400)),
        (along_x, run_x, false, false, rect(0, 450, 100, 1000)),
    ] {
        let [x0, y0, x1, y1] = source_edges(&[(channel, run, y, low)])[0];
        assert_eq!(rect(x0, y0, x1, y1), region, "{y} {low}");
    }
}
