// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where the devices' currents enter their nets, a MOSFET's at its fingers,
//! a resistor's at its strips' heads, a capacitor's at its plates and a
//! diode's at its diffusion and its tap, in a cell and in the cells that
//! it places; a cell's regions, its capacitors' plates and the cell read
//! flat: what entering_test.py and shapes_test.py held inlets.py's, since
//! deleted, and shapes.py's to, held here to the crate's, which the check's program
//! measures with (check.rs's `inlets`, `entering_of` and `Flat`). Each
//! cell is one that the check's fixtures' generator drew as the Python
//! test drew it (electromigration_fixtures.py), or one drawn here shape by
//! shape (`drawn`, `redrawn`, `unpinned`). A test of the crates' public functions apart from
//! their libraries' sources, so that it reruns none of the reports that
//! link them.

use std::collections::{HashMap, HashSet};

use buffa::Message;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Placement, Shape as ShapeMessage, TurnedDevice, cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkDiode,
    PdkResistor, Port, device, module,
};
use em_network::entering::{Face, Inlets};
use em_network::measuring::Entering;
use em_network::{MESH_ASPECT, MESH_SIZE, Raised as Built, Shape, networks, regions};
use geometry::Rect;
use pdk_rust_proto::ledare::{CapacitorLayout, Marker, Pdk};
use signoff_electromigration::{
    Flat, Measured, cell_of, entering_of, inlets, inlets_holding, inlets_holding_with_fingers,
    inlets_holding_with_modules, rules,
};
use signoff_readings::{At, Failure};
use tech::Tech;

/// The package whose fixtures these are.
const FIXTURES: &str = "ledare/toolbox/signoff/electromigration";

/// A milliampere, in amperes.
const MA: f64 = 1e-3;

/// The fixture `name`'s cells, circuit and descriptor on gf180mcuD
/// (signoff_fixtures' `drawn`, of which check_tests.rs's `fixture` holds a
/// copy of its own until the next MR that edits it).
fn fixture(name: &str) -> signoff_fixtures::Drawn {
    signoff_fixtures::drawn(FIXTURES, &format!("{name}_gf180mcuD"))
}

/// gf180mcuD's descriptor, as the fixtures hold it.
fn gf180() -> Pdk {
    signoff_fixtures::descriptor(FIXTURES, "plates_gf180mcuD")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// A cell's message of `shapes`, (layer, rectangle, net) each.
fn cell_message(
    name: &str,
    shapes: &[(&str, Rect, &str)],
    placements: Vec<Placement>,
) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: (shapes.iter())
                .map(|(layer, r, net)| ShapeMessage {
                    layer: layer.to_string(),
                    net: net.to_string(),
                    rect: buffa::MessageField::some(rect_message(r)),
                    ..Default::default()
                })
                .collect(),
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn rect_message(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// The tree of `cells`, the first its top, as the check reads a cell's
/// library.
fn tree_of(cells: Vec<CellMessage>) -> Tree {
    let top = cells[0].name.clone();
    let library = Library {
        cells,
        top,
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("the tree")
}

/// `package`'s top cell drawn of `shapes` alone.
fn drawn(package: &Package, shapes: &[(&str, Rect, &str)]) -> Tree {
    tree_of(vec![cell_message(&package.top, shapes, Vec::new())])
}

/// The fixture `name`'s top cell drawn again, of the shapes that `keep` keeps and
/// then of `added`, its pins and placements kept.
fn redrawn(name: &str, keep: impl Fn(&ShapeMessage) -> bool, added: &[(&str, Rect, &str)]) -> Tree {
    let mut library = signoff_fixtures::library(FIXTURES, &format!("{name}_gf180mcuD"));
    let top = library.top.clone();
    let cell = (library.cells.iter_mut())
        .find(|c| c.name == top)
        .expect("the top cell");
    let Some(cell::Body::Geometry(geometry)) = &mut cell.body else {
        panic!("the top cell isn't drawn here");
    };
    geometry.shapes.retain(|s| keep(s));
    for (layer, r, net) in added {
        geometry.shapes.push(ShapeMessage {
            layer: layer.to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(rect_message(r)),
            ..Default::default()
        });
    }
    Tree::read(library.encode_to_vec()).expect("the tree")
}

/// The fixture `name`'s top cell drawn again without its pins.
fn unpinned(name: &str) -> Tree {
    let mut library = signoff_fixtures::library(FIXTURES, &format!("{name}_gf180mcuD"));
    let top = library.top.clone();
    let cell = (library.cells.iter_mut())
        .find(|c| c.name == top)
        .expect("the top cell");
    let Some(cell::Body::Geometry(geometry)) = &mut cell.body else {
        panic!("the top cell isn't drawn here");
    };
    geometry.pins.clear();
    Tree::read(library.encode_to_vec()).expect("the tree")
}

/// A cell's top cell flat, as the check reads it.
fn flat(tree: &Tree, package: &Package) -> Flat {
    Flat::of(tree, package).expect("flat")
}

/// The inlets of `tree`'s top cell, whose circuit is `package`.
fn inlets_of(tree: &Tree, package: &Package, pdk: &Pdk, poly: bool) -> Result<Inlets, Failure> {
    inlets(tree, package, pdk, &flat(tree, package), poly)
}

/// What enters `tree`'s top cell's nets where its devices draw `measured`.
fn entering(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    measured: &Measured,
) -> Result<Entering, Failure> {
    let found = inlets_of(tree, package, pdk, false)?;
    entering_of(&found, &at(), measured)
}

fn at() -> At {
    At {
        state: "midway".to_string(),
        condition: String::new(),
    }
}

/// Devices' terminals' currents at a DC state.
fn held(devices: &[(&str, &[(&str, f64)])]) -> Measured {
    Measured::Held(
        (devices.iter())
            .map(|(d, t)| {
                let terminals = t.iter().map(|(t, v)| (t.to_string(), *v)).collect();
                (d.to_string(), terminals)
            })
            .collect(),
    )
}

/// A device's name and its terminals' currents at each time of a period.
type Waveforms<'a> = (&'a str, &'a [(&'a str, Vec<f64>)]);

/// A device's name and its terminals' currents, owned.
type Owned<'a> = (&'a str, Vec<(&'a str, Vec<f64>)>);

/// Devices' terminals' currents at each of `times` of a period.
fn cycled(times: &[f64], devices: &[Waveforms<'_>]) -> Measured {
    Measured::Cycled {
        times: times.to_vec(),
        currents: (devices.iter())
            .map(|(d, t)| {
                let terminals = (t.iter())
                    .map(|(t, v)| (t.to_string(), v.clone()))
                    .collect();
                (d.to_string(), terminals)
            })
            .collect(),
    }
}

/// testing.py's `through_inverter`: `amperes` from vdd through MP and MN to
/// vss, into each terminal.
fn through_inverter(amperes: f64) -> Vec<(&'static str, Vec<(&'static str, f64)>)> {
    vec![
        (
            "MP",
            vec![("s", amperes), ("d", -amperes), ("g", 0.0), ("b", 0.0)],
        ),
        (
            "MN",
            vec![("d", amperes), ("s", -amperes), ("g", 0.0), ("b", 0.0)],
        ),
    ]
}

fn held_of(devices: &[(&'static str, Vec<(&'static str, f64)>)]) -> Measured {
    let named: Vec<(&str, &[(&str, f64)])> =
        devices.iter().map(|(d, t)| (*d, t.as_slice())).collect();
    held(&named)
}

/// A DC state's amperes into each region, by region.
fn steady(found: &Entering) -> HashMap<i64, f64> {
    (found.amperes.iter())
        .map(|(region, values)| (*region, values[0]))
        .collect()
}

/// `value` in mA, rounded to nine places, as the Python's `round(a / MA, 9)`.
fn rounded(value: f64) -> f64 {
    ((value / MA) * 1e9).round() / 1e9
}

/// The words of what the check reported.
fn reported<T: std::fmt::Debug>(found: Result<T, Failure>) -> String {
    match found {
        Err(Failure::Reported(words)) => words,
        other => panic!("not reported: {other:?}"),
    }
}

fn close(a: f64, b: f64, delta: f64) -> bool {
    (a - b).abs() <= delta
}

/// Whether `a` and `b` agree to seven places, as `assertAlmostEqual`.
fn almost(a: f64, b: f64) -> bool {
    ((a - b) * 1e7).round() == 0.0
}

/// NumPy's `assert_allclose` of its default tolerance, 1e-7 of `b`.
fn all_close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| (x - y).abs() <= 1e-7 * y.abs())
}

/// A MOSFET's source and drain currents enter at its diffusions, each
/// region by its own first shape: the inverter's vdd's out of the net,
/// vss's into it, and y's none (entering_test.py's
/// `test_a_mosfets_current_enters_at_its_source_and_drain`).
#[test]
fn a_mosfet_s_current_enters_at_its_source_and_drain() {
    let f = fixture("inverter");
    let found = entering(&f.tree, &f.package, &f.pdk, &held_of(&through_inverter(MA))).unwrap();
    let shapes = flat(&f.tree, &f.package).shapes;
    let region_of = regions(&shapes);
    let mut by_net: HashMap<String, f64> = HashMap::new();
    for (region, amperes) in steady(&found) {
        let k = region as usize;
        *by_net.entry(shapes[k].net.to_string()).or_default() += amperes;
        assert_eq!(region_of[&k], k);
    }
    assert!(almost(by_net["vdd"], -MA), "{by_net:?}");
    assert!(almost(by_net["vss"], MA), "{by_net:?}");
    assert!(almost(by_net["y"], 0.0), "{by_net:?}");
}

/// A resistor's current enters at its strips' heads, half at each strip's
/// (entering_test.py's `test_a_resistors_current_enters_at_its_heads`).
#[test]
fn a_resistor_s_current_enters_at_its_heads() {
    let f = fixture("body_resistor");
    let currents = held(&[("R1", &[("a", MA), ("b", -MA), ("body", 0.0)])]);
    let found = entering(&f.tree, &f.package, &f.pdk, &currents).unwrap();
    let shapes = flat(&f.tree, &f.package).shapes;
    let mut heads: HashMap<String, Vec<f64>> = HashMap::new();
    for (region, amperes) in steady(&found) {
        let net = shapes[region as usize].net.to_string();
        heads.entry(net).or_default().push(amperes / MA);
    }
    for values in heads.values_mut() {
        values.sort_by(f64::total_cmp);
    }
    assert_eq!(heads["a"], [-0.5, -0.5]);
    assert_eq!(heads["b"], [0.5, 0.5]);
}

/// A resistor that draws current where the cell has none of its strips is
/// reported, rather than losing its current; one that draws none isn't
/// (entering_test.py's `test_a_resistor_without_strips`).
#[test]
fn a_resistor_without_strips() {
    let f = fixture("body_resistor");
    let empty = drawn(&f.package, &[]);
    let words = reported(entering(
        &empty,
        &f.package,
        &f.pdk,
        &held(&[("R1", &[("a", MA), ("b", -MA)])]),
    ));
    assert_eq!(
        words,
        "R1, a resistor between a and b, draws current, and the cell has none of its strips, \
         the bodies of the PDK's resistor cells between heads of its nets"
    );
    let quiet = entering(
        &empty,
        &f.package,
        &f.pdk,
        &held(&[("R1", &[("a", 0.0), ("b", 0.0)])]),
    );
    assert!(quiet.unwrap().amperes.is_empty());
}

/// A gate's current enters the poly over its fingers' channels, and a
/// bulk's the tap of its net nearest each finger: the inverter's PMOS's the
/// n-well's tap, vdd's, and its NMOS's vss's (entering_test.py's
/// `test_a_mosfets_gate_and_bulk`).
#[test]
fn a_mosfet_s_gate_and_bulk() {
    let f = fixture("inverter");
    let currents = held(&[
        (
            "MP",
            &[("d", 0.0), ("g", 2.0 * MA), ("s", 0.0), ("b", 3.0 * MA)],
        ),
        (
            "MN",
            &[("d", 0.0), ("g", 5.0 * MA), ("s", 0.0), ("b", 7.0 * MA)],
        ),
    ]);
    let found = entering(&f.tree, &f.package, &f.pdk, &currents).unwrap();
    let shapes = flat(&f.tree, &f.package).shapes;
    let mut by: HashMap<(String, String), f64> = HashMap::new();
    for (region, amperes) in steady(&found) {
        let s = &shapes[region as usize];
        *by.entry((s.net.to_string(), s.layer.to_string()))
            .or_default() += amperes / MA;
    }
    let of = |net: &str, layer: &str| by[&(net.to_string(), layer.to_string())];
    assert!(almost(of("a", "poly"), -7.0), "{by:?}");
    assert!(almost(of("vdd", "tap"), -3.0), "{by:?}");
    assert!(almost(of("vss", "tap"), -7.0), "{by:?}");
}

/// The faces of poly where poly is meshed, sorted by their lower left
/// corners.
fn poly_faces(found: &Inlets) -> Vec<Rect> {
    let mut faces: Vec<Rect> = (found.faces.iter())
        .filter(|f| f.layer == "poly")
        .map(|f| f.rect)
        .collect();
    faces.sort_by_key(|r| (r.x0, r.y0));
    faces
}

/// Where poly is meshed, a gate's current enters over its finger's whole
/// channel, whichever of the poly's shapes over it a face names: the
/// inverter's gates drawn each in two rectangles that meet halfway along
/// their channels have the faces that they have drawn whole
/// (entering_test.py's `test_a_gate_enters_over_its_whole_channel`).
#[test]
fn a_gate_enters_over_its_whole_channel() {
    let f = fixture("inverter");
    let mut channels: Vec<Rect> = (tree_fingers::of_tree(&f.tree, &f.package, &f.pdk.layout)
        .expect("fingers"))
    .into_iter()
    .map(|finger| finger.channel)
    .collect();
    channels.sort_by_key(|r| (r.x0, r.y0));
    let whole = poly_faces(&inlets_of(&f.tree, &f.package, &f.pdk, true).unwrap());
    assert_eq!(whole, channels);
    // Each poly shape over a channel split across it at the channel's middle.
    let shapes = flat(&f.tree, &f.package).shapes;
    let mut split: Vec<(String, Rect, String)> = Vec::new();
    for s in &shapes {
        let over: Vec<&Rect> = (channels.iter())
            .filter(|c| &*s.layer == "poly" && s.rect.overlaps(c))
            .collect();
        let (layer, net) = (s.layer.to_string(), s.net.to_string());
        let r = s.rect;
        match over.first() {
            None => split.push((layer, r, net)),
            Some(c) if c.height() >= c.width() => {
                let middle = c.cy();
                split.push((layer.clone(), rect(r.x0, r.y0, r.x1, middle), net.clone()));
                split.push((layer, rect(r.x0, middle, r.x1, r.y1), net));
            }
            Some(c) => {
                let middle = c.cx();
                split.push((layer.clone(), rect(r.x0, r.y0, middle, r.y1), net.clone()));
                split.push((layer, rect(middle, r.y0, r.x1, r.y1), net));
            }
        }
    }
    let split: Vec<(&str, Rect, &str)> = (split.iter())
        .map(|(l, r, n)| (l.as_str(), *r, n.as_str()))
        .collect();
    let tree = drawn(&f.package, &split);
    assert_eq!(
        poly_faces(&inlets_of(&tree, &f.package, &f.pdk, true).unwrap()),
        whole
    );
}

/// With `held_heads`, a resistor's ends enter over the whole of a head that
/// its class's model holds, which `Inlets.held` names; by default, as the
/// poly checks take it, where its body meets it (entering_test.py's
/// `test_a_head_that_its_model_holds`).
#[test]
fn a_head_that_its_model_holds() {
    let f = fixture("body_resistor");
    let read = flat(&f.tree, &f.package);
    let mut heads: Vec<Rect> = (read.shapes.iter())
        .filter(|s| &*s.layer == "poly" && (&*s.net == "a" || &*s.net == "b"))
        .map(|s| s.rect)
        .collect();
    heads.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
    let holding = inlets_holding(&f.tree, &f.package, &f.pdk, &read, true, true).unwrap();
    let faces: HashMap<i64, Rect> = holding.faces.iter().map(|f| (f.key, f.rect)).collect();
    let mut found: Vec<Rect> = holding.held.iter().map(|k| faces[k]).collect();
    found.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
    assert_eq!(found, heads);
    let edge = inlets(&f.tree, &f.package, &f.pdk, &read, true).unwrap();
    assert!(edge.held.is_empty());
    assert!(
        edge.faces
            .iter()
            .all(|f| f.rect.width().min(f.rect.height()) == 1)
    );
}

