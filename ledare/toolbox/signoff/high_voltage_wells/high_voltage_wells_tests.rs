// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The high-voltage wells' check's measuring on plain data, of cells built
//! by hand as their message's tree (`cell_tree`), as a program reads the
//! layout action's library: each well of touching shapes on the net that
//! its shapes carry, a placed block's as the cell names it (`Nets`), and a
//! well of no net or of two refused in the check's words (a
//! `HighVoltageWellsError` through the binding); how many n-wells the check
//! counts; whether the markers cover a well's every shape; each net's
//! voltage at a DC state and its highest over a period, of the sky130A
//! inverter's devices as Python's schematic builds them and of readings as
//! readings.py records them; and each net against sky130A's rule, of its
//! sign-off file as the build compiles it, with the marker and without it,
//! within a DC state's and a transient's tolerance, and a net that no state
//! gives refused. And what the Python reached only with care: a corner's um
//! past 2^53 and at the 64 bits' ends, as `:g` printed Python's quotient;
//! `math.isclose` of NaN, infinities and zeros; NumPy's argmax of a NaN and
//! its errors over a period; a device's waveforms fetched once; Python's
//! `max` of a NaN; the earliest of equal readings; and a rule of a negative
//! zero, which upb lists. high_voltage_wells_test.py holds what the
//! extension binds and what needs Python's drawing: the wells of the cells
//! that Ledare draws, a live cell of two cells of one name, the markers
//! pulled of a Python iterator, `measure_target` and the action's program.

use super::*;

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Placement, Rect as RectMessage, Shape, cell,
};
use circuit_rust_proto::ledare::module::{Body, Kind as ModuleKind};
use circuit_rust_proto::ledare::port::{Direction, Role};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Polarity, Port, device,
};
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Held, HeldDevice, Reading,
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

/// The cell `name` of `shapes`, which places `placements`, as cell.py's
/// `Cell.library` writes a cell that Ledare drew.
fn drawn(name: &str, shapes: Vec<Shape>, placements: Vec<Placement>) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The cell `cell` placed as `name` at the origin, unturned, as
/// `Cell.place` places it.
fn placement(name: &str, cell: &str) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        ..Default::default()
    }
}

