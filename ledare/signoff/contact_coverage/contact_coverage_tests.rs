// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The contact coverage's runs, axes and ranking on shapes made up for
//! them, worked by hand as the Python's arithmetic reads them, and the
//! work that a layer of many shapes and cuts costs. The check's tests of
//! cells read the package's fixtures (contact_coverage_fixtures_test.rs).

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// An L of li: a strip along x, a cut at its left end, and a strip along
/// y on its right end's top, which no cut reaches.
fn l_shape() -> (Vec<Rect>, Vec<Rect>) {
    (
        vec![rect(0, 0, 10_000, 1000), rect(9000, 1000, 10_000, 6000)],
        vec![rect(0, 0, 1000, 1000)],
    )
}

fn layer(items: Vec<(&str, Vec<Rect>)>, cuts: Vec<Rect>) -> Layer {
    Layer {
        items: items
            .into_iter()
            .map(|(item, rects)| (item.to_owned(), rects))
            .collect(),
        cuts,
        channels: None,
        by_squares: true,
    }
}

#[test]
fn a_strip_from_its_cut_to_its_end() {
    let found = runs(
        &[rect(0, 0, 10_000, 1000)],
        &[rect(0, 0, 1000, 1000)],
        &[false],
        true,
    );
    assert_eq!(
        found,
        [Run {
            length: 9000.0,
            squares: 9.0,
            x: 5500.0,
            y: 500.0
        }]
    );
}

/// The L's run goes on from the strip along x into the one along y where
/// they touch, 8.5 squares and 5: its middle between its ends, one an int
/// and the other a float, as Python added them.
#[test]
fn a_run_through_an_l() {
    let (shapes, cuts) = l_shape();
    let found = runs(&shapes, &cuts, &[false, true], true);
    assert_eq!(
        found,
        [Run {
            length: 13_500.0,
            squares: 13.5,
            x: 5250.0,
            y: 3250.0
        }]
    );
}

/// A source or drain's axis is its gate's: a channel beside its right
/// side runs its gate along y; with none, its longer side's.
#[test]
fn a_sources_axis_by_its_channel() {
    let shape = rect(0, 0, 2000, 1000);
    let channels = [rect(5000, 0, 6000, 1000), rect(2000, 0, 2500, 1000)];
    assert_eq!(gates_along_y(&[shape], &channels), [true]);
    assert_eq!(gates_along_y(&[shape], &channels[..1]), [false]);
}

/// Each item's widest run and its value, in the items' order, an item
/// whose shapes the cuts reach whole left out.
#[test]
fn each_items_widest_run() {
    let (shapes, cuts) = l_shape();
    let short = vec![rect(20_000, 0, 21_000, 1000)];
    let covered = vec![rect(30_000, 0, 31_000, 1000)];
    let mut all_cuts = cuts.clone();
    all_cuts.push(rect(30_000, 0, 31_000, 1000));
    let found = measured(&layer(
        vec![("b: li", short), ("c: li", covered), ("a: li", shapes)],
        all_cuts,
    ));
    let items: Vec<(&str, f64)> = found.iter().map(|(i, _, v)| (i.as_str(), *v)).collect();
    assert_eq!(items, [("b: li", 1.0), ("a: li", 13.5)]);
    assert_eq!((found[1].1.x, found[1].1.y), (5250.0, 3250.0));
}

/// A thousand strips of one net in a row, apart, each with a cut at its
/// left end: each reads the cut over it alone, and none touches another,
/// in the sweeps' steps and the pairs that they find, where the Python
/// held each strip to every cut and to every strip before it, 1,499,500.
#[test]
fn each_shape_reads_the_cuts_over_it() {
    let n = 1000;
    let shapes: Vec<Rect> = (0..n)
        .map(|i| rect(i * 3000, 0, i * 3000 + 2000, 100))
        .collect();
    let cuts: Vec<Rect> = (0..n)
        .map(|i| rect(i * 3000, 0, i * 3000 + 100, 100))
        .collect();
    COUNT.with(|c| c.set(0));
    let found = measured(&layer(vec![("a: li", shapes)], cuts));
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].2, 19.0);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
}

/// Four thousand nets, each one rectangle, all on one place: no net's
/// shape is held to another's, as the Python held each net's apart, where
/// a sweep of the layer's every shape would meet sixteen million pairs.
#[test]
fn nets_apart_are_swept_apart() {
    let n = 4000;
    let items: Vec<(String, Vec<Rect>)> = (0..n)
        .map(|i| (format!("n{i}: li"), vec![rect(0, 0, 10_000, 1000)]))
        .collect();
    let layer = Layer {
        items,
        cuts: vec![],
        channels: None,
        by_squares: true,
    };
    COUNT.with(|c| c.set(0));
    let found = measured(&layer);
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found.len(), n);
    assert!(read >= n, "read {read}");
    assert!(read <= 60 * n, "read {read}");
}