/// Each inlet's entry, in their order: a finger's channel for its source,
/// drain, gate and bulk, the poly over it; a resistor's ends at its
/// strips' edges with their heads, its body over the strip
/// (entering_test.py's `test_where_each_terminal_enters`).
#[test]
fn where_each_terminal_enters() {
    let f = fixture("inverter");
    let shapes = flat(&f.tree, &f.package).shapes;
    let found = inlets_of(&f.tree, &f.package, &f.pdk, false).unwrap();
    assert_eq!(found.entries.len(), found.inlets.len());
    let channels: Vec<Rect> = (shapes.iter())
        .filter(|s| &*s.layer == "poly" && &*s.net == "a")
        .map(|s| s.rect)
        .collect();
    for (inlet, entry) in found.inlets.iter().zip(&found.entries) {
        assert!(
            channels.iter().any(|c| c.contains(entry)),
            "{}: {entry:?}",
            inlet.terminal
        );
    }
    let r = fixture("body_resistor");
    let strip = flat(&r.tree, &r.package).shapes;
    let bodies: Vec<Rect> = strip
        .iter()
        .filter(|s| s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    let found = inlets_of(&r.tree, &r.package, &r.pdk, false).unwrap();
    assert!(!found.inlets.is_empty());
    for (inlet, entry) in found.inlets.iter().zip(&found.entries) {
        if inlet.terminal == "body" {
            assert!(bodies.contains(entry), "{entry:?}");
        } else {
            assert_eq!(entry.width().min(entry.height()), 1, "{entry:?}");
            assert!(bodies.iter().any(|b| b.touches(entry)), "{entry:?}");
        }
    }
}

/// A resistor's body current, over an activity the charge of its
/// capacitance to the well, enters the tap of its body's net nearest each
/// strip, shared by its strips; a farther tap gets none
/// (entering_test.py's
/// `test_a_resistors_body_current_enters_at_the_nearest_tap`).
#[test]
fn a_resistor_s_body_current_enters_at_the_nearest_tap() {
    let f = fixture("body_resistor");
    let drawing = flat(&f.tree, &f.package).shapes;
    let rects: Vec<Rect> = drawing.iter().map(|s| s.rect).collect();
    let box_ = Rect::bounding(rects).expect("the drawing's box");
    // The strips without the drawing's own taps, so that the two below are
    // the body's only ones.
    let kept = drawing.iter().filter(|s| &*s.layer != "tap").count();
    let near = rect(box_.x0, box_.y1 + 1000, box_.x1, box_.y1 + 1500);
    let far = rect(box_.x0, box_.y1 + 50000, box_.x1, box_.y1 + 50500);
    let tree = redrawn(
        "body_resistor",
        |s| s.layer != "tap",
        &[("tap", near, "vss"), ("tap", far, "vss")],
    );
    let (near, far) = (kept, kept + 1);
    let currents = held(&[("R1", &[("a", MA), ("b", -3.0 * MA), ("body", 2.0 * MA)])]);
    let found = steady(&entering(&tree, &f.package, &f.pdk, &currents).unwrap());
    let region_of = regions(&flat(&tree, &f.package).shapes);
    assert!(
        almost(found[&(region_of[&near] as i64)] / MA, -2.0),
        "{found:?}"
    );
    assert!(!found.contains_key(&(region_of[&far] as i64)), "{found:?}");
}

/// The capacitor's top plates on capm, and the faces of each plate.
fn tops_of(shapes: &[Shape]) -> Vec<usize> {
    (shapes.iter().enumerate())
        .filter(|(_, s)| &*s.layer == "capm")
        .map(|(k, _)| k)
        .collect()
}

/// A capacitor's current enters its plates over the area where they face
/// each other, its top plate's and its bottom plate's under it, shared by
/// its top plates' areas: its multipliers', which share one bottom plate,
/// half each (entering_test.py's
/// `test_a_capacitors_current_enters_where_its_plates_face`).
#[test]
fn a_capacitor_s_current_enters_where_its_plates_face() {
    let f = fixture("plates");
    let shapes = flat(&f.tree, &f.package).shapes;
    let currents = held(&[("C1", &[("a", MA), ("b", -MA)])]);
    let found = entering(&f.tree, &f.package, &f.pdk, &currents).unwrap();
    let tops = tops_of(&shapes);
    assert_eq!(tops.len(), 2);
    let faces = em_network::entering::plates(&shapes, &f.pdk.layout).unwrap();
    let keys: Vec<usize> = faces.iter().map(|(top, _)| top.key as usize).collect();
    assert_eq!(keys, tops);
    let bottoms: HashSet<usize> = faces.iter().map(|(_, under)| under.plate).collect();
    let [bottom] = bottoms.into_iter().collect::<Vec<_>>()[..] else {
        panic!("one bottom plate");
    };
    assert_eq!((&*shapes[bottom].layer, &*shapes[bottom].net), ("m4", "b"));
    let under: Vec<i64> = faces.iter().map(|(_, face)| face.key).collect();
    let n = shapes.len() as i64;
    assert_eq!(
        under,
        tops.iter().map(|&k| n + k as i64).collect::<Vec<_>>()
    );
    let found: HashMap<i64, f64> = steady(&found)
        .into_iter()
        .map(|(k, a)| (k, rounded(a)))
        .collect();
    let expected = HashMap::from([
        (tops[0] as i64, -0.5),
        (tops[1] as i64, -0.5),
        (under[0], 0.5),
        (under[1], 0.5),
    ]);
    assert_eq!(found, expected);
}

/// Two capacitors of different top plates' nets that share a bottom plate
/// let each its bottom plate's current in under its own top plate, not
/// under both (entering_test.py's `test_two_capacitors_on_one_bottom_plate`,
/// of inverters.py's `drawn_capacitors`, the same shapes with a pin over
/// each top plate).
#[test]
fn two_capacitors_on_one_bottom_plate() {
    let f = fixture("capacitors");
    // The cell as the Python drew it, without the fixture's pins.
    let tree = unpinned("capacitors");
    let read = flat(&tree, &f.package);
    assert!(read.pins.is_empty());
    let currents = held(&[
        ("C1", &[("a", MA), ("b", -MA)]),
        ("C2", &[("a", 2.0 * MA), ("b", -2.0 * MA)]),
    ]);
    let found = entering(&tree, &f.package, &f.pdk, &currents).unwrap();
    let n = read.shapes.len() as i64;
    let (first, second) = (1, 2);
    let found: HashMap<i64, f64> = steady(&found)
        .into_iter()
        .map(|(k, a)| (k, rounded(a)))
        .collect();
    let expected = HashMap::from([
        (first, -1.0),
        (second, -2.0),
        (n + first, 1.0),
        (n + second, 2.0),
    ]);
    assert_eq!(found, expected);
    let tech = Tech::new(f.pdk.clone()).expect("the rules");
    let cell = cell_of(&read, &f.pdk, &[]).expect("the cell");
    let rules = rules(&tech, &read.shapes, false).expect("the rules");
    let built = networks(&cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("the networks");
    let b = built.iter().find(|n| n.net == "b").expect("b's network");
    let keys: HashSet<i64> = b.contacts.iter().map(|(k, _)| *k).collect();
    assert_eq!(keys, HashSet::from([n + first, n + second]));
}

/// A top plate over bottom plates of two nets, and plates that the module's
/// capacitors on their nets don't have as many of, are refused
/// (entering_test.py's `test_what_a_capacitors_plates_refuse`).
#[test]
fn what_a_capacitor_s_plates_refuse() {
    let f = fixture("plates");
    let shapes = |drawn: &[(&str, Rect, &str)]| -> Vec<Shape> {
        (drawn.iter())
            .map(|(layer, r, net)| Shape {
                layer: (*layer).into(),
                rect: *r,
                net: (*net).into(),
            })
            .collect()
    };
    let two = shapes(&[
        ("m4", rect(0, 0, 6000, 14000), "b"),
        ("m4", rect(6000, 0, 14000, 14000), "c"),
        ("capm", rect(2000, 2000, 12000, 12000), "a"),
    ]);
    match em_network::entering::plates(&two, &f.pdk.layout) {
        Err(Built::Electromigration(words)) => {
            assert_eq!(
                words,
                "the capacitor's top plate of a at (2, 2)-(12, 12) um is over b and c m4 of a net, \
                 its bottom plate, not one"
            );
        }
        other => panic!("{other:?}"),
    }
    // One top plate, where C1 has two multipliers.
    let one = drawn(
        &f.package,
        &[
            ("m4", rect(0, 0, 14000, 14000), "b"),
            ("capm", rect(2000, 2000, 12000, 12000), "a"),
        ],
    );
    let words = reported(inlets_of(&one, &f.package, &f.pdk, false));
    assert_eq!(
        words,
        "the cell has 1 capacitor top plates of a over bottom plates of b, where the \
             module's capacitors on them (C1) have 2"
    );
}

/// A resistor or a capacitor that draws less than 1 pA at every time draws
/// none, where it has its strips or its plates too; one that draws 1 pA, at
/// a DC state or at any time of a period, draws it, shared by its two top
/// plates, out of the capacitor into a and into it from b
/// (entering_test.py's `test_a_passive_that_draws_less_than_a_picoampere`).
#[test]
fn a_passive_that_draws_less_than_a_picoampere() {
    let f = fixture("plates");
    let shapes = flat(&f.tree, &f.package).shapes;
    let n = shapes.len() as i64;
    let tops: Vec<i64> = tops_of(&shapes).into_iter().map(|k| k as i64).collect();
    let bottoms: Vec<i64> = tops.iter().map(|k| n + k).collect();
    let entered = |measured: &Measured| entering(&f.tree, &f.package, &f.pdk, measured).unwrap();
    let quiet = entered(&held(&[("C1", &[("a", 3e-13), ("b", -3e-13)])]));
    assert!(quiet.amperes.is_empty());
    let times = [0.0, 0.5e-9, 1e-9];
    let low = vec![0.0, 5e-13, -5e-13];
    let minus = |v: &[f64]| v.iter().map(|x| -x).collect::<Vec<f64>>();
    let quiet = entered(&cycled(
        &times,
        &[("C1", &[("a", low.clone()), ("b", minus(&low))])],
    ));
    assert!(quiet.amperes.is_empty());
    let all: HashSet<i64> = tops.iter().chain(&bottoms).copied().collect();
    let steady_found = entered(&held(&[("C1", &[("a", 1e-12), ("b", -1e-12)])]));
    let found = steady(&steady_found);
    assert_eq!(found.keys().copied().collect::<HashSet<i64>>(), all);
    for (top, bottom) in tops.iter().zip(&bottoms) {
        assert!(close(found[top], -5e-13, 1e-24), "{}", found[top]);
        assert!(close(found[bottom], 5e-13, 1e-24), "{}", found[bottom]);
    }
    let pulse = vec![0.0, 2e-12, 0.0];
    let drawn = entered(&cycled(
        &times,
        &[("C1", &[("a", pulse.clone()), ("b", minus(&pulse))])],
    ));
    let found: HashMap<i64, Vec<f64>> = drawn.amperes.into_iter().collect();
    assert_eq!(found.keys().copied().collect::<HashSet<i64>>(), all);
    let half: Vec<f64> = pulse.iter().map(|p| p / 2.0).collect();
    for (top, bottom) in tops.iter().zip(&bottoms) {
        assert!(all_close(&found[top], &minus(&half)), "{:?}", found[top]);
        assert!(all_close(&found[bottom], &half), "{:?}", found[bottom]);
    }
}

/// Any of a device's currents of 1 pA or more, either way, at any time,
/// draws; less is none (entering_test.py's `test_what_draws_current`, of
/// the deleted inlets.py's `_draws`, held here through what a capacitor
/// lets in).
#[test]
fn what_draws_current() {
    let f = fixture("plates");
    let times = [0.0, 0.5e-9, 1e-9];
    let entered = |a: Vec<f64>| {
        let b: Vec<f64> = a.iter().map(|x| -x).collect();
        entering(
            &f.tree,
            &f.package,
            &f.pdk,
            &cycled(&times, &[("C1", &[("a", a), ("b", b)])]),
        )
        .unwrap()
    };
    assert!(!entered(vec![0.0, 1e-12, 0.0]).amperes.is_empty());
    assert!(!entered(vec![0.0, -1e-12, 0.0]).amperes.is_empty());
    assert!(entered(vec![9.99e-13, 0.0, -9.99e-13]).amperes.is_empty());
    // A current of one terminal alone, only ever out of it: `_draws` of
    // one array, of -1 pA at one time.
    let alone = cycled(&times, &[("C1", &[("a", vec![0.0, -1e-12, 0.0])])]);
    let found = entering(&f.tree, &f.package, &f.pdk, &alone).unwrap();
    assert!(!found.amperes.is_empty());
    let none = entering(&f.tree, &f.package, &f.pdk, &held(&[])).unwrap();
    assert!(none.amperes.is_empty());
    // C1 there, of no terminal's currents: `_draws` of none.
    let silent = entering(&f.tree, &f.package, &f.pdk, &cycled(&times, &[("C1", &[])])).unwrap();
    assert!(silent.amperes.is_empty());
}

/// What a passive that draws less than 1 pA at every time would let in is
/// kept apart, by its size, region by region, at a DC state and at each
/// time of a period: C2's 0.4 pA, out of b under its top plate and into its
/// top plate from a2; C1's 1.2 pA is let in, and leaves nothing out
/// (entering_test.py's `test_what_the_floor_leaves_out`).
#[test]
fn what_the_floor_leaves_out() {
    let f = fixture("capacitors");
    let n = flat(&f.tree, &f.package).shapes.len() as i64;
    let (first, second) = (1, 2);
    let entered = |measured: &Measured| entering(&f.tree, &f.package, &f.pdk, measured).unwrap();
    let found = entered(&held(&[
        ("C1", &[("a", 1.2e-12), ("b", -1.2e-12)]),
        ("C2", &[("a", -4e-13), ("b", 4e-13)]),
    ]));
    let amperes = steady(&found);
    assert_eq!(
        amperes.keys().copied().collect::<HashSet<i64>>(),
        HashSet::from([first, n + first])
    );
    assert!(close(amperes[&(n + first)], 1.2e-12, 1e-24));
    let left: HashSet<i64> = found.left_out.keys().copied().collect();
    assert_eq!(left, HashSet::from([second, n + second]));
    for region in [second, n + second] {
        assert!(close(found.left_out[&region][0], 4e-13, 1e-24));
    }
    let times = [0.0, 0.5e-9, 1e-9];
    let low = [0.0, 4e-13, -3e-13];
    let scaled = |by: f64| low.iter().map(|x| x * by).collect::<Vec<f64>>();
    let pulsed = entered(&cycled(
        &times,
        &[
            ("C1", &[("a", scaled(3.0)), ("b", scaled(-3.0))]),
            ("C2", &[("a", scaled(1.0)), ("b", scaled(-1.0))]),
        ],
    ));
    let keys: HashSet<i64> = pulsed.amperes.iter().map(|(k, _)| *k).collect();
    assert_eq!(keys, HashSet::from([first, n + first]));
    let left: HashSet<i64> = pulsed.left_out.keys().copied().collect();
    assert_eq!(left, HashSet::from([second, n + second]));
    let sizes: Vec<f64> = low.iter().map(|x| x.abs()).collect();
    for region in [second, n + second] {
        assert!(
            all_close(&pulsed.left_out[&region], &sizes),
            "{:?}",
            pulsed.left_out[&region]
        );
    }
    // Every passive drawing 1 pA or more, nothing is left out.
    let drawn = entered(&held(&[
        ("C1", &[("a", 1.2e-12), ("b", -1.2e-12)]),
        ("C2", &[("a", -2e-12), ("b", 2e-12)]),
    ]));
    assert!(drawn.left_out.is_empty());
}

/// A current that isn't finite is reported where the check reads it, as a
/// MOSFET's drain's, and refuses nothing where it doesn't, as the
/// inverter's bulks' without the cell's taps, whose current enters nowhere
/// in the cell (entering_test.py's
/// `test_a_current_that_isnt_finite_where_the_check_reads_it`).
#[test]
fn a_current_that_isn_t_finite_where_the_check_reads_it() {
    let f = fixture("inverter");
    let untapped = redrawn("inverter", |s| s.layer != "tap", &[]);
    let with = |changes: &[(&'static str, &'static str, f64)]| {
        let mut devices = through_inverter(MA);
        for (device, terminal, value) in changes {
            let (_, terminals) = devices.iter_mut().find(|(d, _)| d == device).unwrap();
            terminals.iter_mut().find(|(t, _)| t == terminal).unwrap().1 = *value;
        }
        held_of(&devices)
    };
    let bulks = with(&[("MN", "b", f64::NAN), ("MP", "b", f64::INFINITY)]);
    let found = steady(&entering(&untapped, &f.package, &f.pdk, &bulks).unwrap());
    let finite = steady(
        &entering(
            &untapped,
            &f.package,
            &f.pdk,
            &held_of(&through_inverter(MA)),
        )
        .unwrap(),
    );
    // Each region's amperes, rounded, by region, each a finite current.
    let round = |m: HashMap<i64, f64>| -> Vec<(i64, f64)> {
        let mut v: Vec<(i64, f64)> = m.into_iter().map(|(k, a)| (k, rounded(a))).collect();
        assert!(v.iter().all(|(_, a)| a.is_finite()), "{v:?}");
        v.sort_by_key(|(k, _)| *k);
        v
    };
    assert_eq!(round(found), round(finite));
    let drain = with(&[
        ("MN", "b", f64::NAN),
        ("MP", "b", f64::INFINITY),
        ("MN", "d", f64::NAN),
    ]);
    let words = reported(entering(&untapped, &f.package, &f.pdk, &drain));
    assert_eq!(
        words,
        "MN's current into its d is nan, not a finite current"
    );
    let bulk = held(&[("MN", &[("b", f64::NAN)])]);
    let words = reported(entering(&f.tree, &f.package, &f.pdk, &bulk));
    assert_eq!(
        words,
        "MN's current into its b is nan, not a finite current"
    );
}

/// A capacitor that draws current where the cell has none of its plates is
/// reported, rather than losing its current; one that draws none, as at a
/// DC state, isn't (entering_test.py's `test_a_capacitor_without_plates`).
#[test]
fn a_capacitor_without_plates() {
    let f = fixture("plates");
    let empty = drawn(&f.package, &[]);
    let words = reported(entering(
        &empty,
        &f.package,
        &f.pdk,
        &held(&[("C1", &[("a", MA), ("b", -MA)])]),
    ));
    assert_eq!(
        words,
        "C1, a capacitor between a and b, draws current, and the cell has none of its plates, \
         the PDK's MIM capacitors' top plates over bottom plates of its nets"
    );
    let quiet = entering(
        &empty,
        &f.package,
        &f.pdk,
        &held(&[("C1", &[("a", 0.0), ("b", 0.0)])]),
    );
    assert!(quiet.unwrap().amperes.is_empty());
}

/// A device of a kind whose current the check doesn't let in, an ideal
/// element, which no module that a layout draws has, is reported where it
/// draws current, rather than losing it (entering_test.py's
/// `test_another_kind_that_draws_current`).
#[test]
fn another_kind_that_draws_current() {
    let f = fixture("inverter");
    let mut found = inlets_of(&f.tree, &f.package, &f.pdk, false).unwrap();
    found.kinds.push(("R9".to_string(), Some("ideal_resistor")));
    let words = reported(entering_of(
        &found,
        &at(),
        &held(&[("R9", &[("a", MA), ("b", -MA)])]),
    ));
    assert_eq!(
        words,
        "R9, a ideal_resistor, draws current, and the check knows only how MOSFETs', \
             resistors', capacitors' and diodes' enters their nets"
    );
}

/// A child's resistor whose ends its parent ties to one net lets its
/// current in at each end's head, not both at one; a child's capacitor at
/// its plates, on the parent's nets (entering_test.py's
/// `test_a_resistor_and_a_capacitor_in_a_child`).
#[test]
fn a_resistor_and_a_capacitor_in_a_child() {
    let f = fixture("passives_parent");
    let currents = held(&[
        ("XX1.R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("XX2.C1", &[("a", 2.0 * MA), ("b", -2.0 * MA)]),
    ]);
    let found = steady(&entering(&f.tree, &f.package, &f.pdk, &currents).unwrap());
    let shapes = flat(&f.tree, &f.package).shapes;
    let own = |k: i64| (k as usize) < shapes.len();
    let mut heads: Vec<f64> = (found.iter())
        .filter(|(k, _)| own(**k) && &*shapes[**k as usize].net == "n")
        .map(|(_, a)| rounded(*a))
        .collect();
    heads.sort_by(f64::total_cmp);
    assert_eq!(heads, [-0.5, -0.5, 0.5, 0.5]);
    let tops: Vec<(i64, f64)> = (found.iter())
        .filter(|(k, _)| own(**k) && &*shapes[**k as usize].layer == "capm")
        .map(|(k, a)| (*k, *a))
        .collect();
    let sum: f64 = tops.iter().map(|(_, a)| a).sum();
    assert!(almost(sum / MA, -2.0), "{sum}");
    let nets: HashSet<&str> = tops
        .iter()
        .map(|(k, _)| &*shapes[*k as usize].net)
        .collect();
    assert_eq!(nets, HashSet::from(["t"]));
}

/// A placed block's finger lets its source's current into its own cell's
/// diffusion beside its channel, the one by which its source's net is
/// recognised, though the parent draws diffusion of the same net beside the
/// channel too, apart from it and first among the shapes flat
/// (entering_test.py's
/// `test_a_placed_fingers_current_enters_its_own_diffusion`).
#[test]
fn a_placed_finger_s_current_enters_its_own_diffusion() {
    let f = fixture("placed_finger");
    let currents = held(&[("XX1.MA", &[("s", MA), ("d", -MA)])]);
    let found = steady(&entering(&f.tree, &f.package, &f.pdk, &currents).unwrap());
    let shapes = flat(&f.tree, &f.package).shapes;
    let mut fed: Vec<(Rect, f64)> = (found.iter())
        .filter(|(_, a)| **a != 0.0)
        .map(|(k, a)| (shapes[*k as usize].rect, rounded(*a)))
        .collect();
    fed.sort_by_key(|(r, _)| (r.x0, r.y0));
    assert_eq!(
        fed,
        [
            (rect(0, 0, 600, 150), -1.0),
            (rect(1100, 0, 1700, 400), 1.0)
        ]
    );
}

/// An N+ diode's current enters its cathode's net at its diffusion, and its
/// anode's, the substrate's, at its tap; in a child's cell, at the parent's
/// nets. Where the cell has no diffusion of it, one that draws current is
/// reported (entering_test.py's
/// `test_a_diodes_current_enters_at_its_diffusion_and_its_tap`).
#[test]
fn a_diode_s_current_enters_at_its_diffusion_and_its_tap() {
    let f = fixture("diode_parent");
    let currents = held(&[("XX1.D1", &[("a", MA), ("c", -MA)])]);
    let found = steady(&entering(&f.tree, &f.package, &f.pdk, &currents).unwrap());
    let shapes = flat(&f.tree, &f.package).shapes;
    let by_layer: HashMap<(String, String), f64> = (found.iter())
        .map(|(k, a)| {
            let s = &shapes[*k as usize];
            ((s.layer.to_string(), s.net.to_string()), rounded(*a))
        })
        .collect();
    let key = |l: &str, n: &str| (l.to_string(), n.to_string());
    assert_eq!(
        by_layer,
        HashMap::from([(key("tap", "vss"), -1.0), (key("diff", "g"), 1.0)])
    );
    let own = signoff_fixtures::circuit(FIXTURES, "diode_gf180mcuD");
    let words = reported(entering(
        &drawn(&own, &[]),
        &own,
        &gf180(),
        &currents_of_d1(),
    ));
    assert_eq!(
        words,
        "D1, a diode from vss to g, draws current, and the cell has none of its diffusions, \
         of its net under its class's markers"
    );
}

fn currents_of_d1() -> Measured {
    held(&[("D1", &[("a", MA), ("c", -MA)])])
}

/// Diodes of one size on one net each let their current in at their own
/// diffusion: an N+ diode's and a P+ diode's, which share their marker, by
/// their implants, and two P+ diodes' to two wells, on vdd1 and vdd2, by
/// their wells' taps; each other terminal at the tap of its own well or of
/// the substrate (entering_test.py's
/// `test_complementary_diodes_and_wells_of_their_own`).
#[test]
fn complementary_diodes_and_wells_of_their_own() {
    let f = fixture("protection");
    let currents = held(&[
        ("D1", &[("a", 3.0 * MA), ("c", -3.0 * MA)]),
        ("D2", &[("a", MA), ("c", -MA)]),
        ("D3", &[("a", 2.0 * MA), ("c", -2.0 * MA)]),
    ]);
    let found = steady(&entering(&f.tree, &f.package, &f.pdk, &currents).unwrap());
    let shapes = flat(&f.tree, &f.package).shapes;
    let mut diffusions: Vec<(i64, f64)> = Vec::new();
    let mut taps: HashMap<String, f64> = HashMap::new();
    for (k, a) in &found {
        let s = &shapes[*k as usize];
        match (&*s.layer, &*s.net) {
            ("diff", "g") => diffusions.push((s.rect.x0.div_euclid(1000), rounded(*a))),
            ("tap", net) => {
                taps.insert(net.to_string(), rounded(*a));
            }
            _ => {}
        }
    }
    diffusions.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let values: Vec<f64> = diffusions.iter().map(|(_, v)| *v).collect();
    // Into g: 3 mA from D1's cathode, out of g 1 and 2 mA into the P+
    // diodes' anodes, each at its own diffusion, left to right.
    assert_eq!(values, [3.0, -1.0, -2.0]);
    let expected = HashMap::from([
        ("vss".to_string(), -3.0),
        ("vdd1".to_string(), 1.0),
        ("vdd2".to_string(), 2.0),
    ]);
    assert_eq!(taps, expected);
}

/// At a DC state, a number for each region, and over a period, one at each
/// of its times, with the sum of the sizes of the devices' currents into
/// each: the inverter's regions each one device's (entering_test.py's
/// `test_what_enters_at_a_state_and_over_a_period`).
#[test]
fn what_enters_at_a_state_and_over_a_period() {
    let f = fixture("inverter");
    let steady_found =
        entering(&f.tree, &f.package, &f.pdk, &held_of(&through_inverter(MA))).unwrap();
    assert_eq!(steady_found.times, None);
    let regions: HashSet<i64> = steady_found.amperes.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        regions,
        steady_found.gross.keys().copied().collect::<HashSet<i64>>()
    );
    for (region, amperes) in &steady_found.amperes {
        // A DC state's one value of each region, and of its size.
        assert_eq!((amperes.len(), steady_found.gross[region].len()), (1, 1));
        assert!(almost(steady_found.gross[region][0], amperes[0].abs()));
    }
    let times = [0.0, 1e-9];
    let devices = through_inverter(MA);
    let ramped: Vec<Owned<'_>> = (devices.iter())
        .map(|(d, t)| (*d, t.iter().map(|(t, a)| (*t, vec![0.0, *a])).collect()))
        .collect();
    let named: Vec<Waveforms<'_>> = ramped.iter().map(|(d, t)| (*d, t.as_slice())).collect();
    let pulsed = entering(&f.tree, &f.package, &f.pdk, &cycled(&times, &named)).unwrap();
    assert_eq!(pulsed.times.as_deref(), Some(&times[..]));
    let found: HashMap<i64, Vec<f64>> = pulsed.amperes.into_iter().collect();
    for (region, amperes) in &steady_found.amperes {
        assert!(
            all_close(&found[region], &[0.0, amperes[0]]),
            "{:?}",
            found[region]
        );
    }
}

/// An empty cell of `top`, and a circuit of its module, of `devices`.
fn bare(devices: Vec<Device>) -> Package {
    Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// entering_test.py's `_strip`: a resistor strip at `x`, a body 1 by 5 um,
/// a head of poly of each of `nets` below and above it.
fn strip(shapes: &mut Vec<(&'static str, Rect, String)>, x: i64, nets: (&str, &str)) {
    shapes.push(("resistor", rect(x, 0, x + 1000, 5000), String::new()));
    shapes.push(("poly", rect(x, -1000, x + 1000, 0), nets.0.to_string()));
    shapes.push(("poly", rect(x, 5000, x + 1000, 6000), nets.1.to_string()));
}

fn resistor(name: &str, nets: (&str, &str), multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: nets.0.to_string(),
            b: nets.1.to_string(),
            body: "bulk".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier,
            device_class: "poly_high".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn borrowed<'a>(shapes: &'a [(&'static str, Rect, String)]) -> Vec<(&'static str, Rect, &'a str)> {
    shapes
        .iter()
        .map(|(l, r, n)| (*l, *r, n.as_str()))
        .collect()
}

/// Strips between a and "b\0c" and between "a\0b" and c are of two pairs
/// of nets, as the Python's frozensets kept them: each resistor's own, its
/// count held to its own strips (entering_test.py's
/// `test_strips_of_nets_that_join_alike`).
#[test]
fn strips_of_nets_that_join_alike() {
    let pdk = gf180();
    let mut shapes = Vec::new();
    let pairs = [("a", "b\0c"), ("a\0b", "c")];
    for (i, nets) in pairs.iter().enumerate() {
        strip(&mut shapes, 4000 * i as i64, *nets);
    }
    let tree = drawn(&bare(Vec::new()), &borrowed(&shapes));
    let twice = bare(vec![
        resistor("R0", pairs[0], 2),
        resistor("R1", pairs[1], 1),
    ]);
    let words = reported(inlets_of(&tree, &twice, &pdk, false));
    assert_eq!(
        words,
        "the cell has 1 resistor strips between a and b\0c, where the module's resistors on \
         them (R0) have 2"
    );
    let once = bare(vec![
        resistor("R0", pairs[0], 1),
        resistor("R1", pairs[1], 1),
    ]);
    let found = inlets_of(&tree, &once, &pdk, false).unwrap();
    let mut ends: Vec<(&str, &str)> = (found.inlets.iter())
        .map(|i| (i.device.as_str(), i.terminal.as_str()))
        .collect();
    ends.sort();
    assert_eq!(ends, [("R0", "a"), ("R0", "b"), ("R1", "a"), ("R1", "b")]);
}

/// entering_test.py's `_finger`: a MOSFET of one finger, 0.1 by 0.4 um, its
/// gate of g, and its circuit.
fn finger(shapes: &mut Vec<(&'static str, Rect, String)>) -> Device {
    shapes.push(("diff", rect(0, 0, 100, 400), "s".to_string()));
    shapes.push(("diff", rect(100, 0, 200, 400), String::new()));
    shapes.push(("diff", rect(200, 0, 300, 400), "d".to_string()));
    shapes.push(("poly", rect(100, -100, 200, 500), "g".to_string()));
    Device {
        name: "M1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "vss".to_string(),
            polarity: circuit_rust_proto::ledare::Polarity::NMOS.into(),
            finger_width_nm: 400,
            length_nm: 100,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Seventeen shapes of poly, each over 2^20 squares of 2 um, are no limit:
/// a cell of no MOSFET lets nothing in; and a gate's current enters the
/// first poly over its channel by index, a wide one or not
/// (entering_test.py's `test_poly_over_a_million_squares`).
#[test]
fn poly_over_a_million_squares() {
    let pdk = gf180();
    let mut shapes = Vec::new();
    for _ in 0..17 {
        shapes.push((
            "poly",
            rect(0, 0, 2000 * 1023, 2000 * 1023),
            "gate".to_string(),
        ));
    }
    let none = bare(Vec::new());
    let found = inlets_of(&drawn(&none, &borrowed(&shapes)), &none, &pdk, false).unwrap();
    assert!(found.inlets.is_empty());
    let wide = (
        "poly",
        rect(-10_000_000, -10_000_000, 10_000_000, 10_000_000),
        "g".to_string(),
    );
    let mut first = vec![wide.clone()];
    let device = finger(&mut first);
    let package = bare(vec![device.clone()]);
    let found = inlets_of(&drawn(&package, &borrowed(&first)), &package, &pdk, true).unwrap();
    let gates: Vec<&Face> = found.faces.iter().filter(|f| f.layer == "poly").collect();
    let [gate] = gates[..] else {
        panic!("one gate face, not {}", gates.len())
    };
    assert_eq!(gate.plate, 0);
    let mut last = Vec::new();
    finger(&mut last);
    last.push(wide);
    let found = inlets_of(&drawn(&package, &borrowed(&last)), &package, &pdk, true).unwrap();
    let gates: Vec<&Face> = found.faces.iter().filter(|f| f.layer == "poly").collect();
    let [gate] = gates[..] else {
        panic!("one gate face, not {}", gates.len())
    };
    assert_eq!(gate.plate, 3);
}

/// A shape that the inlets don't read stops none of what they refuse
/// before it: metal alone lets nothing in, and a resistor body without
/// heads beside it is refused; a missing finger is refused
/// (entering_test.py's
/// `test_what_the_python_never_read_raises_nothing_before_it`, but the
/// shape of another source and the net that isn't text, which only the
/// binding's Python gives, kept in entering_test.py until the binding goes).
#[test]
fn what_the_inlets_refuse_of_what_they_read() {
    let pdk = gf180();
    let none = bare(Vec::new());
    let metal = [("m1", rect(0, 0, 500, 500), "a")];
    assert!(
        inlets_of(&drawn(&none, &metal), &none, &pdk, false)
            .unwrap()
            .inlets
            .is_empty()
    );
    let body = [
        ("m1", rect(0, 0, 500, 500), "a"),
        ("resistor", rect(0, 0, 500, 500), ""),
    ];
    let words = reported(inlets_of(&drawn(&none, &body), &none, &pdk, false));
    assert_eq!(
        words,
        "the resistor body at (0, 0)-(0.5, 0.5) um: heads on no side, not on two opposite ends"
    );
    // The metal of a source that the cell's message names by no value it
    // knows, 99, stops neither: nothing let in, and then the body refused.
    let mut odd = ShapeMessage::decode_from_slice(&[0x20, 99]).expect("a shape of source 99");
    odd.layer = "m1".to_string();
    odd.net = "a".to_string();
    odd.rect = buffa::MessageField::some(rect_message(&rect(0, 0, 500, 500)));
    let of_source = |shapes: &[(&str, Rect, &str)]| {
        let mut message = cell_message(&none.top, shapes, Vec::new());
        if let Some(cell::Body::Geometry(geometry)) = &mut message.body {
            geometry.shapes.insert(0, odd.clone());
        }
        tree_of(vec![message])
    };
    let found = inlets_of(&of_source(&[]), &none, &pdk, false).unwrap();
    assert!(found.inlets.is_empty());
    let words = reported(inlets_of(&of_source(&body[1..]), &none, &pdk, false));
    assert_eq!(
        words,
        "the resistor body at (0, 0)-(0.5, 0.5) um: heads on no side, not on two opposite ends"
    );
    let mut device = finger(&mut Vec::new());
    if let Some(device::Kind::Mosfet(m)) = &mut device.kind {
        **m = Mosfet {
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        };
    }
    let missing = bare(vec![device]);
    let found = inlets_of(
        &drawn(&missing, &[("m1", rect(-1, -1, 1, 1), "n")]),
        &missing,
        &pdk,
        false,
    );
    // fingers.py's FingerError, which the check reports.
    assert_eq!(
        reported(found),
        "top: its fingers aren't the schematic's MOSFETs':\n  top: M1 has 1 finger in the \
         schematic but 0 in the cell"
    );
}

/// Diffusion and taps of a net that touch along an edge are one region,
/// named by its first shape; poly is apart from them, and its own touching
/// shapes one region; a net's diffusion apart, another net's that touches
/// it, and diffusion that touches it only at a corner are regions of their
/// own; a shape without a net, or of metal, is in none (shapes_test.py's
/// `test_a_nets_touching_diffusion_and_taps_are_one_region`).
#[test]
fn a_net_s_touching_diffusion_and_taps_are_one_region() {
    let shapes: Vec<Shape> = [
        ("diff", rect(0, 0, 1000, 1000), "a"),
        ("tap", rect(1000, 0, 2000, 1000), "a"),
        ("diff", rect(5000, 0, 6000, 1000), "a"),
        ("poly", rect(0, 0, 1000, 1000), "a"),
        ("diff", rect(2000, 0, 3000, 1000), "b"),
        ("diff", rect(2000, 1000, 3000, 2000), "a"),
        ("diff", rect(0, 1000, 1000, 2000), ""),
        ("m1", rect(0, 0, 1000, 1000), "a"),
        ("poly", rect(1000, 0, 1500, 1000), "a"),
    ]
    .iter()
    .map(|(layer, r, net)| Shape {
        layer: (*layer).into(),
        rect: *r,
        net: (*net).into(),
    })
    .collect();
    let expected = HashMap::from([(0, 0), (1, 0), (2, 2), (3, 3), (4, 4), (5, 5), (8, 3)]);
    assert_eq!(regions(&shapes), expected);
}

fn shape(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: r,
        net: net.into(),
    }
}

/// A top plate faces the bottom plate over its own area: its face is keyed
/// by its shape's index, and the bottom plate's under it past the cell's
/// shapes, so that each top plate over a shared bottom plate has a face of
/// its own there; a bottom plate under no top plate has none
/// (shapes_test.py's `test_each_top_plate_and_the_bottom_plate_under_it`).
#[test]
fn each_top_plate_and_the_bottom_plate_under_it() {
    let pdk = gf180();
    let shapes = vec![
        shape("m4", rect(0, 0, 30000, 14000), "b"),
        shape("capm", rect(2000, 2000, 12000, 12000), "a1"),
        shape("capm", rect(16000, 2000, 26000, 12000), "a2"),
        shape("m4", rect(40000, 0, 50000, 10000), "c"),
    ];
    let face = |key, plate, layer: &str, r| Face {
        key,
        plate,
        layer: layer.to_string(),
        rect: r,
    };
    let (first, second) = (shapes[1].rect, shapes[2].rect);
    assert_eq!(
        em_network::entering::plates(&shapes, &pdk.layout).unwrap(),
        [
            (face(1, 1, "capm", first), face(5, 0, "m4", first)),
            (face(2, 2, "capm", second), face(6, 0, "m4", second)),
        ]
    );
}

/// shapes_test.py's `test_a_top_plate_over_no_bottom_plate`.
#[test]
fn a_top_plate_over_no_bottom_plate() {
    let pdk = gf180();
    let shapes = [shape("capm", rect(0, 0, 1000, 1000), "a")];
    match em_network::entering::plates(&shapes, &pdk.layout) {
        Err(Built::Electromigration(words)) => assert_eq!(
            words,
            "the capacitor's top plate of a at (0, 0)-(1, 1) um is over no m4 of a net, its \
                 bottom plate, not one"
        ),
        other => panic!("{other:?}"),
    }
}

/// The chain's cell flat: every shape of its stages where it is in the
/// chain, on its net as the chain names it, a stage's port by the net that
/// its instance joins it to, and held by its stage, on its net as the
/// stage names it; the chain's own shapes held by none; and the chain's own
/// pins (shapes_test.py's `test_a_chain_flat`, of the check's fixture
/// `chain`, drawn as inverters.py's `drawn_chain` draws it).
#[test]
fn a_chain_flat() {
    let f = fixture("chain");
    let read = flat(&f.tree, &f.package);
    let named = signoff_fixtures::flat(FIXTURES, "chain_gf180mcuD");
    assert_eq!(read.shapes.len(), named.len());
    assert_eq!(
        (read.paths.len(), read.held.len()),
        (read.shapes.len(), read.shapes.len())
    );
    let paths: HashSet<&str> = read.paths.iter().map(String::as_str).collect();
    assert_eq!(paths, HashSet::from(["", "X1", "X2"]));
    let mut nets: HashMap<(String, String), HashSet<String>> = HashMap::new();
    for ((s, path), (instance, net)) in read.shapes.iter().zip(&read.paths).zip(&read.held) {
        assert_eq!(instance, path);
        nets.entry((instance.clone(), net.clone()))
            .or_default()
            .insert(s.net.to_string());
    }
    let of = |instance: &str, net: &str| nets[&(instance.to_string(), net.to_string())].clone();
    let ports: HashSet<String> = ["a", "mid", "y", "vdd", "vss"].map(String::from).into();
    let own = of("", "");
    assert!(ports.is_subset(&own), "{own:?}");
    assert!(
        own.iter().all(|n| ports.contains(n) || n.is_empty()),
        "{own:?}"
    );
    assert_eq!(of("X1", "y"), HashSet::from(["mid".to_string()]));
    assert_eq!(of("X2", "a"), HashSet::from(["mid".to_string()]));
    assert_eq!(of("X2", "y"), HashSet::from(["y".to_string()]));
    assert_eq!(of("X1", "vdd"), HashSet::from(["vdd".to_string()]));
    // The chain's own pins, each its net, layer and rectangle.
    let drawn: Vec<(String, String, Rect)> =
        (signoff_fixtures::geometry(FIXTURES, "chain_gf180mcuD").pins)
            .iter()
            .map(|p| {
                let r = p.rect.as_option().expect("a pin's rectangle");
                (p.net.clone(), p.layer.clone(), rect(r.x0, r.y0, r.x1, r.y1))
            })
            .collect();
    let found: Vec<(String, String, Rect)> = (read.pins.iter())
        .map(|p| (p.net.to_string(), p.layer.to_string(), p.rect))
        .collect();
    assert!(!found.is_empty());
    assert_eq!(found, drawn);
}

/// A cell placed whose shapes the check doesn't know, drawn elsewhere, is
/// reported, rather than leaving its devices' currents out
/// (shapes_test.py's `test_a_cell_drawn_elsewhere`).
#[test]
fn a_cell_drawn_elsewhere() {
    let f = fixture("chain");
    // X1's own child, the stage's module, as the Python placed it.
    let top = (f.package.modules.iter())
        .find(|m| m.name == f.package.top)
        .expect("the chain's module");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("the chain's module has no netlist");
    };
    let child = (netlist.instances.iter())
        .find(|i| i.name == "X1")
        .expect("X1")
        .module
        .clone();
    let placed = Placement {
        name: "X1".to_string(),
        cell: child.clone(),
        ..Default::default()
    };
    let gds = CellMessage {
        name: child.clone(),
        body: Some(cell::Body::ExternalGds(Box::default())),
        ..Default::default()
    };
    let tree = tree_of(vec![cell_message(&f.package.top, &[], vec![placed]), gds]);
    let words = reported(Flat::of(&tree, &f.package).map(|_| ()));
    assert_eq!(
        words,
        format!(
            "{} has cells drawn elsewhere, whose shapes the check doesn't know: X1 ({child})",
            f.package.top
        )
    );
}

/// `Flat::of_with_modules` and `inlets_holding_with_modules` match
/// `Flat::of` and `inlets_holding`, including when an earlier duplicate
/// module with wrong devices precedes the real one (last-wins).
#[test]
fn flat_and_inlets_with_modules_match_package_path() {
    let f = fixture("chain");
    let mut pkg = f.package.clone();
    let decoy = Module {
        name: f.package.top.clone(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    pkg.modules.insert(0, decoy);
    let by_name: HashMap<&str, &Module> =
        pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect();

    let expected_flat = Flat::of(&f.tree, &pkg).expect("flat");
    let actual_flat = Flat::of_with_modules(&f.tree, &by_name).expect("flat with modules");
    assert_eq!(actual_flat.shapes, expected_flat.shapes);
    assert_eq!(actual_flat.paths, expected_flat.paths);
    assert_eq!(actual_flat.held, expected_flat.held);
    assert_eq!(actual_flat.pins, expected_flat.pins);

    let expected_inlets =
        inlets_holding(&f.tree, &pkg, &f.pdk, &expected_flat, true, true).expect("inlets");
    let actual_inlets =
        inlets_holding_with_modules(&f.tree, &pkg, &by_name, &f.pdk, &actual_flat, true, true)
            .expect("inlets with modules");
    assert_eq!(actual_inlets, expected_inlets);
}

/// `inlets_holding_with_fingers`, of the fingers that the matching check
/// found already, has the inlets that `inlets_holding_with_modules` finds
/// with its own: a placed block's fingers by their path, with their flat
/// diffusions' indices and their dummies.
#[test]
fn inlets_of_fingers_found_already_match_finding_them() {
    for name in ["inverter", "placed_finger", "chain", "body_resistor"] {
        let f = fixture(name);
        let by_name: HashMap<&str, &Module> = (f.package.modules.iter())
            .map(|m| (m.name.as_str(), m))
            .collect();
        let flat = Flat::of_with_modules(&f.tree, &by_name).expect("flat");
        let found =
            tree_fingers::of_tree_with_modules(&f.tree, &by_name, &f.pdk.layout).expect("fingers");
        if name == "inverter" {
            let mut dummies = found.clone();
            assert!(dummies.iter().any(|f| !f.dummy));
            for finger in &mut dummies {
                finger.dummy = true;
            }
            let dummy_only = inlets_holding_with_fingers(
                &f.tree, &f.package, &by_name, &f.pdk, &flat, true, true, &dummies,
            )
            .expect("dummy fingers");
            assert!(dummy_only.inlets.is_empty());
        }
        for (poly, held_heads) in [(true, true), (false, false), (true, false), (false, true)] {
            let expected = inlets_holding_with_modules(
                &f.tree, &f.package, &by_name, &f.pdk, &flat, poly, held_heads,
            )
            .expect("inlets");
            let actual = inlets_holding_with_fingers(
                &f.tree, &f.package, &by_name, &f.pdk, &flat, poly, held_heads, &found,
            )
            .expect("inlets of the fingers found");
            assert_eq!(actual, expected, "{name}");
        }
    }
}

fn sized_resistor(
    name: &str,
    cell: &str,
    device_class: &str,
    nets: (&str, &str),
    size: (i64, i64),
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: nets.0.to_string(),
            b: nets.1.to_string(),
            body: "bulk".to_string(),
            cell: cell.to_string(),
            device_class: device_class.to_string(),
            width_nm: size.0,
            length_nm: size.1,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sized_capacitor(
    name: &str,
    cell: &str,
    nets: (&str, &str),
    size: (i64, i64),
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: nets.0.to_string(),
            b: nets.1.to_string(),
            cell: cell.to_string(),
            device_class: "mim".to_string(),
            width_nm: size.0,
            length_nm: size.1,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Parallel resistors of different sizes or transposed `(width, length)` on
/// the same nets keep their own strips' currents, including when two strips
/// have identical bounding boxes and differ only in strip direction; per-spec
/// strip count mismatches and unmatched strip sizes are refused.
#[test]
fn parallel_resistors_of_different_sizes_and_orientations_keep_their_own_strips() {
    let pdk = gf180();
    // R1 is 1 x 5 um drawn horizontally (Direction::X: body 5 x 1 um);
    // R2 is 5 x 1 um drawn vertically (Direction::Y: body 5 x 1 um, m = 2).
    // Both bodies have 5000 x 1000 nm rectangles, distinguished by direction.
    let shapes = vec![
        // R1 horizontal strip at x = 0..5000, y = 0..1000
        ("resistor", rect(0, 0, 5000, 1000), ""),
        ("poly", rect(-1000, 0, 0, 1000), "a"),
        ("poly", rect(5000, 0, 6000, 1000), "b"),
        // R2 vertical strip 1 at x = 10000..15000, y = 0..1000
        ("resistor", rect(10000, 0, 15000, 1000), ""),
        ("poly", rect(10000, -1000, 15000, 0), "a"),
        ("poly", rect(10000, 1000, 15000, 2000), "b"),
        // R2 vertical strip 2 at x = 20000..25000, y = 0..1000
        ("resistor", rect(20000, 0, 25000, 1000), ""),
        ("poly", rect(20000, -1000, 25000, 0), "a"),
        ("poly", rect(20000, 1000, 25000, 2000), "b"),
    ];
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor(
            "R2",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (5000, 1000),
            2,
        ),
    ]);
    let tree = drawn(&pkg, &shapes);
    let currents = held(&[
        ("R1", &[("a", 3.0 * MA), ("b", -3.0 * MA), ("body", 0.0)]),
        ("R2", &[("a", MA), ("b", -MA), ("body", 0.0)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_x0: HashMap<i64, f64> = found
        .iter()
        .map(|(&k, &a)| (flat_shapes[k as usize].rect.x0, rounded(a)))
        .collect();
    // R1's own heads carry +/-3 mA; each of R2's two strips carries +/-0.5 mA.
    assert_eq!(by_x0[&-1000], -3.0);
    assert_eq!(by_x0[&5000], 3.0);
    // R2's bottom (a) and top (b) heads at x0 = 10000 and 20000 have distinct
    // regions; check per-head rect.
    let by_rect: HashMap<Rect, f64> = found
        .iter()
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(by_rect[&rect(10000, -1000, 15000, 0)], -0.5);
    assert_eq!(by_rect[&rect(10000, 1000, 15000, 2000)], 0.5);
    assert_eq!(by_rect[&rect(20000, -1000, 25000, 0)], -0.5);
    assert_eq!(by_rect[&rect(20000, 1000, 25000, 2000)], 0.5);

    // Wrong per-spec counts with the same total (2 + 1 == 1 + 2 == 3) fail.
    let swapped_m = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            2,
        ),
        sized_resistor(
            "R2",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (5000, 1000),
            1,
        ),
    ]);
    let words = reported(inlets_of(&tree, &swapped_m, &pdk, false));
    assert!(
        words.contains("1 resistor strips of ppolyf_u_1k (1000 x 5000 nm)")
            && words.contains("(R1) have 2"),
        "{words}"
    );

    // A stray strip whose size matches neither R1 nor R2 is refused.
    let mut stray = shapes.clone();
    stray.extend([
        ("resistor", rect(30000, 0, 32000, 2000), ""),
        ("poly", rect(30000, -1000, 32000, 0), "a"),
        ("poly", rect(30000, 2000, 32000, 3000), "b"),
    ]);
    let words = reported(inlets_of(&drawn(&pkg, &stray), &pkg, &pdk, false));
    assert!(
        words.contains("(2000 x 2000 nm)") && words.contains("matches none"),
        "{words}"
    );
}

/// Same-size parallel resistors of two PDK classes sharing `(body, head)`
/// (`ppolyf_u_1k` vs `ppolyf_u` on gf180mcuD) are told apart by their
/// distinguishing BODY/STRIP markers (`hres` vs `pplus`), including when a
/// marker is split across touching rectangles, compute `whole_heads` per
/// class, and fail cleanly when markers are missing.
#[test]
fn parallel_resistors_of_different_classes_same_size_use_distinguishing_markers() {
    let mut pdk = gf180();
    for class in &mut pdk.resistor_classes {
        if class.name == "poly_p" {
            class.heads_in_model = false;
        }
    }
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "ppolyf_u", "poly_p", ("a", "b"), (1000, 5000), 1),
    ]);
    // Strip 0 (x=0..1000): ppolyf_u_1k with split hres covering the body and
    // pplus only on HEADS (touching y=0 and y=5000, not overlapping the body).
    // Strip 1 (x=5000..6000): ppolyf_u with pplus across the full STRIP.
    let shapes = vec![
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
        ("hres", rect(-400, -1400, 1400, 2500), ""),
        ("hres", rect(-400, 2500, 1400, 6400), ""),
        ("pplus", rect(-200, -1200, 1200, 0), ""),
        ("pplus", rect(-200, 5000, 1200, 6200), ""),
        ("resistor", rect(5000, 0, 6000, 5000), ""),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 5000, 6000, 6000), "b"),
        ("pplus", rect(4700, -1300, 6300, 6300), ""),
    ];
    let tree = drawn(&pkg, &shapes);
    let currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 5.0 * MA), ("b", -5.0 * MA), ("body", 0.0)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_rect: HashMap<Rect, f64> = found
        .iter()
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(by_rect[&rect(0, -1000, 1000, 0)], -1.0);
    assert_eq!(by_rect[&rect(0, 5000, 1000, 6000)], 1.0);
    assert_eq!(by_rect[&rect(5000, -1000, 6000, 0)], -5.0);
    assert_eq!(by_rect[&rect(5000, 5000, 6000, 6000)], 5.0);

    // `whole_heads` holds only poly_high's two head faces, not poly_p's.
    let f = flat(&tree, &pkg);
    let held_inlets = inlets_holding(&tree, &pkg, &pdk, &f, true, true).unwrap();
    let held_rects: HashSet<Rect> = held_inlets
        .faces
        .iter()
        .filter(|face| held_inlets.held.contains(&face.key))
        .map(|face| face.rect)
        .collect();
    assert_eq!(
        held_rects,
        HashSet::from([rect(0, -1000, 1000, 0), rect(0, 5000, 1000, 6000)])
    );

    // Without distinguishing markers, the strips cannot be told apart.
    let bare_shapes: Vec<(&str, Rect, &str)> = shapes
        .iter()
        .copied()
        .filter(|(layer, _, _)| *layer == "resistor" || *layer == "poly")
        .collect();
    let words = reported(inlets_of(&drawn(&pkg, &bare_shapes), &pkg, &pdk, false));
    assert!(
        words.contains("can't be told apart among ppolyf_u, ppolyf_u_1k"),
        "{words}"
    );
}

/// Parallel resistors or capacitors of different classes and different sizes
/// sharing drawn layers still enforce distinguishing markers on a sole size
/// match, isolating currents when markers agree and refusing swapped lengths.
#[test]
fn parallel_different_class_and_size_passives_check_distinguishing_markers() {
    let pdk = gf180();
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "ppolyf_u", "poly_p", ("a", "b"), (1000, 8000), 1),
    ]);
    let normal = [
        // R1: 1000 x 5000 with hres over body and pplus on heads only.
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
        ("hres", rect(-400, -1400, 1400, 6400), ""),
        ("pplus", rect(-200, -1200, 1200, 0), ""),
        ("pplus", rect(-200, 5000, 1200, 6200), ""),
        // R2: 1000 x 8000 with pplus across the full strip.
        ("resistor", rect(5000, 0, 6000, 8000), ""),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 8000, 6000, 9000), "b"),
        ("pplus", rect(4700, -1300, 6300, 9300), ""),
    ];
    let tree = drawn(&pkg, &normal);
    let currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 4.0 * MA), ("b", -4.0 * MA), ("body", 0.0)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_rect: HashMap<Rect, f64> = found
        .iter()
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(by_rect[&rect(0, -1000, 1000, 0)], -1.0);
    assert_eq!(by_rect[&rect(0, 5000, 1000, 6000)], 1.0);
    assert_eq!(by_rect[&rect(5000, -1000, 6000, 0)], -4.0);
    assert_eq!(by_rect[&rect(5000, 8000, 6000, 9000)], 4.0);

    // Swapping the drawn lengths (1000 x 8000 with hres; 1000 x 5000 with
    // pplus only) fails on the sole size match's marker mismatch.
    let swapped = [
        ("resistor", rect(0, 0, 1000, 8000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 8000, 1000, 9000), "b"),
        ("hres", rect(-400, -1400, 1400, 9400), ""),
        ("resistor", rect(5000, 0, 6000, 5000), ""),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 5000, 6000, 6000), "b"),
        ("pplus", rect(4700, -1300, 6300, 6300), ""),
    ];
    let words = reported(inlets_of(&drawn(&pkg, &swapped), &pkg, &pdk, false));
    assert!(
        words.contains("(1000 x 8000 nm)") && words.contains("matches none"),
        "{words}"
    );
    let swapped_pplus_first = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
        ("pplus", rect(-300, -1300, 1300, 6300), ""),
        ("resistor", rect(5000, 0, 6000, 8000), ""),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 8000, 6000, 9000), "b"),
        ("hres", rect(4600, -1400, 6400, 9400), ""),
    ];
    let words = reported(inlets_of(
        &drawn(&pkg, &swapped_pplus_first),
        &pkg,
        &pdk,
        false,
    ));
    assert!(
        words.contains("(1000 x 5000 nm)") && words.contains("matches none"),
        "{words}"
    );

    // Same distinguishing-marker check for two capacitor classes sharing
    // `(capm, m4)` with different sizes.
    let mut cap_pdk = gf180();
    cap_pdk
        .layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_alt".to_string(),
            plate: "capm".to_string(),
            bottom: "m4".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_alt_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    let cap_pkg = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C2", "cap_mim_alt", ("a", "b"), (6000, 6000), 1),
    ]);
    let cap_normal = [
        ("m4", rect(0, 0, 20000, 10000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("capm", rect(10000, 1000, 16000, 7000), "a"),
        ("cap_alt_mk", rect(10000, 1000, 16000, 7000), ""),
    ];
    let cap_tree = drawn(&cap_pkg, &cap_normal);
    let cap_currents = held(&[
        ("C1", &[("a", MA), ("b", -MA)]),
        ("C2", &[("a", 3.0 * MA), ("b", -3.0 * MA)]),
    ]);
    let cap_found = steady(&entering(&cap_tree, &cap_pkg, &cap_pdk, &cap_currents).unwrap());
    let cap_shapes = flat(&cap_tree, &cap_pkg).shapes;
    let cap_by_top: HashMap<Rect, f64> = cap_found
        .iter()
        .filter(|&(&k, _)| (k as usize) < cap_shapes.len())
        .map(|(&k, &a)| (cap_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(cap_by_top[&rect(1000, 1000, 6000, 6000)], -1.0);
    assert_eq!(cap_by_top[&rect(10000, 1000, 16000, 7000)], -3.0);

    let cap_swapped = [
        ("m4", rect(0, 0, 20000, 10000), "b"),
        ("capm", rect(1000, 1000, 7000, 7000), "a"),
        ("cap_mk", rect(1000, 1000, 7000, 7000), ""),
        ("capm", rect(10000, 1000, 15000, 6000), "a"),
        ("cap_alt_mk", rect(10000, 1000, 15000, 6000), ""),
    ];
    let words = reported(inlets_of(
        &drawn(&cap_pkg, &cap_swapped),
        &cap_pkg,
        &cap_pdk,
        false,
    ));
    assert!(
        words.contains("(6000 x 6000 nm)") && words.contains("matches none"),
        "{words}"
    );
}

/// Same-cell, same-class, same-size parallel resistors still pool their strips
/// and share current equally per unit strip.
#[test]
fn same_size_same_class_parallel_resistors_still_share_strips() {
    let pdk = gf180();
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor(
            "R2",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            2,
        ),
    ]);
    let mut shapes = Vec::new();
    for i in 0..3 {
        let x = i * 4000;
        shapes.push(("resistor", rect(x, 0, x + 1000, 5000), ""));
        shapes.push(("poly", rect(x, -1000, x + 1000, 0), "a"));
        shapes.push(("poly", rect(x, 5000, x + 1000, 6000), "b"));
    }
    let tree = drawn(&pkg, &shapes);
    let currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 2.0 * MA), ("b", -2.0 * MA), ("body", 0.0)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    for i in 0..3 {
        let x = i * 4000;
        let a_in = found
            .iter()
            .find(|&(&k, _)| flat_shapes[k as usize].rect == rect(x, -1000, x + 1000, 0))
            .map(|(_, &a)| rounded(a));
        assert_eq!(a_in, Some(-1.0));
    }
}

