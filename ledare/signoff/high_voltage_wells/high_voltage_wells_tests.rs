//! The high-voltage wells' Rust, of what high_voltage_wells_test.py, which
//! holds the check through its extension, reaches only with care: a
//! corner's um past 2^53 and at the 64 bits' ends, as `:g` printed Python's
//! quotient; `math.isclose` of NaN, infinities and zeros; NumPy's argmax of
//! a NaN and its errors over a period; a device's waveforms fetched once;
//! Python's `max` of a NaN; the earliest of equal readings; and a rule of a
//! negative zero, which upb lists.

use super::*;

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Rect as RectMessage, Shape, cell,
};
use std::cell::Cell;

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The tree of a top cell "t" of `shapes`.
fn tree(shapes: Vec<Shape>) -> Tree {
    let library = Library {
        top: "t".to_string(),
        cells: vec![CellMessage {
            name: "t".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("a library")
}

fn package() -> Package {
    Package {
        top: "t".to_string(),
        ..Default::default()
    }
}

/// The wells of `tree` on `layer`, of its shapes flat and its nets.
fn wells_of(tree: Tree, layer: &str) -> Result<Vec<Well>, Fault> {
    let flat = Flat::of_tree(&tree, &[layer]).expect("no overflow");
    wells(&flat, &Nets::new(&tree, 0, &package()), layer)
}

fn refused(found: Result<Vec<Well>, Fault>) -> String {
    match found {
        Err(Fault::Reported(words)) => words,
        other => panic!("not reported: {other:?}"),
    }
}

#[test]
fn a_wells_corner_in_um_as_python_printed_it() {
    // 2^53 + 1.001 um: rounded once, 9007199254740994.0, as Python's int
    // division gives it, where two roundings give 2^53.
    let far = 9_007_199_254_740_993_001;
    let found = refused(wells_of(
        tree(vec![shape(NWELL, "", far, 0, far + 1000, 1000)]),
        NWELL,
    ));
    assert_eq!(
        found,
        "t's nwell at (9.0072e+15, 0) um has no tap, which would tie it to a net"
    );
    let found = refused(wells_of(
        tree(vec![shape(NWELL, "", i64::MIN, -1, i64::MIN + 1000, 1000)]),
        NWELL,
    ));
    assert_eq!(
        found,
        "t's nwell at (-9.22337e+15, -0.001) um has no tap, which would tie it to a net"
    );
    assert_eq!(um(far).to_bits(), 9_007_199_254_740_994.0f64.to_bits());
}

#[test]
fn a_well_of_two_taps_nets_names_them_sorted() {
    let found = refused(wells_of(
        tree(vec![
            shape(NWELL, "vdd", 0, 0, 1000, 1000),
            shape(NWELL, "avdd", 1000, 0, 2000, 1000),
            shape(NWELL, "vdd", 1500, 0, 2500, 1000),
        ]),
        NWELL,
    ));
    assert_eq!(found, "t's nwell at (0, 0) um has taps of avdd, vdd");
    // One net, however many of its shapes carry it, and a shape of none.
    let found = wells_of(
        tree(vec![
            shape(NWELL, "vdd", 0, 0, 1000, 1000),
            shape(NWELL, "", 1000, 0, 2000, 1000),
            shape("pwell", "vss", 0, 0, 5000, 5000),
        ]),
        NWELL,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].net.as_str(), found[0].rects.len()), ("vdd", 2));
}

#[test]
fn isclose_as_pythons() {
    assert!(!isclose(f64::NAN, f64::NAN));
    assert!(isclose(f64::INFINITY, f64::INFINITY));
    assert!(!isclose(f64::INFINITY, f64::NEG_INFINITY));
    assert!(!isclose(f64::INFINITY, 1.0));
    assert!(isclose(0.0, -0.0));
    assert!(isclose(1.0, 1.0 + 1e-10));
    assert!(!isclose(1.0, 1.0 + 1e-8));
    assert!(!isclose(0.0, 1e-300));
}

fn period(times: Vec<f64>, device: Source) -> VoltageWaveforms {
    let mut volts = Dict::new();
    volts.insert("M1".to_string(), device);
    VoltageWaveforms { times, volts }
}

fn on(terminals: &[&'static str]) -> Vec<OnNet<'static>> {
    terminals
        .iter()
        .map(|t| (format!("n{t}"), "M1", *t))
        .collect()
}

#[test]
fn a_periods_peaks_numpys_argmax_and_one_fetch_a_device() {
    let fetched = Cell::new(0);
    let fetch = |_: usize, _: usize| -> Result<Terminals, Fault> {
        fetched.set(fetched.get() + 1);
        let mut terminals = Dict::new();
        terminals.insert("d".to_string(), vec![1.0, f64::NAN, 2.0]);
        terminals.insert("s".to_string(), vec![0.5, 3.0, 3.0]);
        Ok(terminals)
    };
    let held = period(
        vec![1e-9, 2e-9, 3e-9],
        Source::At {
            reading: 0,
            device: 0,
        },
    );
    let found = net_peaks(&on(&["d", "s", "g"]), &held, &fetch).unwrap();
    // The first NaN, as NumPy's argmax finds it; the first of the highest.
    let d = found.get(&"nd".to_string()).unwrap();
    assert!(d.volts.is_nan());
    assert_eq!(d.into_s, 2e-9 - 1e-9);
    let s = found.get(&"ns".to_string()).unwrap();
    assert_eq!((s.volts, s.into_s), (3.0, 2e-9 - 1e-9));
    assert!(found.get(&"ng".to_string()).is_none());
    assert_eq!(fetched.get(), 1);
    // Fewer times than values: NumPy's IndexError of the time at the peak.
    let short = period(
        vec![0.0],
        Source::At {
            reading: 0,
            device: 0,
        },
    );
    let refused = net_peaks(&on(&["s"]), &short, &fetch).unwrap_err();
    assert!(matches!(
        refused,
        Fault::Raised(r) if r.words == "index 1 is out of bounds for axis 0 with size 1"
    ));
    // No values: NumPy's argmax of an empty sequence.
    let mut empty = Dict::new();
    empty.insert("d".to_string(), Vec::new());
    let refused = net_peaks(
        &on(&["d"]),
        &period(Vec::new(), Source::Owned(empty)),
        &fetch,
    )
    .unwrap_err();
    assert!(matches!(
        refused,
        Fault::Raised(r) if r.words == "attempt to get argmax of an empty sequence"
    ));
}

fn rule(above_v: f64) -> HighVoltageWellRule {
    HighVoltageWellRule {
        well: NWELL.to_string(),
        above: MessageField::some(quantity_rust_proto::ledare::Quantity {
            value: Some(above_v),
            unit: Some("V".to_string()),
            ..Default::default()
        }),
        marker: "hvi".to_string(),
        supply_scale: 1.0,
        ..Default::default()
    }
}

fn at(state: &str) -> At {
    At {
        state: state.to_string(),
        condition: "tt".to_string(),
    }
}

#[test]
fn findings_of_a_nan_and_of_equal_readings() {
    let well = Well {
        rects: vec![Rect::new(-1500, 2000, 0, 3000)],
        net: "w".to_string(),
    };
    let (first, second, third) = (at("a"), at("b"), at("c"));
    let volts = |v: f64| {
        let mut found = Dict::new();
        found.insert("w".to_string(), v);
        found
    };
    // A first NaN is the worst, as no later voltage is `>` it, and its
    // excess leaves Python's `max` where it was, so that the later ones
    // make the net high.
    let states = vec![
        (&first, volts(f64::NAN)),
        (&second, volts(2.0)),
        (&third, volts(2.0)),
    ];
    let found = findings(&rule(1.8), std::slice::from_ref(&well), &[], &states, &[]).unwrap();
    assert_eq!(found[0].state, "a");
    assert!(found[0].volts.is_nan());
    assert!(found[0].high && found[0].falls_short);
    assert_eq!((found[0].x_um, found[0].y_um), (-1.5, 2.0));
    // Of equal highs, the first.
    let found = findings(
        &rule(1.8),
        std::slice::from_ref(&well),
        &[],
        &states[1..],
        &[],
    )
    .unwrap();
    assert_eq!((found[0].state.as_str(), found[0].volts), ("b", 2.0));
    // NaN alone: never above, as no excess is.
    let found = findings(
        &rule(1.8),
        std::slice::from_ref(&well),
        &[],
        &states[..1],
        &[],
    )
    .unwrap();
    assert!(!found[0].high);
    // Within the tolerance of the rule's voltage, a DC state's reltol.
    let at_rule = 1.8 + STATIC_RELTOL * 1.8;
    let found = findings(&rule(1.8), &[well], &[], &[(&first, volts(at_rule))], &[]).unwrap();
    assert!(!found[0].high);
}

#[test]
fn a_rule_of_a_negative_zero_is_set() {
    // upb lists a double whose bits are set, as -0.0's are.
    let negative = HighVoltageWellRule {
        supply_scale: -0.0,
        ..Default::default()
    };
    assert!(!no_rule(&negative));
    assert!(no_rule(&HighVoltageWellRule::default()));
}

#[test]
fn a_marker_covers_a_well_by_what_each_leaves() {
    let rects = [Rect::new(0, 0, 2000, 1000)];
    assert!(covered(&rects, &[Rect::new(-10, -10, 2010, 1010)]));
    assert!(covered(
        &rects,
        &[Rect::new(0, 0, 1000, 1000), Rect::new(1000, 0, 2000, 1000)]
    ));
    assert!(!covered(&rects, &[Rect::new(0, 0, 1990, 1000)]));
    assert!(!covered(&rects, &[]));
    assert!(covered(&[], &[]));
}

#[test]
fn the_markers_that_reach_a_well_cover_it_as_all_do() {
    // Wells and markers of a grid's every overlap and miss, each held to
    // `covered` of every marker.
    let edges = [-2000, -500, 0, 500, 1000, 1500, 3000];
    let mut markers = Vec::new();
    for &x0 in &edges {
        for &x1 in &edges {
            if x0 < x1 {
                markers.push(Rect::new(x0, x0 / 2, x1, x1 / 2 + 700));
            }
        }
    }
    let index = Markers::new(&markers);
    for take in 0..markers.len() {
        let some = &markers[..take];
        let partial = Markers::new(some);
        for &(x0, x1) in &[(0, 1000), (-600, 400), (900, 3100), (-3000, -2500)] {
            let rects = [Rect::new(x0, 0, x1, 500), Rect::new(x0, 500, x0 + 10, 900)];
            assert_eq!(
                partial.cover(&rects),
                covered(&rects, some),
                "{take} {x0} {x1}"
            );
            assert_eq!(index.cover(&rects), covered(&rects, &markers));
        }
    }
}

#[test]
fn a_well_covered_where_its_first_marker_covers_it() {
    // The review's slats: 150 wells, a marker that covers them all, then
    // 1,000 strips across them, which a marker of the left edges' order
    // would subtract first, splitting each well a thousand times. In the
    // markers' order, each well is covered by the first.
    let teeth = 1000;
    let mut markers = vec![Rect::new(0, -1, 1500, 3 * teeth + 1)];
    markers.extend((0..teeth).map(|i| Rect::new(-1, i * 3 + 1, 1501, i * 3 + 2)));
    let index = Markers::new(&markers);
    let started = std::time::Instant::now();
    for i in 0..150 {
        let rects = [Rect::new(i * 10, 0, i * 10 + 4, 3 * teeth)];
        assert!(index.cover(&rects));
    }
    assert!(
        started.elapsed().as_secs_f64() < 1.0,
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn markers_pulled_until_the_well_is_covered() {
    // A marker that pulling refuses, after one that covers the well, is
    // never pulled, as the Python's loop returned first.
    let rects = [Rect::new(0, 0, 10, 10)];
    let pulled = std::cell::Cell::new(0);
    let markers = [Ok(Rect::new(-1, -1, 11, 11)), Err("refused")]
        .into_iter()
        .inspect(|_| pulled.set(pulled.get() + 1));
    assert_eq!(covered_by(&rects, markers), Ok(true));
    assert_eq!(pulled.get(), 1);
    let markers = [Ok(Rect::new(0, 0, 5, 10)), Err("refused")];
    assert_eq!(covered_by(&rects, markers), Err("refused"));
    // No shapes are covered once a marker is pulled, or of none.
    assert_eq!(covered_by::<()>(&[], [Ok(Rect::new(0, 0, 1, 1))]), Ok(true));
    assert_eq!(covered_by::<()>(&[], []), Ok(true));
}

#[test]
fn a_live_cells_nets_as_nets_names_them() {
    let table = NetTable::new(vec![
        (String::new(), Vec::new(), String::new()),
        (
            "X1".to_string(),
            vec![("vdd".to_string(), "vdda".to_string())],
            "X1/".to_string(),
        ),
    ]);
    assert_eq!(table.net("X1", "vdd"), "vdda");
    assert_eq!(table.net("X1", "body"), "X1/body");
    assert_eq!(table.net("", "w"), "w");
    assert_eq!(table.net("X1", ""), "");
    // A path that the visit didn't reach names its nets by itself.
    assert_eq!(table.net("X9/X2", "m"), "X9/X2/m");
}

#[test]
fn a_marker_that_encloses_every_well_covers_each_at_a_look() {
    // The review's overlapping markers: each encloses every well, the
    // first among them first, as `covered` subtracted it first; and an
    // enclosing marker past the first few, after one that reaches the
    // well but doesn't enclose it, found as `covered` finds it.
    let n = 6000;
    let markers: Vec<Rect> = (0..n)
        .map(|i| Rect::new(-n - i, -1, n * 10 + i, 5))
        .collect();
    let index = Markers::new(&markers);
    let started = std::time::Instant::now();
    for i in 0..n {
        assert!(index.cover(&[Rect::new(i * 10, 0, i * 10 + 4, 4)]));
    }
    assert!(
        started.elapsed().as_secs_f64() < 1.0,
        "{:?}",
        started.elapsed()
    );
    let mut late: Vec<Rect> = (0..100)
        .map(|i| Rect::new(1000 + i, 0, 1001 + i, 1))
        .collect();
    late.push(Rect::new(0, 0, 5, 10));
    late.push(Rect::new(0, 0, 10, 10));
    let rects = [Rect::new(0, 0, 10, 10)];
    assert_eq!(Markers::new(&late).cover(&rects), covered(&rects, &late));
    assert!(Markers::new(&late).cover(&rects));
}
