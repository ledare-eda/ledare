//! The contact coverage's runs, axes and ranking on shapes made up for
//! them, worked by hand as the Python's arithmetic reads them, and the
//! work that a layer of many shapes and cuts costs. contact_coverage_test
//! holds the rest, through the binding, on cells that the layout draws.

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
            .map(|(item, rects)| (item.as_bytes().to_vec(), rects))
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
    let items: Vec<(&[u8], f64)> = found.iter().map(|(i, _, v)| (i.as_slice(), *v)).collect();
    assert_eq!(items, [(&b"b: li"[..], 1.0), (b"a: li", 13.5)]);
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
        items: items
            .into_iter()
            .map(|(item, rects)| (item.into_bytes(), rects))
            .collect(),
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