/// Parallel MIM capacitors of different sizes — including transposed
/// `(width, length)` pairs whose plates have identical drawn dimensions after
/// turning one, and quarter-rotated child placements — preserve width vs
/// length via turn records and placement rotation and keep their own plates'
/// currents rather than averaging by area.
#[test]
fn parallel_capacitors_of_different_sizes_keep_their_own_plates() {
    let pdk = gf180();
    // Transposed pair: C1 is 5 x 8 um drawn turned 90 degrees (8 x 5 um drawn),
    // while C2 is 8 x 5 um drawn upright (also 8 x 5 um drawn). Both plates
    // have identical 8000 x 5000 nm drawn rectangles and identical area, told
    // apart only by C1's turn record.
    let pkg = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 8000), 1),
        sized_capacitor("C2", "cap_mim_2f0fF", ("a", "b"), (8000, 5000), 1),
    ]);
    let c1_rect = rect(1000, 1000, 9000, 6000);
    let c2_rect = rect(12000, 1000, 20000, 6000);
    let mut top = cell_message(
        &pkg.top,
        &[
            ("m4", rect(0, 0, 22000, 8000), "b"),
            ("capm", c1_rect, "a"),
            ("capm", c2_rect, "a"),
        ],
        Vec::new(),
    );
    if let Some(cell::Body::Geometry(geometry)) = &mut top.body {
        geometry.turned.push(TurnedDevice {
            device: "C1".to_string(),
            rotation: 90,
            mirror: false,
            plates: vec![rect_message(&c1_rect)],
            ..Default::default()
        });
    }
    let tree = tree_of(vec![top]);
    let currents = held(&[
        ("C1", &[("a", MA), ("b", -MA)]),
        ("C2", &[("a", 4.0 * MA), ("b", -4.0 * MA)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_top: HashMap<Rect, f64> = found
        .iter()
        .filter(|&(&k, _)| (k as usize) < flat_shapes.len())
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(by_top[&c1_rect], -1.0);
    assert_eq!(by_top[&c2_rect], -4.0);

    // Same transposed pair inside a child cell placed rotated 90 degrees:
    // placement rotation flips both drawn rectangles in flat coordinates, and
    // `is_turned != is_quarter` still assigns each plate to its own device.
    let child_mod = Module {
        name: "sub".to_string(),
        ports: ["a", "b"]
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into()],
            devices: vec![
                sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 8000), 1),
                sized_capacitor("C2", "cap_mim_2f0fF", ("a", "b"), (8000, 5000), 1),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![conn("a", "a"), conn("b", "b")],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let rot_pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, child_mod],
        ..Default::default()
    };
    let mut sub_cell = cell_message(
        "sub",
        &[
            ("m4", rect(0, 0, 22000, 8000), "b"),
            ("capm", c1_rect, "a"),
            ("capm", c2_rect, "a"),
        ],
        Vec::new(),
    );
    if let Some(cell::Body::Geometry(geometry)) = &mut sub_cell.body {
        geometry.turned.push(TurnedDevice {
            device: "C1".to_string(),
            rotation: 90,
            mirror: false,
            plates: vec![rect_message(&c1_rect)],
            ..Default::default()
        });
    }
    let rot_tree = tree_of(vec![
        cell_message(
            "top",
            &[],
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                rotation: 90,
                ..Default::default()
            }],
        ),
        sub_cell,
    ]);
    let rot_currents = held(&[
        ("XX1.C1", &[("a", MA), ("b", -MA)]),
        ("XX1.C2", &[("a", 4.0 * MA), ("b", -4.0 * MA)]),
    ]);
    let rot_found = steady(&entering(&rot_tree, &rot_pkg, &pdk, &rot_currents).unwrap());
    let rot_shapes = flat(&rot_tree, &rot_pkg).shapes;
    let rot_by_top: HashMap<Rect, f64> = rot_found
        .iter()
        .filter(|&(&k, _)| (k as usize) < rot_shapes.len())
        .map(|(&k, &a)| (rot_shapes[k as usize].rect, rounded(a)))
        .collect();
    // Rotating (x0, y0)-(x1, y1) by +90 deg gives (-y1, x0)-(-y0, x1).
    assert_eq!(rot_by_top[&rect(-6000, 1000, -1000, 9000)], -1.0);
    assert_eq!(rot_by_top[&rect(-6000, 12000, -1000, 20000)], -4.0);
}

