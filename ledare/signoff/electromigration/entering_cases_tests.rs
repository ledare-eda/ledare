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
    Cell as CellMessage, Geometry, Library, Placement, Shape as ShapeMessage, cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{
    Device, Module, Mosfet, Netlist, Package, PdkResistor, device, module,
};
use em_network::entering::{Face, Inlets};
use em_network::measuring::Entering;
use em_network::{MESH_ASPECT, MESH_SIZE, Raised as Built, Shape, networks, regions};
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use signoff_electromigration::{
    Flat, Measured, cell_of, entering_of, inlets, inlets_holding, inlets_holding_with_modules,
    rules,
};
use signoff_readings::{At, Failure};
use tech::Tech;

/// The package whose fixtures these are.
const FIXTURES: &str = "ledare/signoff/electromigration";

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
    let mut channels: Vec<Rect> = (tree_fingers::of_tree(&f.tree, &f.package).expect("fingers"))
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