/// The tree of the library of `cells` whose top is `top`.
fn library(cells: Vec<CellMessage>, top: &str) -> Tree {
    let library = Library {
        top: top.to_string(),
        cells,
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("a library")
}

/// The tree of a top cell "t" of `shapes`.
fn tree(shapes: Vec<Shape>) -> Tree {
    library(vec![drawn("t", shapes, Vec::new())], "t")
}

fn package() -> Package {
    Package {
        top: "t".to_string(),
        ..Default::default()
    }
}

/// The wells of `tree`, the layout of `package`'s top module, on `layer`,
/// of its shapes flat and its nets, as high_voltage_wells.py's `wells`
/// read them.
fn wells_in(tree: &Tree, package: &Package, layer: &str) -> Result<Vec<Well>, Fault> {
    let flat = Flat::of_tree(tree, &[layer]).expect("no overflow");
    wells(&flat, &Nets::new(tree, 0, package), layer)
}

/// The wells of `tree` on `layer`, of a circuit of no module but its top's
/// name, `circuit_pb2.Package(top="t")`.
fn wells_of(tree: Tree, layer: &str) -> Result<Vec<Well>, Fault> {
    wells_in(&tree, &package(), layer)
}

/// Each well's number of shapes and its net, in their order.
fn counted(found: &[Well]) -> Vec<(usize, &str)> {
    found
        .iter()
        .map(|w| (w.rects.len(), w.net.as_str()))
        .collect()
}

/// The words of what the check refused, its own refusal, which the binding
/// raises as a `HighVoltageWellsError`.
fn refused<T: std::fmt::Debug>(found: Result<T, Fault>) -> String {
    match found {
        Err(Fault::Reported(words)) => words,
        other => panic!("not reported: {other:?}"),
    }
}

/// The message of the build's file whose path in the runfiles the
/// environment's `variable` gives (BUILD.bazel's `env`).
fn read<M: Message>(variable: &str) -> M {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable)
        .unwrap_or_else(|_| panic!("{variable}, a file's path in the runfiles"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("{path} doesn't decode: {e}"))
}

/// sky130A's high-voltage wells' rule, from its compiled `HighVoltageWells`
/// tool configuration.
fn sky130a_rule() -> HighVoltageWellRule {
    let answer: HighVoltageWells = read("SKY130A_HIGH_VOLTAGE_WELLS_CONFIG");
    match answer.answer.as_ref() {
        Some(Answer::Limits(rule)) => (**rule).clone(),
        other => panic!("sky130A answers by a rule, not {other:?}"),
    }
}

/// Python's `assertAlmostEqual`: `found` is `expected`, or their
/// difference rounds to 0 at 7 decimal places (`round(abs(a - b), 7)`).
#[track_caller]
fn almost_equal(found: f64, expected: f64) {
    assert!(
        found == expected || round_to((found - expected).abs(), 7) == 0.0,
        "{found} != {expected} within 7 places"
    );
}

/// Python's `round(value, places)`: correctly rounded from the double's
/// exact value, an exact tie to even, as CPython's `float.__round__`
/// formats it (dtoa's mode 3) and parses it back. Rust's formatting at a
/// precision rounds so too, where scaling by a power of ten first can make
/// a tie of what was below one, or round a tie away from zero.
fn round_to(value: f64, places: usize) -> f64 {
    format!("{value:.places$}")
        .parse()
        .expect("a formatted double parses")
}

/// Rounded as Python rounds them: 5e-8 at 7 places, whose double is below
/// the half, to 0, as `assertAlmostEqual` holds a difference; 50.0000005,
/// below it too, where scaling by 1e6 makes a tie that rounds up; and
/// exact ties to even.
#[test]
fn round_to_rounds_as_python_does() {
    for (value, places, rounded) in [
        (5e-8, 7, 0.0),
        (50.0000005, 6, 50.0),
        (0.125, 2, 0.12),
        (0.375, 2, 0.38),
        (2.5, 0, 2.0),
    ] {
        assert_eq!(round_to(value, places), rounded, "{value} at {places}");
    }
    // As `assertAlmostEqual(5e-8, 0.0)` passes, where 5e-8 by 1e7 is 0.5.
    almost_equal(5e-8, 0.0);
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

/// A well whose shapes carry no net, which `finish` gives none that no tap
/// ties, is the check's error; the check reads the well's net, never the
/// taps, so a tap in a well that carries none ties nothing here.
#[test]
fn a_well_without_a_tap_is_an_error() {
    for tapped in [false, true] {
        let mut shapes = vec![shape(NWELL, "", 0, 0, 1000, 1000)];
        if tapped {
            shapes.push(shape("tap", "a", 100, 100, 200, 200));
        }
        assert_eq!(
            refused(wells_of(tree(shapes), NWELL)),
            "t's nwell at (0, 0) um has no tap, which would tie it to a net",
            "tapped: {tapped}"
        );
    }
}

/// Each well on the net that its shapes carry, one of them at least, as
/// `finish` gives an n-well its taps' net: two touching shapes, one of a,
/// one well, and a shape of b apart, another.
#[test]
fn touching_shapes_are_one_well() {
    let found = wells_of(
        tree(vec![
            shape(NWELL, "a", 0, 0, 1000, 1000),
            shape(NWELL, "", 1000, 0, 2000, 500),
            shape(NWELL, "b", 3000, 0, 4000, 500),
        ]),
        NWELL,
    )
    .unwrap();
    assert_eq!(counted(&found), [(2, "a"), (1, "b")]);
}

/// A well whose touching shapes carry two nets is the check's error, which
/// names them.
#[test]
fn a_well_on_two_nets_is_an_error() {
    let found = wells_of(
        tree(vec![
            shape(NWELL, "a", 0, 0, 1000, 1000),
            shape(NWELL, "b", 1000, 0, 2000, 500),
        ]),
        NWELL,
    );
    assert_eq!(refused(found), "t's nwell at (0, 0) um has taps of a, b");
}

/// A placed block's well on its net as the cell names it (`Nets`): a port
/// by the net that its instance joins it to, another net by its path; and
/// a well of the cell's own that touches one of the block's, one well, on
/// the net that both carry.
#[test]
fn a_placed_blocks_well_as_the_cell_names_it() {
    let tree = library(
        vec![
            drawn(
                "t",
                vec![shape(NWELL, "vdda", -1000, 0, 0, 1000)],
                vec![placement("X1", "child")],
            ),
            drawn(
                "child",
                vec![
                    shape(NWELL, "vdd", 0, 0, 1000, 1000),
                    shape(NWELL, "body", 3000, 0, 4000, 1000),
                ],
                Vec::new(),
            ),
        ],
        "t",
    );
    let joined = Instance {
        name: "X1".to_string(),
        module: "child".to_string(),
        connections: vec![Connection {
            port: "vdd".to_string(),
            net: "vdda".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "t".to_string(),
        modules: vec![
            module(
                "t",
                Netlist {
                    instances: vec![joined],
                    ..Default::default()
                },
            ),
            module("child", Netlist::default()),
        ],
        ..Default::default()
    };
    let found = wells_in(&tree, &package, NWELL).unwrap();
    assert_eq!(counted(&found), [(2, "vdda"), (1, "X1/body")]);
}

/// Each well, of touching shapes one, tied by a tap or not, so that a well
/// that no tap ties is the check's to find; a cell without one has none.
/// high_voltage_wells_test.py counts the drawn sky130A inverter's, one.
#[test]
fn every_well_that_the_check_counts() {
    let counted_in = |shapes: &[Shape]| {
        well_count(&Flat::of_tree(&tree(shapes.to_vec()), &[NWELL]).expect("no overflow"))
    };
    let mut shapes = Vec::new();
    assert_eq!(counted_in(&shapes), 0);
    shapes.push(shape(NWELL, "", 0, 0, 1000, 1000));
    assert_eq!(counted_in(&shapes), 1);
    shapes.push(shape(NWELL, "", 1000, 0, 2000, 500));
    assert_eq!(counted_in(&shapes), 1);
    shapes.push(shape(NWELL, "", 3000, 0, 4000, 500));
    shapes.push(shape("tap", "b", 3100, 100, 3200, 200));
    assert_eq!(counted_in(&shapes), 2);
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
        instance: String::new(),
        local_net: String::new(),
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

/// The well of the findings' tests: one shape at the origin, on w.
fn well_w() -> Well {
    Well {
        rects: vec![Rect::new(0, 0, 1000, 1000)],
        net: "w".to_string(),
        instance: String::new(),
        local_net: String::new(),
    }
}

/// Each net's value of `values`, in their order.
fn by_net<T: Clone>(values: &[(&str, T)]) -> Dict<String, T> {
    let mut found = Dict::new();
    for (net, value) in values {
        found.insert(net.to_string(), value.clone());
    }
    found
}

/// The one finding of `found`, as Python's `(found,) = ...` unpacks it.
fn one(found: Result<Vec<WellFinding>, Fault>) -> WellFinding {
    let mut found = found.expect("findings");
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

/// A net above sky130A's rule at a DC state, its well not under the
/// marker, falls short, where its well is.
#[test]
fn a_net_above_the_rule_without_the_marker_falls_short() {
    let midway = at("midway");
    let found = one(findings(
        &sky130a_rule(),
        &[well_w()],
        &[],
        &[(&midway, by_net(&[("w", 3.3)]))],
        &[],
    ));
    assert_eq!(
        (found.item.as_str(), found.wells, found.marked),
        ("w", 1, 0)
    );
    assert!(found.high && found.falls_short);
    assert_eq!(
        (found.x_um, found.y_um, found.state.as_str()),
        (0.0, 0.0, "midway")
    );
}

/// With the marker over its well, a net above the rule doesn't fall
/// short; nor does a 1.8 V well at the nominal supply, at the rule's
/// voltage within the operating point's tolerance, which isn't above it,
/// of a DC state, which gives no time.
#[test]
fn with_the_marker_or_within_the_rule_it_doesnt() {
    let rule = sky130a_rule();
    let midway = at("midway");
    let marked = one(findings(
        &rule,
        &[well_w()],
        &[Rect::new(0, 0, 1000, 1000)],
        &[(&midway, by_net(&[("w", 3.3)]))],
        &[],
    ));
    assert!(marked.high);
    assert!(!marked.falls_short);
    assert_eq!(marked.marked, 1);
    let within = one(findings(
        &rule,
        &[well_w()],
        &[],
        &[(&midway, by_net(&[("w", 1.8 * (1.0 + 5e-7))]))],
        &[],
    ));
    assert!(!(within.high || within.falls_short));
    assert_eq!(within.time_s, None);
}

/// A period's peak above a DC state's is the net's highest, with how far
/// into the period it is; within the transient's reltol of the rule's
/// voltage it is within the rule, as no DC state would be; a peak of 2 V,
/// of a period alone, is above it and falls short.
#[test]
fn over_a_period_its_highest_within_the_transients_tolerance() {
    let rule = sky130a_rule();
    let (midway, cycling) = (at("midway"), at("cycling"));
    let peak = Peak {
        volts: 1.8 * (1.0 + 5e-4),
        into_s: 2e-9,
    };
    let found = one(findings(
        &rule,
        &[well_w()],
        &[],
        &[(&midway, by_net(&[("w", 1.7)]))],
        &[(&cycling, by_net(&[("w", peak)]))],
    ));
    assert_eq!(
        (found.state.as_str(), found.time_s),
        ("cycling", Some(2e-9))
    );
    almost_equal(found.volts, peak.volts);
    assert!(!(found.high || found.falls_short));
    let above = Peak {
        volts: 2.0,
        into_s: 1e-9,
    };
    let above = one(findings(
        &rule,
        &[well_w()],
        &[],
        &[],
        &[(&cycling, by_net(&[("w", above)]))],
    ));
    assert!(above.high && above.falls_short);
}

/// A net that a DC state, or a period, doesn't give is the check's error,
/// which names the net.
#[test]
fn a_net_that_no_state_gives_is_an_error() {
    let rule = sky130a_rule();
    let (midway, cycling) = (at("midway"), at("cycling"));
    let found = findings(
        &rule,
        &[well_w()],
        &[],
        &[(&midway, by_net(&[("v", 1.0)]))],
        &[],
    );
    assert_eq!(
        refused(found),
        "midway at tt gives no voltage of w, which a well is on"
    );
    let peak = Peak {
        volts: 1.0,
        into_s: 0.0,
    };
    let found = findings(
        &rule,
        &[well_w()],
        &[],
        &[],
        &[(&cycling, by_net(&[("v", peak)]))],
    );
    assert_eq!(
        refused(found),
        "cycling at tt gives no voltage of w, which a well is on"
    );
}

/// A module `name` of `netlist`.
fn module(name: &str, netlist: Netlist) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(netlist))),
        ..Default::default()
    }
}

/// A core MOSFET `name` of sky130A's of `polarity`, `width_nm` wide and of
/// the class's least length, on the nets `[d, g, s, b]`, as pdk.py's
/// `DeviceClass.nmos` and `pmos` give it.
fn sky130a_core(name: &str, polarity: Polarity, width_nm: i64, [d, g, s, b]: [&str; 4]) -> Device {
    let cell = if polarity == Polarity::NMOS {
        "sky130_fd_pr__nfet_01v8"
    } else {
        "sky130_fd_pr__pfet_01v8"
    };
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: cell.to_string(),
            device_class: "core".to_string(),
            polarity: EnumValue::from(polarity),
            finger_width_nm: width_nm,
            length_nm: 150,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The inverter of Ledare's electromigration tests on sky130A, 2 um wide,
/// as Python's schematic builds it: the drawn inverter's circuit and its
/// spec's block under test alike (high_voltage_wells_test.py's
/// `_inverter()`'s package and `_sky130_spec().dut.package`, of
/// electromigration/testing.py's `inverter_layout` and `inverter_spec`).
fn sky130a_inverter() -> Package {
    let name = "inverter_f4c9e43976c3";
    let port = |port: &str, direction: Direction, role: Role| Port {
        name: port.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    };
    Package {
        top: name.to_string(),
        modules: vec![Module {
            kind: EnumValue::from(ModuleKind::MANUFACTURABLE),
            ports: vec![
                port("a", Direction::INPUT, Role::SIGNAL),
                port("y", Direction::OUTPUT, Role::SIGNAL),
                port("vdd", Direction::INOUT, Role::SUPPLY),
                port("vss", Direction::INOUT, Role::GROUND),
            ],
            ..module(
                name,
                Netlist {
                    nets: ["a", "vdd", "vss", "y"].map(str::to_string).to_vec(),
                    devices: vec![
                        sky130a_core("MN", Polarity::NMOS, 2000, ["y", "a", "vss", "vss"]),
                        sky130a_core("MP", Polarity::PMOS, 4000, ["y", "a", "vdd", "vdd"]),
                    ],
                    ..Default::default()
                },
            )
        }],
        ..Default::default()
    }
}

/// Each terminal of the sky130A inverter's devices on the net that its
/// cell names it on: its cell, of its top module's name, places no cell,
/// so that `Nets` names each net by itself, as it names the drawn
/// inverter's (cell.py's `Nets`, `{"": ({}, "")}`), whose shapes no net's
/// voltage reads.
fn inverter_terminals<'d>(package: &Package, devices: &'d [Placed]) -> Vec<OnNet<'d>> {
    let tree = library(
        vec![drawn(&package.top, Vec::new(), Vec::new())],
        &package.top,
    );
    on_nets(&Nets::new(&tree, 0, package), devices).expect("devices of a kind")
}

/// A reading of `measured`, of no state and condition, as
/// high_voltage_wells.py's `net_voltages` and `net_peaks` give the
/// extension a DC state's or a period's, the readings' only one.
fn alone(measured: Measured) -> PoolReadings {
    PoolReadings {
        voltages: vec![Reading {
            measured: Some(measured),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A DC state's voltages of each device's terminals, by the device's name
/// in the block's flat netlist, as readings.py's `held` records them.
fn held(devices: &[(&str, &[(&str, f64)])]) -> Held {
    Held {
        devices: devices
            .iter()
            .map(|(name, volts)| HeldDevice {
                name: name.to_string(),
                terminals: volts.iter().map(|(t, _)| t.to_string()).collect(),
                values: volts.iter().map(|&(_, v)| v).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A device's terminals' waveforms over a period, each by its terminal.
type Waveforms<'a> = &'a [(&'a str, &'a [f64])];

/// An activity's period: its `times`, and each device's terminals'
/// waveforms, by the device's name in the block's flat netlist, each in its
/// order, as readings.py's `cycled` records them.
fn cycled(times: &[f64], devices: &[(&str, Waveforms<'_>)]) -> Cycled {
    Cycled {
        times: times.to_vec(),
        devices: devices
            .iter()
            .map(|(name, terminals)| CycledDevice {
                name: name.to_string(),
                terminals: terminals
                    .iter()
                    .map(|(terminal, values)| CycledTerminal {
                        name: terminal.to_string(),
                        values: values.to_vec(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Each net of the inverter from a terminal on it, at a DC state: y and a
/// at 0.9 V, vdd at 1.8 V and vss at 0 V. high_voltage_wells_test.py's case
/// of this name holds the same through high_voltage_wells.py's
/// `net_voltages`, which wraps it.
#[test]
fn each_net_from_a_terminal_on_it() {
    let package = sky130a_inverter();
    let devices = signoff_devices::flat_devices(&package).expect("the inverter's devices");
    let on = inverter_terminals(&package, &devices);
    let readings = alone(Measured::Held(Box::new(held(&[
        ("MP", &[("d", 0.9), ("g", 0.9), ("s", 1.8), ("b", 1.8)]),
        ("MN", &[("d", 0.9), ("g", 0.9), ("s", 0.0), ("b", 0.0)]),
    ]))));
    let read = signoff_readings::voltages(PoolPart::of(&readings)).expect("the readings' voltages");
    let state = read.states.values().next().expect("a DC state");
    let found: BTreeMap<String, f64> = net_voltages(&on, state).into_iter().collect();
    let expected: BTreeMap<String, f64> = [("y", 0.9), ("a", 0.9), ("vdd", 1.8), ("vss", 0.0)]
        .into_iter()
        .map(|(net, volts)| (net.to_string(), volts))
        .collect();
    assert_eq!(found, expected);
}

/// Each net's highest over a period, at the earliest time where it is
/// highest, how far into the period: y's 2 V half a nanosecond in, vdd's
/// 1.8 V at its start. high_voltage_wells_test.py's case of this name
/// holds the same through high_voltage_wells.py's `net_peaks`, which wraps
/// it.
#[test]
fn each_nets_highest_over_a_period() {
    let package = sky130a_inverter();
    let devices = signoff_devices::flat_devices(&package).expect("the inverter's devices");
    let on = inverter_terminals(&package, &devices);
    let (low, rail, output): (&[f64], &[f64], &[f64]) = (&[0.0; 3], &[1.8; 3], &[0.0, 2.0, 1.8]);
    let readings = alone(Measured::Cycled(Box::new(cycled(
        &[1e-9, 1.5e-9, 2e-9],
        &[
            ("MP", &[("d", output), ("g", low), ("s", rail), ("b", rail)]),
            ("MN", &[("d", output), ("g", low), ("s", low), ("b", low)]),
        ],
    ))));
    let read = signoff_readings::voltages(PoolPart::of(&readings)).expect("the readings' voltages");
    let period = read.periods.values().next().expect("a period");
    let fetch = |reading: usize, device: usize| -> Result<Terminals, Fault> {
        Ok(signoff_readings::device(
            &readings,
            &signoff_readings::Plots::none(),
            reading,
            device,
        )?)
    };
    let found = net_peaks(&on, period, &fetch).expect("the peaks");
    let y = found.get(&"y".to_string()).expect("y's peak");
    assert_eq!(y.volts, 2.0);
    // Python's `assertAlmostEqual` of a delta.
    assert!(
        y.into_s == 0.5e-9 || (y.into_s - 0.5e-9).abs() <= 1e-21,
        "{}",
        y.into_s
    );
    assert_eq!(
        found.get(&"vdd".to_string()),
        Some(&Peak {
            volts: 1.8,
            into_s: 0.0
        })
    );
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

/// A well of two shapes is covered where the markers cover every shape:
/// by one marker over both, or by two that overlap; not where a strip of
/// it is left, nor by no marker.
#[test]
fn a_well_is_covered_where_the_markers_cover_every_shape() {
    let rects = [Rect::new(0, 0, 1000, 1000), Rect::new(1000, 0, 2000, 500)];
    assert!(covered(&rects, &[Rect::new(-10, -10, 2010, 1010)]));
    assert!(covered(
        &rects,
        &[Rect::new(0, 0, 1500, 1000), Rect::new(1400, 0, 2000, 500)]
    ));
    assert!(!covered(&rects, &[Rect::new(0, 0, 1990, 1000)]));
    assert!(!covered(&rects, &[]));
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

/// No marker is pulled once the well is covered, as the Python's loop
/// returned first: one that pulling would refuse, after one that covers the
/// well, exactly or beyond its edges, is never reached: the crate's half of
/// high_voltage_wells_test.py's case of this name, which holds the
/// binding's, of a Python iterator, pulled where the crate pulls a marker.
#[test]
fn markers_pulled_until_the_well_is_covered() {
    for (rects, covering) in [
        (Rect::new(0, 0, 20, 20), Rect::new(0, 0, 20, 20)),
        (Rect::new(0, 0, 10, 10), Rect::new(-1, -1, 11, 11)),
    ] {
        let pulled = Cell::new(0);
        let markers = [Ok(covering), Err("refused")]
            .into_iter()
            .inspect(|_| pulled.set(pulled.get() + 1));
        assert_eq!(covered_by(&[rects], markers), Ok(true));
        assert_eq!(pulled.get(), 1);
    }
    let rects = [Rect::new(0, 0, 10, 10)];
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

/// Per-well parts, holders, marker attribution, mirrored/rotated child-frame
/// rectangles, slash-containing level-1 instance names, 2-level child net
/// resolution, and `beyond_v`:
/// - Merged well (parent + child X1 n-well touching) -> holder "" (parent),
///   top-frame sorted rects;
/// - Unmerged sibling well wholly inside X1 -> holder "X1", child-frame rects;
/// - Mirrored+rotated child X2 unmerged well -> holder "X2", inverse-mapped
///   rects matching child's own frame;
/// - Child X2 well covered by child's own HV marker -> holder "X2", marked=true;
/// - Child X2 well covered by parent's HV marker -> holder "" (parent),
///   marked=true, top-frame rects;
/// - Level-1 instance named "a/b" -> resolved directly without splitting '/';
/// - Multi-level child X3 placing grandchild G1 -> `local_net` uses X3's own
///   net terms ("vdd_mid" for connected port, "G1/inner" for internal net).
#[test]
fn per_well_parts_merged_sibling_mirrored_markers_and_beyond_v() {
    use crate::Library as DrawnLibrary;

    let x2_transform = Transform {
        x: 15_000,
        y: 5_000,
        rotation: 90,
        mirror: true,
    };
    let well_c_local = Rect::new(4000, 0, 5000, 1000);
    let well_c_top = x2_transform
        .checked_rect(&well_c_local)
        .expect("well_c_top");

    let top_tree = library(
        vec![
            drawn(
                "t",
                vec![
                    // Touches X1's [0, 0, 1000, 1000] well -> merged well (parent).
                    shape(NWELL, "vdda", -1000, 0, 0, 1000),
                    // Parent-drawn HV marker covering X2's well C -> parent holds well C.
                    shape(
                        "hvi",
                        "",
                        well_c_top.x0 - 10,
                        well_c_top.y0 - 10,
                        well_c_top.x1 + 10,
                        well_c_top.y1 + 10,
                    ),
                ],
                vec![
                    placement("X1", "child_a"),
                    Placement {
                        name: "X2".to_string(),
                        cell: "child_b".to_string(),
                        x: x2_transform.x,
                        y: x2_transform.y,
                        rotation: x2_transform.rotation,
                        mirror: x2_transform.mirror,
                        ..Default::default()
                    },
                    Placement {
                        name: "a/b".to_string(),
                        cell: "leaf".to_string(),
                        x: 50_000,
                        y: 0,
                        ..Default::default()
                    },
                    Placement {
                        name: "X3".to_string(),
                        cell: "mid".to_string(),
                        x: 70_000,
                        y: 0,
                        ..Default::default()
                    },
                ],
            ),
            drawn(
                "child_a",
                vec![
                    shape(NWELL, "vdd", 0, 0, 1000, 1000),
                    shape(NWELL, "vdd", 3000, 0, 4000, 1000),
                ],
                Vec::new(),
            ),
            drawn(
                "child_b",
                vec![
                    // Unmarked 2-rect connected well on port vdd -> vdda.
                    shape(NWELL, "vdd", 600, 200, 1200, 900),
                    shape(NWELL, "vdd", 100, 200, 600, 900),
                    // Well on internal net covered by child_b's OWN hvi marker.
                    shape(NWELL, "body", 2000, 0, 3000, 1000),
                    shape("hvi", "", 1990, -10, 3010, 1010),
                    // Well on port vdd covered by PARENT's hvi marker.
                    shape(NWELL, "vdd", 4000, 0, 5000, 1000),
                ],
                Vec::new(),
            ),
            drawn("leaf", vec![shape(NWELL, "w", 0, 0, 500, 500)], Vec::new()),
            drawn("mid", Vec::new(), vec![placement("G1", "grand")]),
            drawn(
                "grand",
                vec![
                    shape(NWELL, "sub_vdd", 0, 0, 800, 800),
                    shape(NWELL, "inner", 2000, 0, 2800, 800),
                ],
                Vec::new(),
            ),
        ],
        "t",
    );

    let inst = |name: &str, module_name: &str, conns: &[(&str, &str)]| Instance {
        name: name.to_string(),
        module: module_name.to_string(),
        connections: conns
            .iter()
            .map(|(p, n)| Connection {
                port: (*p).to_string(),
                net: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let pkg = Package {
        top: "t".to_string(),
        modules: vec![
            module(
                "t",
                Netlist {
                    instances: vec![
                        inst("X1", "child_a", &[("vdd", "vdda")]),
                        inst("X2", "child_b", &[("vdd", "vdda")]),
                        inst("a/b", "leaf", &[]),
                        inst("X3", "mid", &[("vdd_mid", "vdda")]),
                    ],
                    ..Default::default()
                },
            ),
            module("child_a", Netlist::default()),
            module("child_b", Netlist::default()),
            module("leaf", Netlist::default()),
            module(
                "mid",
                Netlist {
                    instances: vec![inst("G1", "grand", &[("sub_vdd", "vdd_mid")])],
                    ..Default::default()
                },
            ),
            module("grand", Netlist::default()),
        ],
        ..Default::default()
    };

    let drawn_lib = DrawnLibrary {
        tree: &top_tree,
        package: &pkg,
    };
    let flat = <DrawnLibrary<'_> as Drawn<Infallible>>::flat(&drawn_lib, &[NWELL, "hvi"]).unwrap();
    let nets = <DrawnLibrary<'_> as Drawn<Infallible>>::nets(&drawn_lib).unwrap();
    let child_nets = <DrawnLibrary<'_> as Drawn<Infallible>>::child_nets(&drawn_lib).unwrap();
    let found_wells = wells_with_children(&flat, &*nets, &child_nets, NWELL).unwrap();
    let marker_shapes: Vec<&FlatShape> = flat.on("hvi").collect();
    let markers: Vec<Rect> = marker_shapes.iter().map(|s| s.rect).collect();
    let marker_holders: Vec<&str> = marker_shapes.iter().map(|s| s.instance.as_str()).collect();

    let children = HashMap::from([
        ("X1".to_string(), "//t:c1".to_string()),
        ("X2".to_string(), "//t:c2".to_string()),
        ("a/b".to_string(), "//t:leaf".to_string()),
        ("X3".to_string(), "//t:mid".to_string()),
    ]);
    let child_fields = HashMap::from([
        ("X1".to_string(), "first".to_string()),
        ("X2".to_string(), "second".to_string()),
        ("a/b".to_string(), "slashed".to_string()),
        ("X3".to_string(), "nested".to_string()),
    ]);

    let midway = at("midway");
    let states = [(
        &midway,
        by_net(&[
            ("vdda", 3.3),
            ("X2/body", 3.3),
            ("a/b/w", 1.2),
            ("X3/G1/inner", 2.5),
        ]),
    )];
    let found = findings_with_parts(
        &sky130a_rule(),
        &found_wells,
        &markers,
        &marker_holders,
        &flat.transforms,
        &children,
        &child_fields,
        &states,
        &[],
    )
    .unwrap();

    let by_item: HashMap<&str, &WellFinding> = found.iter().map(|f| (f.item.as_str(), f)).collect();
    let proto_rect = |x0, y0, x1, y1| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };

    // 1. "vdda": 5 wells:
    //    - merged parent+X1 well -> parent ""
    //    - X1 sibling well -> child X1
    //    - X2 mirrored+rotated unmarked 2-rect well -> child X2 (child-frame sorted rects)
    //    - X2 well covered by parent hvi -> parent "" (marked=true, top-frame rect)
    //    - X3/G1 sub_vdd well -> child X3 (local_net="vdd_mid")
    let vdda = by_item["vdda"];
    let expected_tol = signoff_holding::tolerance(&STATIC_RELTOL, &[3.3], || Ok(VNTOL))
        .unwrap_or_else(|never: Infallible| match never {});
    assert_eq!(vdda.beyond_v, 3.3 - expected_tol);
    assert_eq!(vdda.wells, 5);
    assert_eq!(vdda.marked, 1);
    assert_eq!(vdda.parts.len(), 5);

    // Part 0: merged parent + X1 well -> parent.
    assert_eq!(
        (
            vdda.parts[0].instance.as_str(),
            vdda.parts[0].field.as_str(),
            vdda.parts[0].child.as_str(),
            vdda.parts[0].local_net.as_str(),
            vdda.parts[0].marked,
        ),
        ("", "", "", "", false)
    );
    assert_eq!(
        vdda.parts[0].rects,
        vec![proto_rect(-1000, 0, 0, 1000), proto_rect(0, 0, 1000, 1000)]
    );

    // Part 1: unmerged sibling well in X1.
    assert_eq!(
        (
            vdda.parts[1].instance.as_str(),
            vdda.parts[1].field.as_str(),
            vdda.parts[1].child.as_str(),
            vdda.parts[1].local_net.as_str(),
            vdda.parts[1].marked,
        ),
        ("X1", "first", "//t:c1", "vdd", false)
    );
    assert_eq!(vdda.parts[1].rects, vec![proto_rect(3000, 0, 4000, 1000)]);

    // Part 2: mirrored+rotated 2-rect well in X2, sorted in X2's own frame.
    assert_eq!(
        (
            vdda.parts[2].instance.as_str(),
            vdda.parts[2].field.as_str(),
            vdda.parts[2].child.as_str(),
            vdda.parts[2].local_net.as_str(),
            vdda.parts[2].marked,
        ),
        ("X2", "second", "//t:c2", "vdd", false)
    );
    assert_eq!(
        vdda.parts[2].rects,
        vec![
            proto_rect(100, 200, 600, 900),
            proto_rect(600, 200, 1200, 900)
        ]
    );

    // Part 3: X2 well covered by PARENT's HV marker -> parent holds it.
    assert_eq!(
        (
            vdda.parts[3].instance.as_str(),
            vdda.parts[3].field.as_str(),
            vdda.parts[3].child.as_str(),
            vdda.parts[3].local_net.as_str(),
            vdda.parts[3].marked,
        ),
        ("", "", "", "", true)
    );
    assert_eq!(
        vdda.parts[3].rects,
        vec![proto_rect(
            well_c_top.x0,
            well_c_top.y0,
            well_c_top.x1,
            well_c_top.y1
        )]
    );

    // Part 4: X3's grandchild well on sub_vdd -> X3's local_net "vdd_mid".
    assert_eq!(
        (
            vdda.parts[4].instance.as_str(),
            vdda.parts[4].field.as_str(),
            vdda.parts[4].child.as_str(),
            vdda.parts[4].local_net.as_str(),
            vdda.parts[4].marked,
        ),
        ("X3", "nested", "//t:mid", "vdd_mid", false)
    );
    assert_eq!(vdda.parts[4].rects, vec![proto_rect(0, 0, 800, 800)]);

    // 2. "X2/body": covered by X2's OWN HV marker -> holder X2, marked=true, child frame.
    let x2_body = by_item["X2/body"];
    assert_eq!(x2_body.parts.len(), 1);
    assert_eq!(
        (
            x2_body.parts[0].instance.as_str(),
            x2_body.parts[0].field.as_str(),
            x2_body.parts[0].child.as_str(),
            x2_body.parts[0].local_net.as_str(),
            x2_body.parts[0].marked,
        ),
        ("X2", "second", "//t:c2", "body", true)
    );
    assert_eq!(
        x2_body.parts[0].rects,
        vec![proto_rect(2000, 0, 3000, 1000)]
    );

    // 3. "a/b/w": direct level-1 instance named "a/b" resolved without splitting '/'.
    let slashed = by_item["a/b/w"];
    assert_eq!(slashed.parts.len(), 1);
    assert_eq!(
        (
            slashed.parts[0].instance.as_str(),
            slashed.parts[0].field.as_str(),
            slashed.parts[0].child.as_str(),
            slashed.parts[0].local_net.as_str(),
        ),
        ("a/b", "slashed", "//t:leaf", "w")
    );
    assert_eq!(slashed.parts[0].rects, vec![proto_rect(0, 0, 500, 500)]);

    // 4. "X3/G1/inner": internal net inside grandchild -> local_net "G1/inner".
    let inner = by_item["X3/G1/inner"];
    assert_eq!(inner.parts.len(), 1);
    assert_eq!(
        (
            inner.parts[0].instance.as_str(),
            inner.parts[0].field.as_str(),
            inner.parts[0].child.as_str(),
            inner.parts[0].local_net.as_str(),
        ),
        ("X3", "nested", "//t:mid", "G1/inner")
    );
    assert_eq!(inner.parts[0].rects, vec![proto_rect(2000, 0, 2800, 800)]);
}

/// Literal level-1 `"A/B"` and nested `"A"` -> `"B"` with different port
/// bindings resolve to distinct top nets and distinct `WellPart`s in both
/// `wells_with_children` and `on_nets`, regardless of placement order.
#[test]
fn literal_slashed_and_nested_instances_resolve_without_collision() {
    use super::Library as DrawnLibrary;

    let leaf_cell = drawn(
        "leaf",
        vec![
            shape(NWELL, "p", 0, 0, 500, 500),
            shape(NWELL, "o", 1000, 0, 1500, 500),
        ],
        vec![],
    );
    let mid_cell = drawn("mid", vec![], vec![placement("B", "leaf")]);

    let p_nested = Placement {
        name: "A".to_string(),
        cell: "mid".to_string(),
        x: 0,
        y: 0,
        ..Default::default()
    };
    let p_literal = Placement {
        name: "A/B".to_string(),
        cell: "leaf".to_string(),
        x: 5000,
        y: 0,
        ..Default::default()
    };

    let leaf_mos = Device {
        name: "M1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "p".to_string(),
            g: "p".to_string(),
            s: "p".to_string(),
            b: "p".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut leaf_mod = module(
        "leaf",
        Netlist {
            devices: vec![leaf_mos],
            nets: vec!["p".to_string()],
            ..Default::default()
        },
    );
    leaf_mod.ports = vec![Port {
        name: "p".to_string(),
        ..Default::default()
    }];
    let inst = |name: &str, module_name: &str, conns: &[(&str, &str)]| Instance {
        name: name.to_string(),
        module: module_name.to_string(),
        connections: conns
            .iter()
            .map(|(p, n)| Connection {
                port: (*p).to_string(),
                net: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut mid_mod = module(
        "mid",
        Netlist {
            nets: vec!["mid_p".to_string()],
            instances: vec![inst("B", "leaf", &[("p", "mid_p")])],
            ..Default::default()
        },
    );
    mid_mod.ports = vec![Port {
        name: "mid_p".to_string(),
        ..Default::default()
    }];
    let top_mod = module(
        "top",
        Netlist {
            nets: vec!["n_nested".to_string(), "n_literal".to_string()],
            instances: vec![
                inst("A", "mid", &[("mid_p", "n_nested")]),
                inst("A/B", "leaf", &[("p", "n_literal")]),
            ],
            ..Default::default()
        },
    );
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, mid_mod, leaf_mod],
        ..Default::default()
    };
    let children = HashMap::from([
        ("A".to_string(), "//t:mid".to_string()),
        ("A/B".to_string(), "//t:leaf".to_string()),
    ]);
    let child_fields = HashMap::from([
        ("A".to_string(), "nested_f".to_string()),
        ("A/B".to_string(), "literal_f".to_string()),
    ]);
    let devices = signoff_devices::placed(&pkg).expect("placed devices");

    for (label, placements) in [
        (
            "nested_then_literal",
            vec![p_nested.clone(), p_literal.clone()],
        ),
        ("literal_then_nested", vec![p_literal, p_nested]),
    ] {
        let top_tree = library(
            vec![
                drawn("top", vec![], placements),
                mid_cell.clone(),
                leaf_cell.clone(),
            ],
            "top",
        );
        let drawn_lib = DrawnLibrary {
            tree: &top_tree,
            package: &pkg,
        };
        let flat = <DrawnLibrary<'_> as Drawn<Infallible>>::flat(&drawn_lib, &[NWELL]).unwrap();
        let nets = <DrawnLibrary<'_> as Drawn<Infallible>>::nets(&drawn_lib).unwrap();
        let child_nets = <DrawnLibrary<'_> as Drawn<Infallible>>::child_nets(&drawn_lib).unwrap();

        let found_wells = wells_with_children(&flat, &*nets, &child_nets, NWELL).unwrap();
        assert_eq!(found_wells.len(), 4, "{label}");
        let port_nested = found_wells
            .iter()
            .find(|w| w.net == "n_nested")
            .expect("n_nested well");
        let port_literal = found_wells
            .iter()
            .find(|w| w.net == "n_literal")
            .expect("n_literal well");
        assert_eq!(port_nested.instance, "A", "{label}");
        assert_eq!(port_nested.local_net, "mid_p", "{label}");
        assert_eq!(port_literal.instance, "A/B", "{label}");
        assert_eq!(port_literal.local_net, "p", "{label}");
        // Internal net `o` renders to `"A/B/o"` in both `A -> B` and literal
        // `A/B`: both wells conservatively clear child attribution.
        let colliding: Vec<&Well> = found_wells.iter().filter(|w| w.net == "A/B/o").collect();
        assert_eq!(colliding.len(), 2, "{label}");
        for w in &colliding {
            assert_eq!(w.instance, "", "{label}");
            assert_eq!(w.local_net, "", "{label}");
        }

        // `on_nets` also uses structural segments so devices in `A -> B` and
        // `A/B` bind to their own distinct top nets.
        let device_nets = on_nets(&*nets, &devices).unwrap();
        let mut by_flat: HashMap<&str, &str> = HashMap::new();
        for (net, flat_name, _) in &device_nets {
            by_flat.insert(*flat_name, net.as_str());
        }
        assert_eq!(by_flat["XA.XB.M1"], "n_nested", "{label}");
        assert_eq!(by_flat["XA/B.M1"], "n_literal", "{label}");

        let midway = at("midway");
        let states = [(
            &midway,
            by_net(&[("n_nested", 3.3), ("n_literal", 3.3), ("A/B/o", 3.3)]),
        )];
        let found = findings_with_parts(
            &sky130a_rule(),
            &found_wells,
            &[],
            &[],
            &flat.transforms,
            &children,
            &child_fields,
            &states,
            &[],
        )
        .unwrap();
        let by_item: HashMap<&str, &WellFinding> =
            found.iter().map(|f| (f.item.as_str(), f)).collect();
        assert_eq!(by_item["n_nested"].parts[0].instance, "A", "{label}");
        assert_eq!(by_item["n_nested"].parts[0].field, "nested_f", "{label}");
        assert_eq!(by_item["n_nested"].parts[0].local_net, "mid_p", "{label}");
        assert_eq!(by_item["n_literal"].parts[0].instance, "A/B", "{label}");
        assert_eq!(by_item["n_literal"].parts[0].field, "literal_f", "{label}");
        assert_eq!(by_item["n_literal"].parts[0].local_net, "p", "{label}");
        let amb_finding = by_item["A/B/o"];
        assert_eq!(amb_finding.parts.len(), 2, "{label}");
        for part in &amb_finding.parts {
            assert_eq!(part.instance, "", "{label}");
            assert_eq!(part.field, "", "{label}");
            assert_eq!(part.child, "", "{label}");
            assert_eq!(part.local_net, "", "{label}");
        }
    }
}

/// Unnamed direct placements (`&[""]`) and unnamed leaves below a named child
/// (`&["X1", ""]`) resolve port bindings through `Nets::at_segments` while
/// keeping legacy `FlatShape.path` and named-holder attribution unchanged.
#[test]
fn unnamed_direct_and_child_nested_placements_resolve_ports_and_holders() {
    use super::Library as DrawnLibrary;

    let leaf_cell = drawn("leaf", vec![shape(NWELL, "p", 0, 0, 500, 500)], vec![]);
    let mid_cell = drawn("mid", vec![], vec![placement("", "leaf")]);
    let top_tree = library(
        vec![
            drawn(
                "top",
                vec![],
                vec![
                    Placement {
                        name: String::new(),
                        cell: "leaf".to_string(),
                        x: 0,
                        y: 0,
                        ..Default::default()
                    },
                    Placement {
                        name: "X1".to_string(),
                        cell: "mid".to_string(),
                        x: 3000,
                        y: 0,
                        ..Default::default()
                    },
                ],
            ),
            mid_cell,
            leaf_cell,
        ],
        "top",
    );
    let inst = |name: &str, module_name: &str, conns: &[(&str, &str)]| Instance {
        name: name.to_string(),
        module: module_name.to_string(),
        connections: conns
            .iter()
            .map(|(p, n)| Connection {
                port: (*p).to_string(),
                net: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut leaf_mod = module(
        "leaf",
        Netlist {
            nets: vec!["p".to_string()],
            ..Default::default()
        },
    );
    leaf_mod.ports = vec![Port {
        name: "p".to_string(),
        ..Default::default()
    }];
    let mut mid_mod = module(
        "mid",
        Netlist {
            nets: vec!["x1_p".to_string()],
            instances: vec![inst("", "leaf", &[("p", "x1_p")])],
            ..Default::default()
        },
    );
    mid_mod.ports = vec![Port {
        name: "x1_p".to_string(),
        ..Default::default()
    }];
    let top_mod = module(
        "top",
        Netlist {
            nets: vec!["n_direct_unnamed".to_string(), "n_x1_unnamed".to_string()],
            instances: vec![
                inst("", "leaf", &[("p", "n_direct_unnamed")]),
                inst("X1", "mid", &[("x1_p", "n_x1_unnamed")]),
            ],
            ..Default::default()
        },
    );
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, mid_mod, leaf_mod],
        ..Default::default()
    };
    let drawn_lib = DrawnLibrary {
        tree: &top_tree,
        package: &pkg,
    };
    let flat = <DrawnLibrary<'_> as Drawn<Infallible>>::flat(&drawn_lib, &[NWELL]).unwrap();
    assert_eq!(flat.shapes.len(), 2);
    assert_eq!(flat.shapes[0].path, "");
    assert_eq!(flat.shapes[0].segments, vec![""]);
    assert_eq!(flat.shapes[0].instance, "");
    assert_eq!(flat.shapes[1].path, "X1");
    assert_eq!(flat.shapes[1].segments, vec!["X1", ""]);
    assert_eq!(flat.shapes[1].instance, "X1");

    let nets = <DrawnLibrary<'_> as Drawn<Infallible>>::nets(&drawn_lib).unwrap();
    let child_nets = <DrawnLibrary<'_> as Drawn<Infallible>>::child_nets(&drawn_lib).unwrap();
    let found_wells = wells_with_children(&flat, &*nets, &child_nets, NWELL).unwrap();
    assert_eq!(found_wells.len(), 2);
    assert_eq!(found_wells[0].net, "n_direct_unnamed");
    assert_eq!(found_wells[0].instance, "");
    assert_eq!(found_wells[0].local_net, "");
    assert_eq!(found_wells[1].net, "n_x1_unnamed");
    assert_eq!(found_wells[1].instance, "X1");
    assert_eq!(found_wells[1].local_net, "x1_p");
}

/// Missing or uninvertible placement transforms clear `instance`, `field`,
/// `child`, and `local_net` and keep top-frame rectangles.
#[test]
fn missing_or_uninvertible_transform_clears_well_part_holder() {
    let top_rect = Rect::new(1000, 2000, 1500, 2600);
    let well = Well {
        rects: vec![top_rect],
        net: "vdda".to_string(),
        instance: "X1".to_string(),
        local_net: "vdd".to_string(),
    };
    let children = HashMap::from([("X1".to_string(), "//t:c1".to_string())]);
    let child_fields = HashMap::from([("X1".to_string(), "first".to_string())]);
    let midway = at("midway");
    let states = [(&midway, by_net(&[("vdda", 3.3)]))];

    let missing: HashMap<String, Transform> = HashMap::new();
    let uninvertible = HashMap::from([(
        "X1".to_string(),
        Transform {
            x: i64::MIN,
            y: 0,
            rotation: 0,
            mirror: false,
        },
    )]);
    let expected_top = vec![ProtoRect {
        x0: top_rect.x0,
        y0: top_rect.y0,
        x1: top_rect.x1,
        y1: top_rect.y1,
        ..Default::default()
    }];

    for (label, transforms) in [("missing", &missing), ("uninvertible", &uninvertible)] {
        let found = findings_with_parts(
            &sky130a_rule(),
            std::slice::from_ref(&well),
            &[],
            &[],
            transforms,
            &children,
            &child_fields,
            &states,
            &[],
        )
        .unwrap();
        assert_eq!(found.len(), 1, "{label}");
        let part = &found[0].parts[0];
        assert_eq!(part.instance, "", "{label}");
        assert_eq!(part.field, "", "{label}");
        assert_eq!(part.child, "", "{label}");
        assert_eq!(part.local_net, "", "{label}");
        assert_eq!(part.rects, expected_top, "{label}");
    }
}