/// Non-parallel passives inside a child cell stay separate when a parent ties
/// two of the child's ports to the same top-level net, and a resistor whose
/// own ports the parent ties sends each terminal to its own local-net head
/// regardless of shape order.
#[test]
fn child_passives_with_parent_tied_ports_stay_separate() {
    let pdk = gf180();
    let child_ports = ["p1", "p2", "mid", "bot"]
        .iter()
        .map(|n| Port {
            name: (*n).to_string(),
            ..Default::default()
        })
        .collect();
    let child_mod = Module {
        name: "sub".to_string(),
        ports: child_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p1".into(), "p2".into(), "mid".into(), "bot".into()],
            devices: vec![
                sized_resistor(
                    "R1",
                    "ppolyf_u_1k",
                    "poly_high",
                    ("p1", "mid"),
                    (1000, 5000),
                    1,
                ),
                sized_resistor(
                    "R2",
                    "ppolyf_u_1k",
                    "poly_high",
                    ("p2", "mid"),
                    (1000, 5000),
                    1,
                ),
                sized_resistor(
                    "R3",
                    "ppolyf_u_1k",
                    "poly_high",
                    ("p1", "p2"),
                    (1000, 4000),
                    1,
                ),
                sized_capacitor("C1", "cap_mim_2f0fF", ("p1", "bot"), (5000, 5000), 1),
                sized_capacitor("C2", "cap_mim_2f0fF", ("p2", "bot"), (5000, 5000), 1),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vdd".into(), "mid".into(), "vss".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![
                    conn("p1", "vdd"),
                    conn("p2", "vdd"),
                    conn("mid", "mid"),
                    conn("bot", "vss"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, child_mod],
        ..Default::default()
    };
    let child_shapes = [
        // R1 (p1, mid)
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "p1"),
        ("poly", rect(0, 5000, 1000, 6000), "mid"),
        // R2 (p2, mid) — same size & class as R1
        ("resistor", rect(4000, 0, 5000, 5000), ""),
        ("poly", rect(4000, -1000, 5000, 0), "p2"),
        ("poly", rect(4000, 5000, 5000, 6000), "mid"),
        // R3 (a=p1, b=p2) — p2 head deliberately precedes p1 head in shape order
        ("resistor", rect(8000, 0, 9000, 4000), ""),
        ("poly", rect(8000, -1000, 9000, 0), "p2"),
        ("poly", rect(8000, 4000, 9000, 5000), "p1"),
        // C1 (p1, bot) and C2 (p2, bot) — same size & class on one shared bottom plate
        ("m4", rect(12000, 0, 28000, 8000), "bot"),
        ("capm", rect(13000, 1000, 18000, 6000), "p1"),
        ("capm", rect(21000, 1000, 26000, 6000), "p2"),
    ];
    let tree = tree_of(vec![
        cell_message(
            "top",
            &[],
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
        ),
        cell_message("sub", &child_shapes, Vec::new()),
    ]);
    let currents = held(&[
        ("XX1.R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        (
            "XX1.R2",
            &[("a", 4.0 * MA), ("b", -4.0 * MA), ("body", 0.0)],
        ),
        (
            "XX1.R3",
            &[("a", 2.0 * MA), ("b", -2.0 * MA), ("body", 0.0)],
        ),
        ("XX1.C1", &[("a", MA), ("b", -MA)]),
        ("XX1.C2", &[("a", 5.0 * MA), ("b", -5.0 * MA)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_rect: HashMap<Rect, f64> = found
        .iter()
        .filter(|&(&k, _)| (k as usize) < flat_shapes.len())
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    // R1 and R2 do not pool despite parent tying p1 and p2 to vdd.
    assert_eq!(by_rect[&rect(0, -1000, 1000, 0)], -1.0);
    assert_eq!(by_rect[&rect(0, 5000, 1000, 6000)], 1.0);
    assert_eq!(by_rect[&rect(4000, -1000, 5000, 0)], -4.0);
    assert_eq!(by_rect[&rect(4000, 5000, 5000, 6000)], 4.0);
    // R3.a (+2 mA -> -2 mA into net) goes to the p1 head (y=4000..5000), and
    // R3.b (-2 mA -> +2 mA into net) goes to the p2 head (y=-1000..0).
    assert_eq!(by_rect[&rect(8000, 4000, 9000, 5000)], -2.0);
    assert_eq!(by_rect[&rect(8000, -1000, 9000, 0)], 2.0);
    // C1 and C2 stay separate on their own top plates.
    assert_eq!(by_rect[&rect(13000, 1000, 18000, 6000)], -1.0);
    assert_eq!(by_rect[&rect(21000, 1000, 26000, 6000)], -5.0);
}

/// Same-size P+ diodes in separate child-local wells (`w1`, `w2`) keep their
/// own diffusions and taps when a parent ties both well ports to `vdd`; a
/// cross-hierarchy parent tap matches uniquely when its top-level net binds a
/// single child well, refuses when unlabeled on a shared top-level net, and
/// disambiguates when the child's own `nwell` is labeled with its local net.
#[test]
fn child_diodes_with_separate_local_wells_tied_by_parent_stay_separate() {
    let pdk = gf180();
    let pdiode = |name: &str, a: &str, c: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: a.to_string(),
            c: c.to_string(),
            cell: "diode_pd2nw_03v3".to_string(),
            device_class: "pdiode".to_string(),
            width_nm: 1000,
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "sub".to_string(),
        ports: ["sig", "w1", "w2", "w_ext"]
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "w1".into(), "w2".into(), "w_ext".into()],
            devices: vec![
                pdiode("D1", "sig", "w1"),
                pdiode("D2", "sig", "w2"),
                pdiode("D3", "sig", "w_ext"),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "vdd".into(), "vdd_ext".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![
                    conn("sig", "sig"),
                    conn("w1", "vdd"),
                    conn("w2", "vdd"),
                    conn("w_ext", "vdd_ext"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, child_mod.clone()],
        ..Default::default()
    };
    let child_shapes = [
        // D1 in well 1 (local tap w1)
        ("nwell", rect(0, 0, 3000, 4000), ""),
        ("pplus", rect(500, 500, 2500, 2500), ""),
        ("diode_mk", rect(1000, 1000, 2000, 2000), ""),
        ("diff", rect(1000, 1000, 2000, 2000), "sig"),
        ("tap", rect(1000, 3000, 2000, 3500), "w1"),
        // D2 in well 2 (local tap w2) — identical size & signal net as D1
        ("nwell", rect(10000, 0, 13000, 4000), ""),
        ("pplus", rect(10500, 500, 12500, 2500), ""),
        ("diode_mk", rect(11000, 1000, 12000, 2000), ""),
        ("diff", rect(11000, 1000, 12000, 2000), "sig"),
        ("tap", rect(11000, 3000, 12000, 3500), "w2"),
        // D3 in well 3 whose tap lives in the parent (cross-hierarchy)
        ("nwell", rect(20000, 0, 23000, 4000), ""),
        ("pplus", rect(20500, 500, 22500, 2500), ""),
        ("diode_mk", rect(21000, 1000, 22000, 2000), ""),
        ("diff", rect(21000, 1000, 22000, 2000), "sig"),
    ];
    let parent_shapes = [("tap", rect(21000, 3000, 22000, 3500), "vdd_ext")];
    let tree = tree_of(vec![
        cell_message(
            "top",
            &parent_shapes,
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
        ),
        cell_message("sub", &child_shapes, Vec::new()),
    ]);
    let currents = held(&[
        ("XX1.D1", &[("a", MA), ("c", -MA)]),
        ("XX1.D2", &[("a", 5.0 * MA), ("c", -5.0 * MA)]),
        ("XX1.D3", &[("a", 2.0 * MA), ("c", -2.0 * MA)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&tree, &pkg).shapes;
    let by_rect: HashMap<Rect, f64> = found
        .iter()
        .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(by_rect[&rect(1000, 1000, 2000, 2000)], -1.0);
    assert_eq!(by_rect[&rect(1000, 3000, 2000, 3500)], 1.0);
    assert_eq!(by_rect[&rect(11000, 1000, 12000, 2000)], -5.0);
    assert_eq!(by_rect[&rect(11000, 3000, 12000, 3500)], 5.0);
    assert_eq!(by_rect[&rect(21000, 1000, 22000, 2000)], -2.0);
    assert_eq!(by_rect[&rect(21000, 3000, 22000, 3500)], 2.0);

    // When `w_ext` is also tied to `vdd` alongside `w1` and `w2`, an unlabeled
    // child `nwell` with a parent tap on `vdd` is ambiguous and refused cleanly
    // rather than splitting D1's or D2's current onto D3's diffusion.
    let tied_top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "vdd".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![
                    conn("sig", "sig"),
                    conn("w1", "vdd"),
                    conn("w2", "vdd"),
                    conn("w_ext", "vdd"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tied_pkg = Package {
        top: "top".to_string(),
        modules: vec![tied_top_mod, child_mod],
        ..Default::default()
    };
    let tied_parent_shapes = [("tap", rect(21000, 3000, 22000, 3500), "vdd")];
    let ambiguous_tree = tree_of(vec![
        cell_message(
            "top",
            &tied_parent_shapes,
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
        ),
        cell_message("sub", &child_shapes, Vec::new()),
    ]);
    let words = reported(inlets_of(&ambiguous_tree, &tied_pkg, &pdk, false));
    assert!(
        words.contains("whose tap is on vdd in X1")
            && words.contains("can't be told apart among child well/substrate nets w1, w2, w_ext"),
        "{words}"
    );

    // Labeling D3's child `nwell` with `"w_ext"` disambiguates the parent tap
    // and delivers each diode's current strictly to its own diffusion and tap.
    let mut labeled_child_shapes = child_shapes;
    labeled_child_shapes[10] = ("nwell", rect(20000, 0, 23000, 4000), "w_ext");
    let labeled_tree = tree_of(vec![
        cell_message(
            "top",
            &tied_parent_shapes,
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
        ),
        cell_message("sub", &labeled_child_shapes, Vec::new()),
    ]);
    let labeled_found = steady(&entering(&labeled_tree, &tied_pkg, &pdk, &currents).unwrap());
    let labeled_shapes = flat(&labeled_tree, &tied_pkg).shapes;
    let labeled_by_rect: HashMap<Rect, f64> = labeled_found
        .iter()
        .map(|(&k, &a)| (labeled_shapes[k as usize].rect, rounded(a)))
        .collect();
    assert_eq!(labeled_by_rect[&rect(1000, 1000, 2000, 2000)], -1.0);
    assert_eq!(labeled_by_rect[&rect(1000, 3000, 2000, 3500)], 1.0);
    assert_eq!(labeled_by_rect[&rect(11000, 1000, 12000, 2000)], -5.0);
    assert_eq!(labeled_by_rect[&rect(11000, 3000, 12000, 3500)], 5.0);
    assert_eq!(labeled_by_rect[&rect(21000, 1000, 22000, 2000)], -2.0);
    assert_eq!(labeled_by_rect[&rect(21000, 3000, 22000, 3500)], 2.0);
}

/// Across three levels of hierarchy (`top -> X1 (mid) -> X2 (leaf)`), when
/// `top` ties `mid`'s two well ports `mw1` and `mw2` to `vdd`, unlabeled and
/// matching-labeled child wells in `leaf` whose taps live in `mid` on `mw1` and
/// `mw2` resolve uniquely in their nearest shared ancestor (`mid`), delivering
/// each diode's current strictly to its own diffusion and tap; swapped child
/// `nwell` labels conflicting with `mid`'s tap nets are refused even though
/// both resolve to `vdd` at top level, and when `mid` itself ties both `w1` and
/// `w2` to `mw1`, unlabeled or multi-labeled wells are refused as ambiguous
/// while distinct matching labels disambiguate them.
#[test]
fn three_level_cross_hierarchy_diode_taps_resolve_in_nearest_ancestor() {
    let pdk = gf180();
    let pdiode = |name: &str, a: &str, c: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: a.to_string(),
            c: c.to_string(),
            cell: "diode_pd2nw_03v3".to_string(),
            device_class: "pdiode".to_string(),
            width_nm: 1000,
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let ports = |names: &[&str]| -> Vec<Port> {
        names
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect()
    };
    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };

    let leaf_mod = Module {
        name: "leaf".to_string(),
        ports: ports(&["sig", "w1", "w2"]),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "w1".into(), "w2".into()],
            devices: vec![pdiode("D1", "sig", "w1"), pdiode("D2", "sig", "w2")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid_mod = |w2_net: &str| Module {
        name: "mid".to_string(),
        ports: ports(&["sig", "mw1", "mw2"]),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "mw1".into(), "mw2".into()],
            instances: vec![Instance {
                name: "X2".to_string(),
                module: "leaf".to_string(),
                connections: vec![conn("sig", "sig"), conn("w1", "mw1"), conn("w2", w2_net)],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".into(), "vdd".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "mid".to_string(),
                connections: vec![conn("sig", "sig"), conn("mw1", "vdd"), conn("mw2", "vdd")],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let build_tree = |tap2_net: &str, well1_nets: &[&str], well2_nets: &[&str]| {
        let mut leaf_shapes: Vec<(&str, Rect, &str)> = Vec::new();
        for &w1 in well1_nets {
            leaf_shapes.push(("nwell", rect(0, 0, 3000, 4000), w1));
        }
        leaf_shapes.extend([
            ("pplus", rect(500, 500, 2500, 2500), ""),
            ("diode_mk", rect(1000, 1000, 2000, 2000), ""),
            ("diff", rect(1000, 1000, 2000, 2000), "sig"),
        ]);
        for &w2 in well2_nets {
            leaf_shapes.push(("nwell", rect(10000, 0, 13000, 4000), w2));
        }
        leaf_shapes.extend([
            ("pplus", rect(10500, 500, 12500, 2500), ""),
            ("diode_mk", rect(11000, 1000, 12000, 2000), ""),
            ("diff", rect(11000, 1000, 12000, 2000), "sig"),
        ]);
        let mid_shapes = [
            ("tap", rect(1000, 3000, 2000, 3500), "mw1"),
            ("tap", rect(11000, 3000, 12000, 3500), tap2_net),
        ];
        tree_of(vec![
            cell_message(
                "top",
                &[],
                vec![Placement {
                    name: "X1".to_string(),
                    cell: "mid".to_string(),
                    ..Default::default()
                }],
            ),
            cell_message(
                "mid",
                &mid_shapes,
                vec![Placement {
                    name: "X2".to_string(),
                    cell: "leaf".to_string(),
                    ..Default::default()
                }],
            ),
            cell_message("leaf", &leaf_shapes, Vec::new()),
        ])
    };

    let separate_pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod.clone(), mid_mod("mw2"), leaf_mod.clone()],
        ..Default::default()
    };
    let currents = held(&[
        ("XX1.XX2.D1", &[("a", MA), ("c", -MA)]),
        ("XX1.XX2.D2", &[("a", 5.0 * MA), ("c", -5.0 * MA)]),
    ]);
    let assert_isolated = |tree: &Tree, pkg: &Package| {
        let found = steady(&entering(tree, pkg, &pdk, &currents).unwrap());
        let flat_shapes = flat(tree, pkg).shapes;
        let by_rect: HashMap<Rect, f64> = found
            .iter()
            .map(|(&k, &a)| (flat_shapes[k as usize].rect, rounded(a)))
            .collect();
        assert_eq!(by_rect[&rect(1000, 1000, 2000, 2000)], -1.0);
        assert_eq!(by_rect[&rect(1000, 3000, 2000, 3500)], 1.0);
        assert_eq!(by_rect[&rect(11000, 1000, 12000, 2000)], -5.0);
        assert_eq!(by_rect[&rect(11000, 3000, 12000, 3500)], 5.0);
    };

    // Unlabeled wells in `leaf` resolve via `mid`'s distinct tap nets `mw1` and `mw2`.
    assert_isolated(&build_tree("mw2", &[""], &[""]), &separate_pkg);

    // Matching child `nwell` labels (`"w1"` in well 1, `"w2"` in well 2) also
    // succeed and keep currents strictly isolated.
    assert_isolated(&build_tree("mw2", &["w1"], &["w2"]), &separate_pkg);

    // Swapped child `nwell` labels (`"w2"` on well 1 whose tap is `mw1`, `"w1"`
    // on well 2 whose tap is `mw2`) conflict with the tap nets in `mid` even
    // though `top` ties both `mw1` and `mw2` to `vdd`, so they must be refused.
    let swapped_tree = build_tree("mw2", &["w2"], &["w1"]);
    let words = reported(inlets_of(&swapped_tree, &separate_pkg, &pdk, false));
    assert!(
        words.contains("has nwell label w2 conflicting with its tap on X1/mw1 in X1/X2"),
        "{words}"
    );
    let words = reported(entering(&swapped_tree, &separate_pkg, &pdk, &currents));
    assert!(
        words.contains("has nwell label w2 conflicting with its tap on X1/mw1 in X1/X2"),
        "{words}"
    );

    // When `mid` itself ties both `w1` and `w2` to `mw1`, unlabeled wells in
    // `leaf` are genuinely ambiguous in `mid` and must be refused, while
    // distinct matching labels disambiguate them and overlapping distinct
    // labels on one well are refused as ambiguous.
    let tied_mid_pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, mid_mod("mw1"), leaf_mod],
        ..Default::default()
    };
    let tied_mid_tree = build_tree("mw1", &[""], &[""]);
    let words = reported(inlets_of(&tied_mid_tree, &tied_mid_pkg, &pdk, false));
    assert!(
        words.contains("whose tap is on X1/mw1 in X1/X2")
            && words.contains("can't be told apart among child well/substrate nets w1, w2"),
        "{words}"
    );
    assert_isolated(&build_tree("mw1", &["w1"], &["w2"]), &tied_mid_pkg);
    let multi_label_tree = build_tree("mw1", &["w1", "w2"], &["w2"]);
    let words = reported(inlets_of(&multi_label_tree, &tied_mid_pkg, &pdk, false));
    assert!(
        words.contains("whose tap is on X1/mw1 in X1/X2")
            && words.contains("has ambiguous nwell labels w1, w2"),
        "{words}"
    );
}

/// A descriptor with two capacitor classes sharing a top layer and using
/// different bottom layers selects one bottom plate per top plate (both for
/// inlets and in `cell_of`, without duplicate face keys or missing-layer
/// refusals), and `cell_of` ignores parent metal on the bottom layer over a
/// child capacitor.
#[test]
fn shared_top_layer_capacitors_and_parent_metal_over_child_bottom_plate() {
    let mut pdk = gf180();
    // Add a second MIM layout sharing `capm` over `m3` with its own marker.
    pdk.layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_m3".to_string(),
            plate: "capm".to_string(),
            bottom: "m3".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_m3_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    let pkg = bare(vec![
        sized_capacitor("C_m4", "cap_mim_2f0fF", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C_m3", "cap_mim_m3", ("a", "b"), (5000, 5000), 1),
    ]);
    // C_m4 overlaps only m4; C_m3 overlaps both m3 and m4 and is resolved by
    // its distinguishing marker `cap_m3_mk` (whereas C_m4 carries `cap_mk`).
    let shapes = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("m3", rect(10000, 0, 17000, 7000), "b"),
        ("m4", rect(10000, 0, 17000, 7000), "b"),
        ("capm", rect(11000, 1000, 16000, 6000), "a"),
        ("cap_m3_mk", rect(11000, 1000, 16000, 6000), ""),
    ];
    let tree = drawn(&pkg, &shapes);
    let read = flat(&tree, &pkg);
    let cell = cell_of(&read, &pdk, &[]).expect("shared-top cell_of");
    // Exactly 2 top faces + 2 bottom faces (no duplicates), matching m4 and m3.
    let face_keys: HashSet<i64> = cell.faces.iter().map(|f| f.key).collect();
    assert_eq!(cell.faces.len(), 4);
    assert_eq!(face_keys.len(), 4);
    let bottom_layers: HashMap<Rect, &str> = cell
        .faces
        .iter()
        .filter(|f| &*f.layer != "capm")
        .map(|f| (f.rect, &*f.layer))
        .collect();
    assert_eq!(bottom_layers[&rect(1000, 1000, 6000, 6000)], "m4");
    assert_eq!(bottom_layers[&rect(11000, 1000, 16000, 6000)], "m3");

    let currents = held(&[
        ("C_m4", &[("a", MA), ("b", -MA)]),
        ("C_m3", &[("a", 3.0 * MA), ("b", -3.0 * MA)]),
    ]);
    let found = steady(&entering(&tree, &pkg, &pdk, &currents).unwrap());
    assert_eq!(rounded(found[&1]), -1.0);
    assert_eq!(rounded(found[&(shapes.len() as i64 + 1)]), 1.0);
    assert_eq!(rounded(found[&5]), -3.0);
    assert_eq!(rounded(found[&(shapes.len() as i64 + 5)]), 3.0);

    // When both layouts sharing `capm` have distinguishing markers, an unmarked
    // top plate is refused for missing distinguishing markers both when
    // overlapping multiple bottom layers and when overlapping only one (`m3`),
    // in both `cell_of` and `inlets_of`.
    let ambiguous = [
        ("m3", rect(0, 0, 7000, 7000), "b"),
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
    ];
    let ambiguous_tree = drawn(&pkg, &ambiguous);
    let words = reported(cell_of(&flat(&ambiguous_tree, &pkg), &pdk, &[]));
    assert!(
        words.contains("under no distinguishing marker (cap_m3_mk, cap_mk) for its bottom plate"),
        "{words}"
    );
    let words = reported(inlets_of(&ambiguous_tree, &pkg, &pdk, false));
    assert!(
        words.contains("under no distinguishing marker (cap_m3_mk, cap_mk) for its bottom plate"),
        "{words}"
    );

    let unmarked_over_m3 = [
        ("m3", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
    ];
    let unmarked_m3_tree = drawn(&pkg, &unmarked_over_m3);
    let words = reported(cell_of(&flat(&unmarked_m3_tree, &pkg), &pdk, &[]));
    assert!(
        words.contains("under no distinguishing marker (cap_m3_mk, cap_mk) for its bottom plate"),
        "{words}"
    );
    let words = reported(inlets_of(&unmarked_m3_tree, &pkg, &pdk, false));
    assert!(
        words.contains("under no distinguishing marker (cap_m3_mk, cap_mk) for its bottom plate"),
        "{words}"
    );

    // When neither shared-top layout has distinguishing markers
    // (`diff_all.is_empty()`), a plate overlapping both `m3` and `m4` still
    // refuses cleanly for multiple overlapping bottom layers.
    let mut markerless_pdk = pdk.clone();
    for cap in &mut markerless_pdk.layout.get_or_insert_default().capacitors {
        cap.markers.clear();
    }
    let words = reported(cell_of(&flat(&ambiguous_tree, &pkg), &markerless_pdk, &[]));
    assert!(words.contains("over m3 and m4 of a net"), "{words}");
    let words = reported(inlets_of(&ambiguous_tree, &pkg, &markerless_pdk, false));
    assert!(words.contains("over m3 and m4 of a net"), "{words}");

    // When one shared-top layout explicitly has no markers (`cap_mim_m3` with
    // `markers: []`) while `cap_mim_2f0fF` requires `cap_mk`, an unmarked plate
    // matches the empty marker signature (`m3`): over `m3` it selects `m3`, and
    // over only `m4` it is refused for missing `m3`.
    let mut empty_sig_pdk = gf180();
    empty_sig_pdk
        .layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_m3".to_string(),
            plate: "capm".to_string(),
            bottom: "m3".to_string(),
            plate_cut: "capm_via".to_string(),
            ..Default::default()
        });
    let m3_only_pkg = bare(vec![sized_capacitor(
        "C_m3",
        "cap_mim_m3",
        ("a", "b"),
        (5000, 5000),
        1,
    )]);
    let empty_sig_m3_tree = drawn(&m3_only_pkg, &unmarked_over_m3);
    let empty_sig_cell = cell_of(&flat(&empty_sig_m3_tree, &m3_only_pkg), &empty_sig_pdk, &[])
        .expect("empty-signature m3 cell_of");
    let empty_sig_bottom = empty_sig_cell
        .faces
        .iter()
        .find(|f| &*f.layer != "capm")
        .expect("m3 bottom face");
    assert_eq!(&*empty_sig_bottom.layer, "m3");
    assert!(inlets_of(&empty_sig_m3_tree, &m3_only_pkg, &empty_sig_pdk, false).is_ok());

    let unmarked_over_m4 = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
    ];
    let unmarked_m4_tree = drawn(&pkg, &unmarked_over_m4);
    let words = reported(cell_of(&flat(&unmarked_m4_tree, &pkg), &empty_sig_pdk, &[]));
    assert!(words.contains("over no m3 of a net"), "{words}");
    let words = reported(inlets_of(&unmarked_m4_tree, &pkg, &empty_sig_pdk, false));
    assert!(words.contains("over no m3 of a net"), "{words}");

    // Distinguishing markers are honored even when only the wrong bottom layer
    // overlaps, and conflicting markers are refused in both `cell_of` and
    // `inlets_of`.
    let cap_mk_over_m3 = [
        ("m3", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
    ];
    let cap_mk_tree = drawn(&pkg, &cap_mk_over_m3);
    let words = reported(cell_of(&flat(&cap_mk_tree, &pkg), &pdk, &[]));
    assert!(words.contains("over no m4 of a net"), "{words}");
    let words = reported(inlets_of(&cap_mk_tree, &pkg, &pdk, false));
    assert!(words.contains("over no m4 of a net"), "{words}");

    let cap_m3_mk_over_m4 = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_m3_mk", rect(1000, 1000, 6000, 6000), ""),
    ];
    let cap_m3_tree = drawn(&pkg, &cap_m3_mk_over_m4);
    let words = reported(cell_of(&flat(&cap_m3_tree, &pkg), &pdk, &[]));
    assert!(words.contains("over no m3 of a net"), "{words}");
    let words = reported(inlets_of(&cap_m3_tree, &pkg, &pdk, false));
    assert!(words.contains("over no m3 of a net"), "{words}");

    let conflicting_markers = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("cap_m3_mk", rect(1000, 1000, 6000, 6000), ""),
    ];
    let conflict_tree = drawn(&pkg, &conflicting_markers);
    let words = reported(cell_of(&flat(&conflict_tree, &pkg), &pdk, &[]));
    assert!(words.contains("under conflicting markers"), "{words}");
    let words = reported(inlets_of(&conflict_tree, &pkg, &pdk, false));
    assert!(words.contains("under conflicting markers"), "{words}");

    // Child capacitor with same-net parent m4 drawn directly over its bottom
    // plate at flat index 0: both `cell_of` and `inlets` must select the
    // child's own m4 plate, not the parent's shape at index 0.
    let child_mod = Module {
        name: "sub".to_string(),
        ports: ["p1", "bot"]
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p1".into(), "bot".into()],
            devices: vec![sized_capacitor(
                "C1",
                "cap_mim_2f0fF",
                ("p1", "bot"),
                (5000, 5000),
                1,
            )],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let conn = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![conn("p1", "a"), conn("bot", "b")],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let hier_pkg = Package {
        top: "top".to_string(),
        modules: vec![top_mod, child_mod],
        ..Default::default()
    };
    let hier_tree = tree_of(vec![
        cell_message(
            "top",
            &[("m4", rect(0, 0, 10000, 10000), "b")],
            vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
        ),
        cell_message(
            "sub",
            &[
                ("m4", rect(1000, 1000, 8000, 8000), "bot"),
                ("capm", rect(2000, 2000, 7000, 7000), "p1"),
            ],
            Vec::new(),
        ),
    ]);
    let hier_flat = flat(&hier_tree, &hier_pkg);
    let hier_cell = cell_of(&hier_flat, &gf180(), &[]).expect("child cell_of");
    let bottom_face = hier_cell
        .faces
        .iter()
        .find(|f| &*f.layer == "m4")
        .expect("bottom face");
    assert_eq!(hier_flat.paths[bottom_face.plate], "X1");
    assert_eq!(&*hier_flat.local_nets[bottom_face.plate], "bot");
    let hier_inlets = inlets_of(&hier_tree, &hier_pkg, &gf180(), false).expect("child inlets");
    let b_inlet = hier_inlets
        .inlets
        .iter()
        .find(|i| i.device == "XX1.C1" && i.terminal == "b")
        .expect("b inlet");
    assert_eq!(b_inlet.region, bottom_face.key);
}

/// Singleton and mixed groups validate drawing-rule presence and drawn layers
/// identically, leaving schematic cells with no drawing rule eligible for the
/// missing-drawing current check; exact dimension matching activates when
/// multiple drawable subgroups share those layers (leaving single-subgroup
/// dimension mismatches for `matching`'s `unit devices` and `dummies` rules).
#[test]
fn singleton_passives_validate_layers_and_leave_undrawn_cells_to_current_check() {
    let mut pdk = gf180();
    pdk.layout
        .get_or_insert_default()
        .resistors
        .push(pdk_rust_proto::ledare::ResistorLayout {
            cell: "nplus_res".to_string(),
            body: "nres_body".to_string(),
            head: "diff".to_string(),
            ..Default::default()
        });
    pdk.layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_m3".to_string(),
            plate: "capm".to_string(),
            bottom: "m3".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_m3_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });

    // Singleton resistor with wrong drawn layers is refused.
    let res_pkg = bare(vec![sized_resistor(
        "R1",
        "ppolyf_u_1k",
        "poly_high",
        ("a", "b"),
        (1000, 5000),
        1,
    )]);
    let wrong_res_layers = [
        ("nres_body", rect(0, 0, 1000, 5000), ""),
        ("diff", rect(0, -1000, 1000, 0), "a"),
        ("diff", rect(0, 5000, 1000, 6000), "b"),
    ];
    let words = reported(inlets_of(
        &drawn(&res_pkg, &wrong_res_layers),
        &res_pkg,
        &pdk,
        false,
    ));
    assert!(words.contains("matches none"), "{words}");

    // Singleton capacitor with wrong drawn bottom layer is refused.
    let cap_pkg = bare(vec![sized_capacitor(
        "C1",
        "cap_mim_2f0fF",
        ("a", "b"),
        (5000, 8000),
        1,
    )]);
    let wrong_cap_layers = [
        ("m3", rect(0, 0, 8000, 10000), "b"),
        ("capm", rect(1000, 1000, 6000, 9000), "a"),
        ("cap_m3_mk", rect(1000, 1000, 6000, 9000), ""),
    ];
    let words = reported(inlets_of(
        &drawn(&cap_pkg, &wrong_cap_layers),
        &cap_pkg,
        &pdk,
        false,
    ));
    assert!(words.contains("matches none"), "{words}");

    // Singleton resistor/capacitor on matching layers with altered dimensions
    // is accepted so `matching`'s `unit devices`/`dummies` rules can report it.
    let altered_res = [
        ("resistor", rect(0, 0, 2000, 5000), ""),
        ("poly", rect(0, -1000, 2000, 0), "a"),
        ("poly", rect(0, 5000, 2000, 6000), "b"),
    ];
    assert!(inlets_of(&drawn(&res_pkg, &altered_res), &res_pkg, &pdk, false).is_ok());
    let altered_cap = [
        ("m4", rect(0, 0, 12000, 10000), "b"),
        ("capm", rect(1000, 1000, 9000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 9000, 6000), ""),
    ];
    assert!(inlets_of(&drawn(&cap_pkg, &altered_cap), &cap_pkg, &pdk, false).is_ok());

    // Once two drawable subgroups share the same layers, mismatched dimensions
    // are refused.
    let two_caps = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 8000), 1),
        sized_capacitor("C2", "cap_mim_2f0fF", ("a", "b"), (6000, 6000), 1),
    ]);
    let words = reported(inlets_of(
        &drawn(&two_caps, &altered_cap),
        &two_caps,
        &pdk,
        false,
    ));
    assert!(
        words.contains("(8000 x 5000 nm)") && words.contains("matches none"),
        "{words}"
    );

    // A resistor cell with no drawing rule beside a drawn resistor does not
    // block the drawn resistor and is still reported if it draws current.
    let mixed_pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor(
            "R2",
            "undrawn_diff_res",
            "diff_res",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
    ]);
    let r1_only = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
    ];
    let tree = drawn(&mixed_pkg, &r1_only);
    let quiet_r2 = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 0.0), ("b", 0.0), ("body", 0.0)]),
    ]);
    assert!(entering(&tree, &mixed_pkg, &pdk, &quiet_r2).is_ok());
    let active_r2 = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", MA), ("b", -MA), ("body", 0.0)]),
    ]);
    let words = reported(entering(&tree, &mixed_pkg, &pdk, &active_r2));
    assert!(
        words.contains("R2, a resistor between a and b, draws current"),
        "{words}"
    );

    // Alone, a cell with no drawing rule refuses a stray strip or plate drawn
    // on its nets.
    let undrawn_res = bare(vec![sized_resistor(
        "R2",
        "undrawn_diff_res",
        "diff_res",
        ("a", "b"),
        (1000, 5000),
        1,
    )]);
    let words = reported(inlets_of(
        &drawn(&undrawn_res, &r1_only),
        &undrawn_res,
        &pdk,
        false,
    ));
    assert!(words.contains("matches none"), "{words}");

    let undrawn_cap = bare(vec![sized_capacitor(
        "C2",
        "undrawn_cap",
        ("a", "b"),
        (5000, 8000),
        1,
    )]);
    let words = reported(inlets_of(
        &drawn(&undrawn_cap, &altered_cap),
        &undrawn_cap,
        &pdk,
        false,
    ));
    assert!(words.contains("matches none"), "{words}");
}