/// A thousand runs of one item, each a strip with a cut at its end: each
/// search holds its own run's nodes, two, where storage of the item's
/// would hold two thousand for each.
#[test]
fn a_searchs_storage_is_its_runs() {
    let n = 1000;
    let shapes: Vec<Rect> = (0..n)
        .map(|i| rect(i * 3000, 0, i * 3000 + 2000, 100))
        .collect();
    let cuts: Vec<Rect> = (0..n)
        .map(|i| rect(i * 3000, 0, i * 3000 + 100, 100))
        .collect();
    ALLOCATED.with(|c| c.set(0));
    measured(&layer(vec![("a: li", shapes)], cuts));
    assert_eq!(ALLOCATED.with(std::cell::Cell::get), 2);
}

/// A thousand sources on one place, beside a thousand channels on one
/// place: each keeps the first channel, as the Python's loop stopped at
/// it, where keeping each pair held a million.
#[test]
fn a_shape_keeps_its_first_channel() {
    let n = 1000;
    let shapes = vec![rect(0, 0, 2000, 1000); n];
    let channels = vec![rect(2000, 0, 2500, 1000); n];
    KEPT.with(|c| c.set(0));
    assert!(gates_along_y(&shapes, &channels).into_iter().all(|y| y));
    assert_eq!(KEPT.with(std::cell::Cell::get), n);
}

/// The widest of the runs of `shapes` that `cuts` leave, each along its
/// longer side, by its squares where `squares`, else by its length.
fn widest(shapes: &[Rect], cuts: &[Rect], squares: bool) -> Run {
    let along: Vec<bool> = shapes.iter().map(|r| r.y1 - r.y0 >= r.x1 - r.x0).collect();
    runs(shapes, cuts, &along, squares)
        .into_iter()
        .max_by(|a, b| {
            let by = |r: &Run| if squares { r.squares } else { r.length };
            by(a).total_cmp(&by(b))
        })
        .expect("a run")
}

/// A strip 0.2 um wide and 10 um long.
fn strip() -> Rect {
    rect(0, 0, 200, 10_000)
}

/// Between cuts and from the ends: the widest from the upper cut to the
/// strip's end, at its middle; a cut between the two leaves the same.
#[test]
fn between_cuts_and_from_the_ends() {
    let mut cuts = vec![rect(0, 1000, 200, 1200), rect(0, 5000, 200, 5200)];
    let found = widest(&[strip()], &cuts, false);
    assert_eq!(found.length, 4800.0);
    assert_eq!((found.x, found.y), (100.0, 5200.0 + 2400.0));
    cuts.push(rect(0, 3000, 200, 3200));
    assert_eq!(widest(&[strip()], &cuts, false).length, 10_000.0 - 5200.0);
}

/// A shape that no cut reaches is one run, its whole length, in squares too.
#[test]
fn a_shape_that_no_cut_reaches_is_one_run() {
    let found = widest(&[strip()], &[rect(1000, 0, 1200, 200)], true);
    assert_eq!(found.length, 10_000.0);
    assert_eq!(found.squares, 50.0);
}

#[test]
fn cuts_that_overlap_reach_as_one() {
    let cuts = [rect(0, 0, 200, 4000), rect(0, 3000, 200, 6000)];
    assert_eq!(widest(&[strip()], &cuts, false).length, 4000.0);
}

/// The review's L of li: 8 squares along x, an mcon at its start, and 9
/// along y from its far end, which no cut reaches: 6.5 squares from the
/// mcon to the middle of their overlap and 8.5 on to the L's end, 15, where
/// each shape alone is within 10; a cut at their overlap ends the run
/// there.
#[test]
fn a_chain_runs_from_its_nearest_cut() {
    let w = 170;
    let along_x = rect(0, 0, 8 * w, w);
    let along_y = rect(7 * w, 0, 8 * w, 9 * w);
    let mcon = [rect(0, 0, w, w)];
    let found = widest(&[along_x, along_y], &mcon, true);
    assert!((found.squares - 15.0).abs() < 5e-8, "{}", found.squares);
    let alone = [along_x, along_y]
        .iter()
        .map(|r| widest(&[*r], &mcon, true).squares)
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(alone, 9.0);
    let overlap = rect(7 * w, 0, 8 * w, w);
    let found = widest(&[along_x, along_y], &[mcon[0], overlap], true);
    assert!((found.squares - 8.0).abs() < 5e-8, "{}", found.squares);
}

/// A run whose doubled span exceeds `i64::MAX` returns `span_half_nm = None`
/// instead of silently saturating to `i64::MAX`.
#[test]
fn doubled_span_overflow_returns_none_instead_of_saturating() {
    let huge = rect(-(1i64 << 61), 0, 1i64 << 61, 400);
    let layer = Layer {
        items: vec![("a: diff".to_string(), vec![huge])],
        cuts: vec![],
        channels: None,
        by_squares: false,
    };
    let measured = measured_runs(&layer, None);
    assert_eq!(measured.len(), 1);
    assert_eq!(measured[0].runs.len(), 1);
    assert_eq!(measured[0].runs[0].span_half_nm, None);
}