/// When a descriptor shares one resistor `body` layer across multiple `head`
/// layers (e.g. `poly` and `m1` or `diff`), each `(body, head)` layer pair is
/// evaluated independently so an unrelated same-net shape on another head
/// layer cannot mask or hijack a valid strip regardless of shape order; when
/// multiple head layers form valid opposite-end strips on the same body,
/// candidate selection resolves by class, size, and distinguishing markers,
/// refusing genuine ambiguity.
#[test]
fn shared_body_layer_resistors_preserve_head_layer_candidates() {
    let mut pdk = gf180();
    let ppoly_markers = pdk
        .layout
        .resistors
        .iter()
        .find(|r| r.cell == "ppolyf_u_1k")
        .expect("ppolyf_u_1k layout")
        .markers
        .clone();
    pdk.layout
        .get_or_insert_default()
        .resistors
        .push(pdk_rust_proto::ledare::ResistorLayout {
            cell: "m1_res".to_string(),
            body: "resistor".to_string(),
            head: "m1".to_string(),
            markers: ppoly_markers,
            ..Default::default()
        });

    let poly_only_pkg = bare(vec![sized_resistor(
        "R1",
        "ppolyf_u_1k",
        "poly_high",
        ("a", "b"),
        (1000, 5000),
        1,
    )]);
    let currents = held(&[("R1", &[("a", 2.0 * MA), ("b", -2.0 * MA), ("body", 0.0)])]);

    // A same-net `m1` shape touching one end of a `ppolyf_u_1k` strip must
    // neither break strip recognition nor steal the head from `poly`, in
    // either shape order (`m1` before `poly` or `poly` before `m1`).
    let m1_before_poly = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("m1", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
    ];
    let poly_before_m1 = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("m1", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
    ];
    // Even when `m1` forms a full opposite-end strip on the same body, only
    // `ppolyf_u_1k` is in the module, so `poly` is selected cleanly.
    let m1_both_ends = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("m1", rect(0, -1000, 1000, 0), "a"),
        ("m1", rect(0, 5000, 1000, 6000), "b"),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
    ];
    for shapes in [&m1_before_poly[..], &poly_before_m1[..], &m1_both_ends[..]] {
        let tree = drawn(&poly_only_pkg, shapes);
        let found = steady(&entering(&tree, &poly_only_pkg, &pdk, &currents).unwrap());
        let flat_shapes = flat(&tree, &poly_only_pkg).shapes;
        let by_layer_rect: HashMap<(&str, Rect), f64> = found
            .iter()
            .map(|(&k, &a)| {
                let s = &flat_shapes[k as usize];
                ((&*s.layer, s.rect), rounded(a))
            })
            .collect();
        assert_eq!(by_layer_rect.len(), 2, "{by_layer_rect:?}");
        assert_eq!(by_layer_rect[&("poly", rect(0, -1000, 1000, 0))], -2.0);
        assert_eq!(by_layer_rect[&("poly", rect(0, 5000, 1000, 6000))], 2.0);
    }

    // Genuine ambiguity: both `poly` and `m1` form valid opposite-end strips
    // on the same body, and both `ppolyf_u_1k` and `m1_res` (same size, no
    // distinguishing markers) exist on `(a, b)` -> refused cleanly.
    let both_pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "m1_res", "m1_res", ("a", "b"), (1000, 5000), 1),
    ]);
    let words = reported(inlets_of(
        &drawn(&both_pkg, &m1_both_ends),
        &both_pkg,
        &pdk,
        false,
    ));
    assert!(
        words.contains("can't be told apart among m1_res, ppolyf_u_1k"),
        "{words}"
    );

    // When a body with multiple registered head layers yields no valid strip
    // on any head layer, it is refused with per-head-layer diagnostics.
    let bare_body = [("resistor", rect(0, 0, 1000, 5000), "")];
    let words = reported(inlets_of(
        &drawn(&poly_only_pkg, &bare_body),
        &poly_only_pkg,
        &pdk,
        false,
    ));
    assert!(
        words.contains("m1: heads on no side") && words.contains("poly: heads on no side"),
        "{words}"
    );

    // Multi-candidate strips sharing `resistor` across `poly` and `diff`
    // disambiguate cleanly by distinguishing BODY/STRIP markers and route each
    // resistor's current to its own head layer.
    let mut diff_pdk = gf180();
    diff_pdk.layout.get_or_insert_default().resistors.push(
        pdk_rust_proto::ledare::ResistorLayout {
            cell: "diff_res".to_string(),
            body: "resistor".to_string(),
            head: "diff".to_string(),
            markers: vec![
                Marker {
                    layer: "res_mk".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "sab".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "nplus".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::STRIP.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let poly_and_diff_pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "diff_res", "diff_res", ("a", "b"), (1000, 5000), 1),
    ]);
    let marked_shapes = [
        // Strip 0 (x=0..1000): both poly and diff heads, marked with hres -> R1 (poly)
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("diff", rect(0, -1000, 1000, 0), "a"),
        ("diff", rect(0, 5000, 1000, 6000), "b"),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
        ("hres", rect(-400, -1400, 1400, 6400), ""),
        // Strip 1 (x=5000..6000): both poly and diff heads, marked with nplus -> R2 (diff)
        ("resistor", rect(5000, 0, 6000, 5000), ""),
        ("diff", rect(5000, -1000, 6000, 0), "a"),
        ("diff", rect(5000, 5000, 6000, 6000), "b"),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 5000, 6000, 6000), "b"),
        ("nplus", rect(4600, -1400, 6400, 6400), ""),
    ];
    let diff_tree = drawn(&poly_and_diff_pkg, &marked_shapes);
    let diff_currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 4.0 * MA), ("b", -4.0 * MA), ("body", 0.0)]),
    ]);
    let diff_found =
        steady(&entering(&diff_tree, &poly_and_diff_pkg, &diff_pdk, &diff_currents).unwrap());
    let diff_flat = flat(&diff_tree, &poly_and_diff_pkg).shapes;
    let diff_by_lr: HashMap<(&str, Rect), f64> = diff_found
        .iter()
        .map(|(&k, &a)| {
            let s = &diff_flat[k as usize];
            ((&*s.layer, s.rect), rounded(a))
        })
        .collect();
    assert_eq!(diff_by_lr.len(), 4, "{diff_by_lr:?}");
    assert_eq!(diff_by_lr[&("poly", rect(0, -1000, 1000, 0))], -1.0);
    assert_eq!(diff_by_lr[&("poly", rect(0, 5000, 1000, 6000))], 1.0);
    assert_eq!(diff_by_lr[&("diff", rect(5000, -1000, 6000, 0))], -4.0);
    assert_eq!(diff_by_lr[&("diff", rect(5000, 5000, 6000, 6000))], 4.0);
}

/// When two resistor classes share a body layer with different head layers,
/// different dimensions, and distinguishing BODY/STRIP markers, a multi-head
/// strip candidate still validates the distinguishing markers across all
/// competing classes before accepting a sole size match: matching dimensions
/// and markers route each resistor's current strictly to its own body and head
/// layer, while swapped dimensions vs markers are refused cleanly.
#[test]
fn shared_body_layer_resistors_validate_markers_before_sole_size_match() {
    let mut pdk = gf180();
    pdk.layout
        .get_or_insert_default()
        .resistors
        .push(pdk_rust_proto::ledare::ResistorLayout {
            cell: "diff_res".to_string(),
            body: "resistor".to_string(),
            head: "diff".to_string(),
            markers: vec![
                Marker {
                    layer: "res_mk".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "sab".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "nplus".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::STRIP.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "diff_res", "diff_res", ("a", "b"), (1000, 8000), 1),
    ]);
    let build_shapes = |marker_5k: &'static str, marker_8k: &'static str| {
        [
            // Strip 0 (1000 x 5000): valid opposite-end poly AND diff heads
            ("resistor", rect(0, 0, 1000, 5000), ""),
            ("diff", rect(0, -1000, 1000, 0), "a"),
            ("diff", rect(0, 5000, 1000, 6000), "b"),
            ("poly", rect(0, -1000, 1000, 0), "a"),
            ("poly", rect(0, 5000, 1000, 6000), "b"),
            (marker_5k, rect(-400, -1400, 1400, 6400), ""),
            // Strip 1 (1000 x 8000): valid opposite-end poly AND diff heads
            ("resistor", rect(5000, 0, 6000, 8000), ""),
            ("diff", rect(5000, -1000, 6000, 0), "a"),
            ("diff", rect(5000, 8000, 6000, 9000), "b"),
            ("poly", rect(5000, -1000, 6000, 0), "a"),
            ("poly", rect(5000, 8000, 6000, 9000), "b"),
            (marker_8k, rect(4600, -1400, 6400, 9400), ""),
        ]
    };
    let currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 4.0 * MA), ("b", -4.0 * MA), ("body", 0.0)]),
    ]);

    // Matching dimensions + markers (1000 x 5000 + hres, 1000 x 8000 + nplus)
    // routes R1 strictly to poly on strip 0 and R2 strictly to diff on strip 1.
    let matching_tree = drawn(&pkg, &build_shapes("hres", "nplus"));
    let found = steady(&entering(&matching_tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&matching_tree, &pkg).shapes;
    let by_lr: HashMap<(&str, Rect), f64> = found
        .iter()
        .map(|(&k, &a)| {
            let s = &flat_shapes[k as usize];
            ((&*s.layer, s.rect), rounded(a))
        })
        .collect();
    assert_eq!(by_lr.len(), 4, "{by_lr:?}");
    assert_eq!(by_lr[&("poly", rect(0, -1000, 1000, 0))], -1.0);
    assert_eq!(by_lr[&("poly", rect(0, 5000, 1000, 6000))], 1.0);
    assert_eq!(by_lr[&("diff", rect(5000, -1000, 6000, 0))], -4.0);
    assert_eq!(by_lr[&("diff", rect(5000, 8000, 6000, 9000))], 4.0);

    // Swapped dimensions vs markers (1000 x 5000 + nplus, 1000 x 8000 + hres)
    // must be refused cleanly rather than accepting a sole size match.
    let swapped_tree = drawn(&pkg, &build_shapes("nplus", "hres"));
    let words = reported(inlets_of(&swapped_tree, &pkg, &pdk, false));
    assert!(
        words.contains("matches none of the module's competing resistors (diff_res, ppolyf_u_1k)"),
        "{words}"
    );
    let words = reported(entering(&swapped_tree, &pkg, &pdk, &currents));
    assert!(
        words.contains("matches none of the module's competing resistors (diff_res, ppolyf_u_1k)"),
        "{words}"
    );
}

/// When two parallel resistor classes on the same local nets share a `body`
/// layer with different `head` layers and distinguishing BODY/STRIP markers,
/// strips that draw only one head layer still validate distinguishing markers
/// across all drawable schematic classes on that `body` layer: matching markers
/// route each device's current to its own heads, while swapped or missing
/// markers are refused cleanly (both on a sole `(body, head)` candidate and on
/// a sole size match).
#[test]
fn shared_body_layer_resistors_validate_markers_when_single_head_drawn() {
    let mut pdk = gf180();
    pdk.layout
        .get_or_insert_default()
        .resistors
        .push(pdk_rust_proto::ledare::ResistorLayout {
            cell: "diff_res".to_string(),
            body: "resistor".to_string(),
            head: "diff".to_string(),
            markers: vec![
                Marker {
                    layer: "res_mk".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "sab".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::BODY.into(),
                    ..Default::default()
                },
                Marker {
                    layer: "nplus".to_string(),
                    part: pdk_rust_proto::ledare::marker::Part::STRIP.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    let pkg = bare(vec![
        sized_resistor(
            "R1",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor("R2", "diff_res", "diff_res", ("a", "b"), (1000, 5000), 1),
    ]);
    let build_shapes = |marker_poly: Option<&'static str>, marker_diff: Option<&'static str>| {
        let mut shapes = vec![
            // Strip 0 (x=0..1000): ONLY poly heads
            ("resistor", rect(0, 0, 1000, 5000), ""),
            ("poly", rect(0, -1000, 1000, 0), "a"),
            ("poly", rect(0, 5000, 1000, 6000), "b"),
            // Strip 1 (x=5000..6000): ONLY diff heads
            ("resistor", rect(5000, 0, 6000, 5000), ""),
            ("diff", rect(5000, -1000, 6000, 0), "a"),
            ("diff", rect(5000, 5000, 6000, 6000), "b"),
        ];
        if let Some(layer) = marker_poly {
            shapes.push((layer, rect(-400, -1400, 1400, 6400), ""));
        }
        if let Some(layer) = marker_diff {
            shapes.push((layer, rect(4600, -1400, 6400, 6400), ""));
        }
        shapes
    };
    let currents = held(&[
        ("R1", &[("a", MA), ("b", -MA), ("body", 0.0)]),
        ("R2", &[("a", 4.0 * MA), ("b", -4.0 * MA), ("body", 0.0)]),
    ]);

    // Matching markers (`hres` on the poly-headed strip, `nplus` on the
    // diff-headed strip) succeed and route each device to its own heads.
    let matching_tree = drawn(&pkg, &build_shapes(Some("hres"), Some("nplus")));
    let found = steady(&entering(&matching_tree, &pkg, &pdk, &currents).unwrap());
    let flat_shapes = flat(&matching_tree, &pkg).shapes;
    let by_lr: HashMap<(&str, Rect), f64> = found
        .iter()
        .map(|(&k, &a)| {
            let s = &flat_shapes[k as usize];
            ((&*s.layer, s.rect), rounded(a))
        })
        .collect();
    assert_eq!(by_lr.len(), 4, "{by_lr:?}");
    assert_eq!(by_lr[&("poly", rect(0, -1000, 1000, 0))], -1.0);
    assert_eq!(by_lr[&("poly", rect(0, 5000, 1000, 6000))], 1.0);
    assert_eq!(by_lr[&("diff", rect(5000, -1000, 6000, 0))], -4.0);
    assert_eq!(by_lr[&("diff", rect(5000, 5000, 6000, 6000))], 4.0);

    // Swapped markers (`nplus` on the poly-headed strip, `hres` on the
    // diff-headed strip) must be refused cleanly.
    let swapped_tree = drawn(&pkg, &build_shapes(Some("nplus"), Some("hres")));
    let words = reported(inlets_of(&swapped_tree, &pkg, &pdk, false));
    assert!(
        words.contains("matches none of the module's resistors on them (R1, R2)"),
        "{words}"
    );
    let words = reported(entering(&swapped_tree, &pkg, &pdk, &currents));
    assert!(
        words.contains("matches none of the module's resistors on them (R1, R2)"),
        "{words}"
    );

    // Missing distinguishing markers on single-head strips are also refused.
    let unmarked_tree = drawn(&pkg, &build_shapes(None, None));
    let words = reported(inlets_of(&unmarked_tree, &pkg, &pdk, false));
    assert!(
        words.contains("matches none of the module's resistors on them (R1, R2)"),
        "{words}"
    );

    // Multi-size `ppolyf_u_1k` alongside `diff_res`: a sole size match on the
    // `poly` head layer still validates distinguishing markers across the
    // shared `resistor` body layer.
    let multi_size_pkg = bare(vec![
        sized_resistor(
            "R1a",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 5000),
            1,
        ),
        sized_resistor(
            "R1b",
            "ppolyf_u_1k",
            "poly_high",
            ("a", "b"),
            (1000, 8000),
            1,
        ),
        sized_resistor("R2", "diff_res", "diff_res", ("a", "b"), (1000, 5000), 1),
    ]);
    let bad_multi = [
        ("resistor", rect(0, 0, 1000, 5000), ""),
        ("poly", rect(0, -1000, 1000, 0), "a"),
        ("poly", rect(0, 5000, 1000, 6000), "b"),
        ("nplus", rect(-400, -1400, 1400, 6400), ""),
        ("resistor", rect(5000, 0, 6000, 8000), ""),
        ("poly", rect(5000, -1000, 6000, 0), "a"),
        ("poly", rect(5000, 8000, 6000, 9000), "b"),
        ("hres", rect(4600, -1400, 6400, 9400), ""),
        ("resistor", rect(10000, 0, 11000, 5000), ""),
        ("diff", rect(10000, -1000, 11000, 0), "a"),
        ("diff", rect(10000, 5000, 11000, 6000), "b"),
        ("nplus", rect(9600, -1400, 11400, 6400), ""),
    ];
    let words = reported(inlets_of(
        &drawn(&multi_size_pkg, &bad_multi),
        &multi_size_pkg,
        &pdk,
        false,
    ));
    assert!(
        words.contains("matches none of the module's resistors on them (R1a, R1b, R2)"),
        "{words}"
    );
}

/// When multiple capacitor classes in a descriptor share a top-plate layer
/// (including multiple classes on the same bottom layer alongside another
/// bottom layer), `plates_with_classes_in_flat_with_paths` preserves the
/// class(es) identified by the distinguishing marker signature so inlet
/// matching refuses wrong-class markers even for a sole schematic capacitor on
/// `(a, b)`, preserves single-subgroup dimension tolerance when the marker
/// matches, isolates parallel classes when markers and sizes match, and
/// refuses swapped markers/sizes, missing/conflicting markers, or identical
/// marker signatures on same-size parallel classes.
#[test]
fn shared_top_layer_capacitors_preserve_matched_class_signature() {
    let mut pdk = gf180();
    pdk.layout.get_or_insert_default().capacitors.extend([
        CapacitorLayout {
            cell: "cap_mim_m4_alt".to_string(),
            plate: "capm".to_string(),
            bottom: "m4".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_m4_alt_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        CapacitorLayout {
            cell: "cap_mim_m3".to_string(),
            plate: "capm".to_string(),
            bottom: "m3".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_m3_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);

    // Case 1: sole schematic candidate C1 (`cap_mim_2f0fF`, 5000 x 5000) on
    // `(a, b)` with a `capm/m4` plate marked for `cap_mim_m4_alt` (`cap_m4_alt_mk`).
    // `cell_of` still resolves the `m4` bottom plate, while `inlets_of` and
    // `entering` refuse the wrong-class marker.
    let sole_pkg = bare(vec![sized_capacitor(
        "C1",
        "cap_mim_2f0fF",
        ("a", "b"),
        (5000, 5000),
        1,
    )]);
    let sole_currents = held(&[("C1", &[("a", MA), ("b", -MA)])]);
    let wrong_m4_class = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_m4_alt_mk", rect(1000, 1000, 6000, 6000), ""),
    ];
    let wrong_tree = drawn(&sole_pkg, &wrong_m4_class);
    let wrong_cell = cell_of(&flat(&wrong_tree, &sole_pkg), &pdk, &[])
        .expect("cell_of resolves m4 from cap_m4_alt_mk");
    assert_eq!(wrong_cell.faces.len(), 2);
    let words = reported(inlets_of(&wrong_tree, &sole_pkg, &pdk, false));
    assert!(
        words.contains("matches none of the module's capacitors on them (C1)"),
        "{words}"
    );
    let words = reported(entering(&wrong_tree, &sole_pkg, &pdk, &sole_currents));
    assert!(
        words.contains("matches none of the module's capacitors on them (C1)"),
        "{words}"
    );

    // Missing or conflicting markers on the 3-class shared top layer are
    // refused cleanly in both `cell_of` and `inlets_of`.
    let unmarked = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
    ];
    let unmarked_tree = drawn(&sole_pkg, &unmarked);
    let words = reported(cell_of(&flat(&unmarked_tree, &sole_pkg), &pdk, &[]));
    assert!(
        words.contains(
            "under no distinguishing marker (cap_m3_mk, cap_m4_alt_mk, cap_mk) for its bottom plate"
        ),
        "{words}"
    );
    let words = reported(inlets_of(&unmarked_tree, &sole_pkg, &pdk, false));
    assert!(
        words.contains(
            "under no distinguishing marker (cap_m3_mk, cap_m4_alt_mk, cap_mk) for its bottom plate"
        ),
        "{words}"
    );
    let conflicting = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("cap_m4_alt_mk", rect(1000, 1000, 6000, 6000), ""),
    ];
    let conflicting_tree = drawn(&sole_pkg, &conflicting);
    let words = reported(cell_of(&flat(&conflicting_tree, &sole_pkg), &pdk, &[]));
    assert!(
        words.contains("under conflicting markers (cap_m4_alt_mk, cap_mk) for its bottom plate"),
        "{words}"
    );
    let words = reported(inlets_of(&conflicting_tree, &sole_pkg, &pdk, false));
    assert!(
        words.contains("under conflicting markers (cap_m4_alt_mk, cap_mk) for its bottom plate"),
        "{words}"
    );

    // Case 2: sole schematic candidate C1 (`cap_mim_2f0fF`, 5000 x 5000) with
    // the right marker (`cap_mk`) and altered dimensions (6000 x 5000) is
    // accepted, preserving single-subgroup dimension tolerance for `matching`.
    let altered_right_class = [
        ("m4", rect(0, 0, 8000, 7000), "b"),
        ("capm", rect(1000, 1000, 7000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 7000, 6000), ""),
    ];
    let altered_tree = drawn(&sole_pkg, &altered_right_class);
    assert!(inlets_of(&altered_tree, &sole_pkg, &pdk, false).is_ok());
    let altered_found = steady(&entering(&altered_tree, &sole_pkg, &pdk, &sole_currents).unwrap());
    assert_eq!(rounded(altered_found[&1]), -1.0);
    assert_eq!(
        rounded(altered_found[&(altered_right_class.len() as i64 + 1)]),
        1.0
    );

    // Case 3: all 3 classes in parallel on `(a, b)` with different sizes on the
    // two `m4` classes (`cap_mim_2f0fF` 5000 x 5000, `cap_mim_m4_alt` 6000 x
    // 6000, `cap_mim_m3` 5000 x 5000). Matching markers and sizes succeed and
    // isolate currents; swapping markers/sizes between the two `m4` classes is
    // refused.
    let three_pkg = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C2", "cap_mim_m4_alt", ("a", "b"), (6000, 6000), 1),
        sized_capacitor("C3", "cap_mim_m3", ("a", "b"), (5000, 5000), 1),
    ]);
    let three_currents = held(&[
        ("C1", &[("a", MA), ("b", -MA)]),
        ("C2", &[("a", 3.0 * MA), ("b", -3.0 * MA)]),
        ("C3", &[("a", 5.0 * MA), ("b", -5.0 * MA)]),
    ]);
    let build_three_shapes = |mk_5k: &'static str, mk_6k: &'static str| {
        [
            // Plate 0 (5000 x 5000) over m4
            ("m4", rect(0, 0, 7000, 7000), "b"),
            ("capm", rect(1000, 1000, 6000, 6000), "a"),
            (mk_5k, rect(1000, 1000, 6000, 6000), ""),
            // Plate 1 (6000 x 6000) over m4
            ("m4", rect(10000, 0, 18000, 8000), "b"),
            ("capm", rect(11000, 1000, 17000, 7000), "a"),
            (mk_6k, rect(11000, 1000, 17000, 7000), ""),
            // Plate 2 (5000 x 5000) over both m3 and m4, marked cap_m3_mk -> m3
            ("m3", rect(20000, 0, 27000, 7000), "b"),
            ("m4", rect(20000, 0, 27000, 7000), "b"),
            ("capm", rect(21000, 1000, 26000, 6000), "a"),
            ("cap_m3_mk", rect(21000, 1000, 26000, 6000), ""),
        ]
    };
    let matching_three = build_three_shapes("cap_mk", "cap_m4_alt_mk");
    let matching_three_tree = drawn(&three_pkg, &matching_three);
    let three_cell =
        cell_of(&flat(&matching_three_tree, &three_pkg), &pdk, &[]).expect("3-class cell_of");
    assert_eq!(three_cell.faces.len(), 6);
    let three_bottoms: HashMap<Rect, &str> = three_cell
        .faces
        .iter()
        .filter(|f| &*f.layer != "capm")
        .map(|f| (f.rect, &*f.layer))
        .collect();
    assert_eq!(three_bottoms[&rect(1000, 1000, 6000, 6000)], "m4");
    assert_eq!(three_bottoms[&rect(11000, 1000, 17000, 7000)], "m4");
    assert_eq!(three_bottoms[&rect(21000, 1000, 26000, 6000)], "m3");

    let three_found =
        steady(&entering(&matching_three_tree, &three_pkg, &pdk, &three_currents).unwrap());
    let n = matching_three.len() as i64;
    assert_eq!(rounded(three_found[&1]), -1.0);
    assert_eq!(rounded(three_found[&(n + 1)]), 1.0);
    assert_eq!(rounded(three_found[&4]), -3.0);
    assert_eq!(rounded(three_found[&(n + 4)]), 3.0);
    assert_eq!(rounded(three_found[&8]), -5.0);
    assert_eq!(rounded(three_found[&(n + 8)]), 5.0);

    // Swapping markers (equivalently swapping sizes) between the two `m4`
    // classes is refused because exact size validation still runs when
    // multiple subgroups share `(capm, m4)`.
    let swapped_three = build_three_shapes("cap_m4_alt_mk", "cap_mk");
    let swapped_three_tree = drawn(&three_pkg, &swapped_three);
    let words = reported(inlets_of(&swapped_three_tree, &three_pkg, &pdk, false));
    assert!(
        words.contains("(5000 x 5000 nm)")
            && words.contains("matches none of the module's capacitors on them (C1, C2, C3)"),
        "{words}"
    );
    let words = reported(entering(
        &swapped_three_tree,
        &three_pkg,
        &pdk,
        &three_currents,
    ));
    assert!(
        words.contains("(5000 x 5000 nm)")
            && words.contains("matches none of the module's capacitors on them (C1, C2, C3)"),
        "{words}"
    );

    // Same-size parallel classes (`cap_mim_2f0fF` + `cap_mim_m4_alt` + `cap_mim_m3`,
    // all 5000 x 5000) disambiguate cleanly by marker signature and isolate currents.
    let same_size_three_pkg = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C2", "cap_mim_m4_alt", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C3", "cap_mim_m3", ("a", "b"), (5000, 5000), 1),
    ]);
    let same_size_shapes = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("m4", rect(10000, 0, 17000, 7000), "b"),
        ("capm", rect(11000, 1000, 16000, 6000), "a"),
        ("cap_m4_alt_mk", rect(11000, 1000, 16000, 6000), ""),
        ("m3", rect(20000, 0, 27000, 7000), "b"),
        ("capm", rect(21000, 1000, 26000, 6000), "a"),
        ("cap_m3_mk", rect(21000, 1000, 26000, 6000), ""),
    ];
    let same_size_tree = drawn(&same_size_three_pkg, &same_size_shapes);
    let same_size_found =
        steady(&entering(&same_size_tree, &same_size_three_pkg, &pdk, &three_currents).unwrap());
    assert_eq!(rounded(same_size_found[&1]), -1.0);
    assert_eq!(rounded(same_size_found[&4]), -3.0);
    assert_eq!(rounded(same_size_found[&7]), -5.0);

    // Two-class same-bottom-layer PDK (`capm/m4` only, no `m3` class): wrong
    // class marker on sole `C1` is refused, unmarked/conflicting markers report
    // `for its capacitor class`, and identical markers on same-size parallel
    // classes refuse as `can't be told apart`.
    let mut same_bottom_pdk = gf180();
    same_bottom_pdk
        .layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_m4_alt".to_string(),
            plate: "capm".to_string(),
            bottom: "m4".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_m4_alt_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    let words = reported(inlets_of(&wrong_tree, &sole_pkg, &same_bottom_pdk, false));
    assert!(
        words.contains("matches none of the module's capacitors on them (C1)"),
        "{words}"
    );
    let words = reported(inlets_of(
        &unmarked_tree,
        &sole_pkg,
        &same_bottom_pdk,
        false,
    ));
    assert!(
        words.contains(
            "under no distinguishing marker (cap_m4_alt_mk, cap_mk) for its capacitor class"
        ),
        "{words}"
    );
    let words = reported(inlets_of(
        &conflicting_tree,
        &sole_pkg,
        &same_bottom_pdk,
        false,
    ));
    assert!(
        words.contains("under conflicting markers (cap_m4_alt_mk, cap_mk) for its capacitor class"),
        "{words}"
    );

    let mut identical_mk_pdk = gf180();
    identical_mk_pdk
        .layout
        .get_or_insert_default()
        .capacitors
        .push(CapacitorLayout {
            cell: "cap_mim_m4_same".to_string(),
            plate: "capm".to_string(),
            bottom: "m4".to_string(),
            plate_cut: "capm_via".to_string(),
            markers: vec![Marker {
                layer: "cap_mk".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    let same_mk_pkg = bare(vec![
        sized_capacitor("C1", "cap_mim_2f0fF", ("a", "b"), (5000, 5000), 1),
        sized_capacitor("C2", "cap_mim_m4_same", ("a", "b"), (5000, 5000), 1),
    ]);
    let same_mk_shapes = [
        ("m4", rect(0, 0, 7000, 7000), "b"),
        ("capm", rect(1000, 1000, 6000, 6000), "a"),
        ("cap_mk", rect(1000, 1000, 6000, 6000), ""),
        ("m4", rect(10000, 0, 17000, 7000), "b"),
        ("capm", rect(11000, 1000, 16000, 6000), "a"),
        ("cap_mk", rect(11000, 1000, 16000, 6000), ""),
    ];
    let words = reported(inlets_of(
        &drawn(&same_mk_pkg, &same_mk_shapes),
        &same_mk_pkg,
        &identical_mk_pdk,
        false,
    ));
    assert!(
        words.contains("can't be told apart among cap_mim_2f0fF, cap_mim_m4_same"),
        "{words}"
    );
}

/// On a finished narrow 220 nm flared cell (`flared_nfet_gf180mcuD`), EM
/// merges touching/overlapping flared diffusion rectangles (`base` + `pad`,
/// plus abutted `tap` on the butted row) into one connected region per island,
/// and routes current from both narrow necks into that single region.
#[test]
fn flared_diffusion_rectangles_merge_into_one_connected_em_region() {
    let f = fixture("flared_nfet");
    let flat = Flat::of(&f.tree, &f.package).expect("flat cell");
    let shapes = &flat.shapes;
    let grouped = regions(shapes);

    // Both ordinary shared drain `d1` and butted shared drain `d2` consist of
    // 2 overlapping flared `diff` rectangles (`base` + `pad`) merged into 1
    // connected EM region.
    for (net, expected_pad_h) in [("d1", 360), ("d2", 420)] {
        let indices: Vec<usize> = shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| &*s.layer == "diff" && &*s.net == net)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(indices.len(), 2, "{net}: expected [base, pad] diff rects");
        let mut heights: Vec<i64> = indices.iter().map(|&i| shapes[i].rect.height()).collect();
        heights.sort_unstable();
        assert_eq!(heights, [220, expected_pad_h], "{net}");
        let region_ids: HashSet<usize> = indices.iter().map(|&i| grouped[&i]).collect();
        assert_eq!(
            region_ids.len(),
            1,
            "{net}: overlapping flared diff rects must merge into 1 region: {region_ids:?}"
        );
    }

    // Both fingers of M1 enter the single merged `d1` region (half each), and
    // both fingers of M2 enter the single merged `d2` region (half each).
    let found = inlets(&f.tree, &f.package, &f.pdk, &flat, false).expect("inlets");
    for (dev, net) in [("M1", "d1"), ("M2", "d2")] {
        let dev_d: Vec<_> = found
            .inlets
            .iter()
            .filter(|i| i.device == dev && i.terminal == "d")
            .collect();
        assert_eq!(dev_d.len(), 2, "{dev}: expected 2 finger drain inlets");
        let inlet_regions: HashSet<i64> = dev_d.iter().map(|i| i.region).collect();
        assert_eq!(
            inlet_regions.len(),
            1,
            "{dev} ({net}): both necks must feed 1 merged flared region: {inlet_regions:?}"
        );
    }
    // On the butted row `M2`, each outer flared `vss` diffusion island (`base` +
    // `pad`) merges with its abutted `tap` into one connected `vss` region.
    let vss_butted_taps: Vec<usize> = shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| &*s.layer == "tap" && &*s.net == "vss" && s.rect.height() == 420)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        vss_butted_taps.len(),
        2,
        "expected 2 outer butted 420 nm taps"
    );
    for tap_idx in vss_butted_taps {
        let tap_region = grouped[&tap_idx];
        let merged_diffs = shapes
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                &*s.layer == "diff" && &*s.net == "vss" && grouped.get(i) == Some(&tap_region)
            })
            .count();
        assert_eq!(
            merged_diffs, 2,
            "outer butted tap must merge with both base and flared pad diff rects"
        );
    }
}
