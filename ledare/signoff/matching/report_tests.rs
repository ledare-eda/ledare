// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The report's own reckoning held to matching.py's, on values made up for
//! it; the report as a whole is held to the Python's by every block's
//! report and by matching_test.py's fixtures, run through the program.

use buffa::Message;
use cell_rust_proto::ledare::{Cell as CellMessage, Rect as CellRect, cell as cell_body};

use super::*;

#[path = "report_hierarchy_tests.rs"]
mod hierarchy;

/// The presets' intents by their numbers (intents.py's `MINIMAL`,
/// `MODERATE` and `PRECISE`).
const MINIMAL: &[i32] = &[1, 2, 3, 16, 18];
const MODERATE: &[i32] = &[1, 2, 3, 16, 18, 4, 5, 6, 7, 8, 14, 15, 17];
const PRECISE: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
];

#[test]
fn a_group_is_graded_as_intents_py_grades_it() {
    assert_eq!(grade(&[]), "custom");
    assert_eq!(grade(MINIMAL), "minimal");
    assert_eq!(grade(MODERATE), "moderate");
    assert_eq!(grade(PRECISE), "precise");
    // Minimal less the same well, and less two of its intents, named in
    // the intents' order.
    assert_eq!(grade(&[1, 2, 3, 18]), "minimal without same well");
    assert_eq!(
        grade(&[1, 3, 18]),
        "minimal without gate direction and same well"
    );
    // A preset with an intent of a higher one is custom.
    assert_eq!(grade(&[1, 2, 3, 16, 18, 9]), "custom");
    // Of two presets equally near, the smaller, which doesn't hold it.
    let between: Vec<i32> = MINIMAL.iter().copied().chain([4, 5, 6, 7]).collect();
    assert_eq!(grade(&between), "custom");
    let nearer: Vec<i32> = MINIMAL.iter().copied().chain([4, 5, 6, 7, 8]).collect();
    assert_eq!(
        grade(&nearer),
        "moderate without no MIM above, non-minimum size and equal wiring"
    );
    // An intent that circuit.proto doesn't number makes it custom.
    assert_eq!(grade(&[1, 99]), "custom");
}

#[test]
fn a_traceback_s_last_line_names_its_class_alone_of_no_words() {
    assert_eq!(line("ValueError", "no"), "ValueError: no");
    assert_eq!(line("AssertionError", ""), "AssertionError");
    assert_eq!(
        measuring(Measuring::Sizes("nfet".to_string(), 1)),
        Fault::Raised("KeyError: ('nfet', 1)".to_string())
    );
    assert_eq!(
        measuring(Measuring::PassiveSizes("resistor", "rp".to_string())),
        Fault::Raised("KeyError: ('resistor', 'rp')".to_string())
    );
    assert_eq!(
        measuring(Measuring::Rule("end_dummies".to_string())),
        Fault::Raised("KeyError: 'end_dummies'".to_string())
    );
}

fn parts(of: &[(&str, Part)]) -> Parts {
    of.iter().map(|(n, p)| (n.to_string(), *p)).collect()
}

#[test]
fn a_parent_adds_to_a_shortfall_past_rounding_alone() {
    let alone = parts(&[("value", Part::Float(2.0))]);
    assert!(!adds(&parts(&[("value", Part::Float(2.0 + 1e-9))]), &alone));
    assert!(adds(&parts(&[("value", Part::Float(2.0 + 1e-8))]), &alone));
    // A quantity that the cell by itself hasn't is held against nought.
    assert!(adds(&parts(&[("m1", Part::Float(1e-8))]), &alone));
    assert!(!adds(&parts(&[("m1", Part::Float(1e-10))]), &alone));
    // An int compared exactly with the float bound.
    let big = 1i64 << 60;
    let alone = parts(&[("value", Part::Int(big))]);
    assert!(!adds(&parts(&[("value", Part::Int(big))]), &alone));
    assert!(adds(
        &parts(&[("value", Part::Int(big + (1 << 32)))]),
        &alone
    ));
    // NaN is never larger.
    assert!(!adds(
        &parts(&[("value", Part::Float(f64::NAN))]),
        &parts(&[])
    ));
}

#[test]
fn an_int_is_above_a_float_exactly() {
    assert!(Number::Int(3).above(2.5));
    assert!(!Number::Int(2).above(2.0));
    assert!(Number::Int(-2).above(-2.5));
    assert!(!Number::Int(i64::MAX).above(f64::INFINITY));
    assert!(Number::Int(i64::MIN).above(f64::NEG_INFINITY));
    assert!(!Number::Int(i64::MAX).above(1e300));
    assert!(!Number::Int(0).above(f64::NAN));
    // 2^53 + 1, which no float holds, is above 2^53.
    assert!(Number::Int((1 << 53) + 1).above(9_007_199_254_740_992.0));
}

#[test]
fn a_cell_is_fingerprinted_as_python_wrote_it_again() {
    use cell_rust_proto::ledare::{Geometry, Shape};
    let clean = CellMessage {
        name: "c".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                rect: buffa::MessageField::some(CellRect {
                    x0: 0,
                    y0: 0,
                    x1: 10,
                    y1: 10,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let written = clean.encode_to_vec();
    // Field 100, a varint, which cell.proto doesn't name, on the cell.
    let mut unknown = written.clone();
    unknown.extend([0xa0, 0x06, 0x01]);
    let read: CellMessage = buffa::DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&unknown)
        .unwrap();
    assert_ne!(read.encode_to_vec(), written);
    assert_eq!(rebuilt(&read), written);
}

/// The path of the runfile whose rlocationpath the environment's `var`
/// holds (the test's `env`).
fn runfile(var: &str) -> std::path::PathBuf {
    let files = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(var).unwrap_or_else(|_| panic!("{var} rlocationpath"));
    files
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// gf180mcuD's descriptor, loaded from the test's runfiles for differential
/// tests covering passives and same wiring.
fn gf180_pdk() -> Pdk {
    let bytes = std::fs::read(runfile("GF180MCUD")).expect("descriptor bytes");
    Pdk::decode_from_slice(&bytes).expect("valid descriptor")
}

/// Independent pre-4b copy of `cell_tree::Nets`: rebuilds `modules` from
/// `package` and walks `tree` from `at` with a full-tree `netlists` table,
/// never calling `cell_tree::Nets::new` or `Nets::with_modules`.
struct RefNets {
    paths: HashMap<String, HashMap<String, String>>,
}

impl RefNets {
    fn new(tree: &Tree, at: usize, package: &Package) -> RefNets {
        let mut modules: HashMap<&str, &Module> = HashMap::new();
        for module in &package.modules {
            modules.insert(module.name.as_str(), module);
        }
        type NetlistMap<'p> = HashMap<&'p str, &'p circuit_rust_proto::ledare::Instance>;
        fn visits<'p>(
            tree: &Tree,
            modules: &HashMap<&str, &'p Module>,
            netlists: &mut [Option<Option<NetlistMap<'p>>>],
            cell: usize,
        ) -> bool {
            if tree.cells()[cell].instances.is_empty() {
                return false;
            }
            let entry = &mut netlists[cell];
            if entry.is_none() {
                let found = modules.get(tree.name(cell)).and_then(|m| match &m.body {
                    Some(module::Body::Netlist(netlist)) => Some(
                        netlist
                            .instances
                            .iter()
                            .map(|i| (i.name.as_str(), i))
                            .collect(),
                    ),
                    _ => None,
                });
                *entry = Some(found);
            }
            entry.as_ref().is_some_and(Option::is_some)
        }
        let mut netlists: Vec<Option<Option<NetlistMap<'_>>>> =
            (0..tree.cells().len()).map(|_| None).collect();
        let mut paths: HashMap<String, HashMap<String, String>> = HashMap::new();
        paths.insert(String::new(), HashMap::new());
        let mut stack: Vec<(String, usize, HashMap<String, String>)> = Vec::new();
        if visits(tree, &modules, &mut netlists, at) {
            stack.push((String::new(), at, HashMap::new()));
        }
        while let Some((path, cell, parent_ports)) = stack.pop() {
            let mut children = Vec::new();
            for instance in &tree.cells()[cell].instances {
                let mut ports: HashMap<String, String> = HashMap::new();
                let placed = netlists[cell]
                    .as_ref()
                    .and_then(Option::as_ref)
                    .and_then(|netlist| netlist.get(instance.name.as_str()));
                if let Some(placed) = placed {
                    for connection in &placed.connections {
                        let resolved = if connection.net.is_empty() {
                            String::new()
                        } else if let Some(mapped) = parent_ports.get(&connection.net) {
                            mapped.clone()
                        } else if path.is_empty() {
                            connection.net.clone()
                        } else {
                            format!("{path}/{}", connection.net)
                        };
                        ports.insert(connection.port.clone(), resolved);
                    }
                }
                let child_path = if path.is_empty() {
                    instance.name.clone()
                } else {
                    format!("{path}/{}", instance.name)
                };
                paths.insert(child_path.clone(), ports.clone());
                if visits(tree, &modules, &mut netlists, instance.cell) {
                    children.push((child_path, instance.cell, ports));
                }
            }
            for child in children.into_iter().rev() {
                stack.push(child);
            }
        }
        RefNets { paths }
    }
}

impl RefNets {
    fn net(&self, path: &str, net: &str) -> String {
        if net.is_empty() {
            return String::new();
        }
        if let Some(ports) = self.paths.get(path)
            && let Some(mapped) = ports.get(net)
        {
            return mapped.clone();
        }
        if path.is_empty() {
            net.to_string()
        } else {
            format!("{path}/{net}")
        }
    }
}

/// An empty `Nets` used only to fill the unused `Flat.nets` slot inside
/// `matching_cell::Pending` (which reads only `flat.shapes` and `flat.pins`).
fn dummy_empty_nets() -> Nets {
    use cell_rust_proto::ledare::Library;
    let lib = Library {
        cells: vec![CellMessage {
            name: "_empty".to_string(),
            body: Some(cell_body::Body::Geometry(Box::default())),
            ..Default::default()
        }],
        top: "_empty".to_string(),
        ..Default::default()
    };
    let empty_tree = Tree::read(lib.encode_to_vec()).expect("empty tree");
    Nets::new(&empty_tree, 0, &Package::default())
}

/// Independent pre-4b copy of `signoff_electromigration::Flat::of`: checks
/// external cells, builds `RefNets` for the top and every top instance, and
/// flattens shapes, paths, held nets and top pins without calling
/// `Flat::of`, `Flat::of_with_modules` or `cell_tree::Nets`.
fn reference_flat_of(
    tree: &Tree,
    package: &Package,
) -> Result<(signoff_electromigration::Flat, RefNets), CellFailure> {
    let external: Vec<String> = (tree.walk(0, ""))
        .filter(|(_, at)| tree.external(*at).is_some())
        .map(|(path, at)| {
            if path.is_empty() {
                tree.name(at).to_string()
            } else {
                format!("{path} ({})", tree.name(at))
            }
        })
        .collect();
    if !external.is_empty() {
        return Err(CellFailure::Electromigration(format!(
            "{} has cells drawn elsewhere, whose shapes the check doesn't know: {}",
            tree.name(0),
            external.join(", ")
        )));
    }
    let nets = RefNets::new(tree, 0, package);
    let mut inner: HashMap<&str, RefNets> = HashMap::new();
    for instance in &tree.cells()[0].instances {
        inner.insert(&instance.name, RefNets::new(tree, instance.cell, package));
    }
    let mut names: HashSet<em_network::Name> = HashSet::new();
    let mut name = |of: &str| -> em_network::Name {
        if let Some(found) = names.get(of) {
            return found.clone();
        }
        let made: em_network::Name = of.into();
        names.insert(made.clone());
        made
    };
    let (mut shapes, mut paths, mut local_nets, mut held) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for flat in tree.flat(0) {
        let flat = flat.map_err(|_| {
            CellFailure::Raised(signoff_readings::Raised::new(
                signoff_readings::Class::OverflowError,
                "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
            ))
        })?;
        let message = flat.message(tree);
        let path: &str = &flat.path;
        shapes.push(em_network::Shape {
            layer: name(&message.layer),
            rect: flat.rect,
            net: name(&nets.net(path, &message.net)),
        });
        paths.push(path.to_string());
        local_nets.push(name(&message.net));
        held.push(if path.is_empty() {
            (String::new(), String::new())
        } else {
            let (instance, below) = path.split_once('/').unwrap_or((path, ""));
            let net = inner
                .get(instance)
                .ok_or_else(|| CellFailure::Raised(signoff_readings::Raised::key(instance)))?
                .net(below, &message.net);
            (instance.to_string(), net)
        });
    }
    let mut placements: HashMap<String, geometry::Transform> = HashMap::new();
    for placed in tree.placed(0, "") {
        let (path, _, transform) = placed.map_err(|_| {
            CellFailure::Raised(signoff_readings::Raised::new(
                signoff_readings::Class::OverflowError,
                "a coordinate past the 64 bits that a Rect or a Transform holds".to_string(),
            ))
        })?;
        placements.insert(path.to_string(), transform);
    }
    let identity = geometry::Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut quarter_cells: HashSet<String> = HashSet::new();
    let mut turned_plates: HashSet<(String, geometry::Rect)> = HashSet::new();
    for (path, at) in tree.walk(0, "") {
        let placement = placements.get(&*path).copied().unwrap_or(identity);
        if placement.rotation % 180 != 0 {
            quarter_cells.insert(path.to_string());
        }
        for turned in &tree.geometry(at).turned {
            for plate in &turned.plates {
                let rect = placement
                    .checked_rect(&cell_tree::rect(Some(plate)))
                    .ok_or_else(|| {
                        CellFailure::Raised(signoff_readings::Raised::new(
                            signoff_readings::Class::OverflowError,
                            "a coordinate past the 64 bits that a Rect or a Transform holds"
                                .to_string(),
                        ))
                    })?;
                turned_plates.insert((path.to_string(), rect));
            }
        }
    }
    let pins = (tree.geometry(0).pins.iter())
        .map(|pin| em_network::Pin {
            net: name(&pin.net),
            layer: name(&pin.layer),
            rect: cell_tree::rect(pin.rect.as_option()),
        })
        .collect();
    Ok((
        signoff_electromigration::Flat {
            shapes,
            paths,
            local_nets,
            quarter_cells,
            turned_plates,
            held,
            pins,
            nets: dummy_empty_nets(),
        },
        nets,
    ))
}

/// Independent pre-4b copy of `em_network::entering::inlets_of`: builds
/// `modules` directly from `read.package.modules` and computes all MOSFET,
/// resistor, capacitor and diode inlets without calling `entering::inlets_of`
/// or `entering::inlets_of_with_modules`.
fn reference_inlets_of(
    read: &em_network::entering::Read<'_>,
    poly: bool,
    held_heads: bool,
) -> Result<em_network::entering::Inlets, em_network::entering::Refused> {
    use buffa::Enumeration;
    use em_network::entering::{Face, Finger, Inlet, Inlets, Refused};
    use em_network::{Amount, Raised};
    use geometry::Rect;
    use pdk_rust_proto::ledare::diode_class::Junction;
    use std::collections::BTreeMap;

    struct Ordered<K, V> {
        keys: Vec<K>,
        values: HashMap<K, V>,
    }
    impl<K: std::hash::Hash + Eq + Clone, V> Ordered<K, V> {
        fn new() -> Self {
            Ordered {
                keys: Vec::new(),
                values: HashMap::new(),
            }
        }
        fn insert(&mut self, key: K, value: V) {
            if self.values.insert(key.clone(), value).is_none() {
                self.keys.push(key);
            }
        }
        fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
            self.keys.iter().map(|k| (k, &self.values[k]))
        }
    }

    let kind_of = |d: &Device| -> Option<&'static str> {
        Some(match d.kind.as_ref()? {
            device::Kind::Mosfet(_) => "mosfet",
            device::Kind::PdkResistor(_) => "pdk_resistor",
            device::Kind::PdkCapacitor(_) => "pdk_capacitor",
            device::Kind::PdkDiode(_) => "pdk_diode",
            device::Kind::IdealResistor(_) => "ideal_resistor",
            device::Kind::IdealCapacitor(_) => "ideal_capacitor",
            device::Kind::IdealInductor(_) => "ideal_inductor",
            device::Kind::VoltageSource(_) => "voltage_source",
            device::Kind::CurrentSource(_) => "current_source",
            device::Kind::Vcvs(_) => "vcvs",
            device::Kind::Vccs(_) => "vccs",
            device::Kind::Switch(_) => "switch",
        })
    };
    let within = |path: &str| -> String {
        if path.is_empty() {
            String::new()
        } else {
            format!(" in {path}")
        }
    };
    let distance = |a: &Rect, b: &Rect| -> f64 {
        if let Some(found) = a.distance(b) {
            return found;
        }
        let gap = |a0: i64, a1: i64, b0: i64, b1: i64| -> u128 {
            (i128::from(b0) - i128::from(a1))
                .max(i128::from(a0) - i128::from(b1))
                .max(0) as u128
        };
        let (dx, dy) = (gap(a.x0, a.x1, b.x0, b.x1), gap(a.y0, a.y1, b.y0, b.y1));
        let (low, carried) = (dx * dx).overflowing_add(dy * dy);
        if !carried {
            (low as f64).sqrt()
        } else {
            let halved = (low >> 1) | (1u128 << 127) | (low & 1);
            (halved as f64 * 2.0).sqrt()
        }
    };
    let nearest_tap =
        |rect: &Rect, taps: &[usize], shapes: &[em_network::Shape]| -> Option<usize> {
            let mut best: Option<(f64, usize)> = None;
            for &k in taps {
                let d = distance(rect, &shapes[k].rect);
                if best.is_none_or(|(bd, bk)| d < bd || (d == bd && k < bk)) {
                    best = Some((d, k));
                }
            }
            best.map(|(_, k)| k)
        };
    let edge = |body: &Rect, head: &Rect| -> Rect {
        if head.x0 == body.x1 || head.x1 == body.x0 {
            let x = if head.x0 == body.x1 {
                head.x0
            } else {
                head.x1 - 1
            };
            return Rect {
                x0: x,
                y0: head.y0.max(body.y0),
                x1: x + 1,
                y1: head.y1.min(body.y1),
            };
        }
        let y = if head.y0 == body.y1 {
            head.y0
        } else {
            head.y1 - 1
        };
        Rect {
            x0: head.x0.max(body.x0),
            y0: y,
            x1: head.x1.min(body.x1),
            y1: y + 1,
        }
    };
    const PAST_127_BITS: &str = "an area past the 127 bits that a part of a current holds";
    let area = |rect: &Rect| -> Result<i128, Raised> {
        i128::try_from(rect.wide_area()).map_err(|_| Raised::Overflow(PAST_127_BITS.to_string()))
    };
    let shapes = read.shapes;
    let paths = read.paths;
    let net_of = |path: &str, net: &str| -> String {
        if net.is_empty() {
            return String::new();
        }
        match read.ends.get(&(path.to_string(), net.to_string())) {
            Some(found) => found.clone(),
            None if path.is_empty() => net.to_string(),
            None => format!("{path}/{net}"),
        }
    };
    let region_of = em_network::regions(shapes);
    let region = |k: usize| -> Result<i64, Raised> {
        region_of
            .get(&k)
            .map(|&r| r as i64)
            .ok_or(Raised::Key(k as i64))
    };
    let mut faces: Vec<Face> = Vec::new();
    let face = |faces: &mut Vec<Face>, plate: usize, rect: Rect| -> i64 {
        let key = (2 * shapes.len() + faces.len()) as i64;
        faces.push(Face {
            key,
            plate,
            layer: "poly".to_string(),
            rect,
        });
        key
    };
    let mut taps: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut poly_indices: Vec<usize> = Vec::new();
    for (k, shape) in shapes.iter().enumerate() {
        if &*shape.layer == "tap" && !shape.net.is_empty() {
            taps.entry(&shape.net).or_default().push(k);
        }
        if &*shape.layer == "poly" && !shape.net.is_empty() {
            poly_indices.push(k);
        }
    }
    let modules: HashMap<&str, &Module> = (read.package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut placed: Ordered<String, &[Device]> = Ordered::new();
    for (path, name) in read.walk {
        if let Some(m) = modules.get(name.as_str()) {
            let devices: &[Device] = match &m.body {
                Some(module::Body::Netlist(netlist)) => &netlist.devices,
                _ => &[],
            };
            placed.insert(path.clone(), devices);
        }
    }
    let mut kinds: Ordered<String, Option<&'static str>> = Ordered::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            kinds.insert(flat_name(path, &d.name), kind_of(d));
        }
    }
    let mut found: Vec<Inlet> = Vec::new();
    let mut entries: Vec<Rect> = Vec::new();
    let every = read.fingers.ok_or(Refused::Fingers)?;
    let finger_name = |f: &Finger| -> String {
        if f.path.is_empty() {
            f.device.clone()
        } else {
            format!("{}/{}", f.path, f.device)
        }
    };
    let mut counted: HashMap<String, i128> = HashMap::new();
    for finger in every {
        if !finger.dummy {
            *counted.entry(finger_name(finger)).or_default() += 1;
        }
    }
    let mut bulks: HashMap<(&str, &str), &str> = HashMap::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                bulks.insert((path.as_str(), d.name.as_str()), m.b.as_str());
            }
        }
    }
    let inlet = |device: &str, terminal: &str, region: i64, part: Amount, parts: Amount| Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        part,
        parts,
    };
    for finger in every {
        if finger.dummy {
            continue;
        }
        let parts = Amount::Int(counted.get(&finger_name(finger)).copied().unwrap_or(0));
        let name = flat_name(&finger.path, &finger.device);
        for (terminal, diffusion) in [
            ("s", finger.source_diffusion),
            ("d", finger.drain_diffusion),
        ] {
            found.push(inlet(
                &name,
                terminal,
                region(diffusion)?,
                Amount::Float(1.0),
                parts,
            ));
            entries.push(finger.channel);
        }
        let Some(&gate) = poly_indices
            .iter()
            .find(|&&k| shapes[k].rect.overlaps(&finger.channel))
        else {
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "{}'s finger at {} has no poly with a net over it, its gate",
                finger_name(finger),
                finger.channel
            ))));
        };
        let entry = if poly {
            face(&mut faces, gate, finger.channel)
        } else {
            region(gate)?
        };
        found.push(inlet(&name, "g", entry, Amount::Float(1.0), parts));
        entries.push(finger.channel);
        let bulk_name = bulks
            .get(&(finger.path.as_str(), finger.device.as_str()))
            .copied()
            .unwrap_or("");
        let bulk = net_of(&finger.path, bulk_name);
        if let Some(tap) = nearest_tap(
            &finger.channel,
            taps.get(bulk.as_str()).map_or(&[][..], Vec::as_slice),
            shapes,
        ) {
            found.push(inlet(&name, "b", region(tap)?, Amount::Float(1.0), parts));
            entries.push(finger.channel);
        }
    }
    let mut passives: Ordered<String, String> = Ordered::new();
    let mut drawn: Vec<String> = Vec::new();
    type Of<'p, T> = Vec<(String, &'p T)>;
    let mut resistors: HashMap<String, Of<'_, circuit_rust_proto::ledare::PdkResistor>> =
        HashMap::new();
    let mut capacitors: HashMap<String, Of<'_, circuit_rust_proto::ledare::PdkCapacitor>> =
        HashMap::new();
    let mut diodes: BTreeMap<String, Of<'_, circuit_rust_proto::ledare::PdkDiode>> =
        BTreeMap::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            let name = flat_name(path, &d.name);
            let net = |n: &str| net_of(path, n);
            match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**r));
                    passives.insert(
                        name,
                        format!("a resistor between {} and {}", net(&r.a), net(&r.b)),
                    );
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**c));
                    passives.insert(
                        name,
                        format!("a capacitor between {} and {}", net(&c.a), net(&c.b)),
                    );
                }
                Some(device::Kind::PdkDiode(diode)) => {
                    diodes
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**diode));
                    passives.insert(
                        name,
                        format!("a diode from {} to {}", net(&diode.a), net(&diode.c)),
                    );
                }
                Some(
                    device::Kind::Mosfet(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => {}
            }
        }
    }
    let rules = read.rules;
    if read.unread.is_some() {
        return Err(Refused::Unread);
    }
    let view: Vec<passive_shapes::Shape<'_>> = shapes
        .iter()
        .map(|s| passive_shapes::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let res_layers: Vec<(&str, &str)> = rules
        .resistors
        .iter()
        .map(|r| (r.body.as_str(), r.head.as_str()))
        .collect();
    let (raw_strips, strip_problems) = passive_shapes::strips(&view, &res_layers);
    if let Some((k, problem)) = strip_problems.first() {
        return Err(Refused::Raised(Raised::Electromigration(format!(
            "the resistor body at {}: {problem}",
            shapes[*k].rect
        ))));
    }
    let found_strip_tuples: Vec<(usize, usize, usize)> = raw_strips
        .iter()
        .map(|s| {
            let (a, b) = (s.start[0], s.end[0]);
            (a.min(b), a.max(b), s.body)
        })
        .collect();
    let holds: HashMap<&str, bool> = read
        .holds
        .iter()
        .map(|(name, holds)| (name.as_str(), *holds))
        .collect();
    let mut held: Vec<i64> = Vec::new();
    type StripsKey = (String, Vec<String>);
    type StripTuple = (usize, usize, usize);
    let mut by_nets: Ordered<StripsKey, Vec<StripTuple>> = Ordered::new();
    for &(first, second, body) in &found_strip_tuples {
        let mut nets: Vec<String> = vec![
            shapes[first].net.to_string(),
            shapes[second].net.to_string(),
        ];
        nets.sort();
        nets.dedup();
        let key = (paths[body].clone(), nets);
        match by_nets.values.get_mut(&key) {
            Some(those) => those.push((first, second, body)),
            None => by_nets.insert(key, vec![(first, second, body)]),
        }
    }
    let mut groups: Vec<_> = by_nets.iter().collect();
    groups.sort_by(|a, b| a.0.cmp(b.0));
    for ((path, nets), found_strips) in groups {
        let path: &str = path;
        let mut names: Vec<(String, &circuit_rust_proto::ledare::PdkResistor)> =
            (resistors.get(path).map_or(&[][..], Vec::as_slice).iter())
                .filter(|(_, r)| {
                    let mut ends = vec![net_of(path, &r.a), net_of(path, &r.b)];
                    ends.sort();
                    ends.dedup();
                    &ends == nets
                })
                .map(|(n, r)| (n.clone(), *r))
                .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        drawn.extend(names.iter().map(|(n, _)| n.clone()));
        let expected: i128 = names.iter().map(|(_, r)| i128::from(r.multiplier)).sum();
        if found_strips.len() as i128 != expected {
            let listed: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).collect();
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the cell has {} resistor strips between {}{}, where the module's resistors on \
                 them ({}) have {expected}",
                found_strips.len(),
                nets.join(" and "),
                within(path),
                if listed.is_empty() {
                    "none".to_string()
                } else {
                    listed.join(", ")
                }
            ))));
        }
        let whole_heads = held_heads
            && !names.is_empty()
            && names
                .iter()
                .all(|(_, r)| holds.get(r.device_class.as_str()).copied().unwrap_or(false));
        let count = Amount::Int(found_strips.len() as i128);
        for &(first, second, body) in found_strips {
            let heads = [first, second];
            let mut entry: HashMap<usize, i64> = HashMap::new();
            for h in heads {
                let key = if poly && &*shapes[h].layer == "poly" {
                    let rect = if whole_heads {
                        shapes[h].rect
                    } else {
                        edge(&shapes[body].rect, &shapes[h].rect)
                    };
                    face(&mut faces, h, rect)
                } else {
                    region(h)?
                };
                entry.insert(h, key);
            }
            if whole_heads {
                held.extend(
                    heads
                        .iter()
                        .filter(|&&h| poly && &*shapes[h].layer == "poly")
                        .map(|h| entry[h]),
                );
            }
            for (name, device) in &names {
                for (terminal, end) in [("a", &device.a), ("b", &device.b)] {
                    let net = net_of(path, end);
                    let Some(&first_head) = heads.iter().find(|&&h| *shapes[h].net == *net) else {
                        continue;
                    };
                    let mut head = first_head;
                    if nets.len() == 1 && terminal == "b" {
                        head = heads[1];
                    }
                    found.push(inlet(
                        name,
                        terminal,
                        entry[&head],
                        Amount::Float(1.0),
                        count,
                    ));
                    entries.push(edge(&shapes[body].rect, &shapes[head].rect));
                }
                let body_net = net_of(path, &device.body);
                if let Some(tap) = nearest_tap(
                    &shapes[body].rect,
                    taps.get(body_net.as_str()).map_or(&[][..], Vec::as_slice),
                    shapes,
                ) {
                    found.push(inlet(name, "body", region(tap)?, Amount::Float(1.0), count));
                    entries.push(shapes[body].rect);
                }
            }
        }
    }
    let cap_layers: Vec<(&str, &str)> = rules
        .capacitors
        .iter()
        .map(|c| (c.plate.as_str(), c.bottom.as_str()))
        .collect();
    let (raw_plates, plate_problems) = passive_shapes::plates(&view, &cap_layers);
    if let Some((k, problem)) = plate_problems.first() {
        let shape = &shapes[*k];
        return Err(Refused::Raised(Raised::Electromigration(format!(
            "the capacitor's top plate of {} at {} is {problem}",
            shape.net, shape.rect
        ))));
    }
    let mut by_plates: BTreeMap<(String, String, String), Vec<(Face, Face)>> = BTreeMap::new();
    for p in &raw_plates {
        let (top_s, bot_s) = (&shapes[p.top], &shapes[p.bottoms[0]]);
        let top = Face {
            key: p.top as i64,
            plate: p.top,
            layer: top_s.layer.to_string(),
            rect: top_s.rect,
        };
        let bottom = Face {
            key: (shapes.len() + p.top) as i64,
            plate: p.bottoms[0],
            layer: bot_s.layer.to_string(),
            rect: top_s.rect,
        };
        let key = (
            paths[top.plate].clone(),
            shapes[top.plate].net.to_string(),
            shapes[bottom.plate].net.to_string(),
        );
        by_plates.entry(key).or_default().push((top, bottom));
    }
    for ((path, a, b), pairs) in &by_plates {
        let path: &str = path;
        let mut named: Vec<(&String, i128)> =
            (capacitors.get(path).map_or(&[][..], Vec::as_slice).iter())
                .filter(|(_, c)| net_of(path, &c.a) == *a && net_of(path, &c.b) == *b)
                .map(|(n, c)| (n, i128::from(c.multiplier)))
                .collect();
        named.sort_by(|x, y| x.0.cmp(y.0));
        let names: Vec<&String> = named.iter().map(|(n, _)| *n).collect();
        drawn.extend(names.iter().map(|n| (*n).clone()));
        let expected: i128 = named.iter().map(|(_, m)| m).sum();
        if pairs.len() as i128 != expected {
            let listed: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the cell has {} capacitor top plates of {a} over bottom plates of {b}{}, \
                 where the module's capacitors on them ({}) have {expected}",
                pairs.len(),
                within(path),
                if listed.is_empty() {
                    "none".to_string()
                } else {
                    listed.join(", ")
                }
            ))));
        }
        let whole = pairs
            .iter()
            .map(|(top, _)| area(&top.rect))
            .try_fold(0i128, |sum, a| {
                sum.checked_add(a?)
                    .ok_or_else(|| Raised::Overflow(PAST_127_BITS.to_string()))
            })?;
        for name in &names {
            for (top, bottom) in pairs {
                let part = Amount::Int(area(&top.rect)?);
                found.push(inlet(name, "a", top.key, part, Amount::Int(whole)));
                found.push(inlet(name, "b", bottom.key, part, Amount::Int(whole)));
                entries.extend([top.rect, top.rect]);
            }
        }
    }
    for (path, placed_diodes) in &diodes {
        let mut by_cell: BTreeMap<&str, &pdk_rust_proto::ledare::DiodeLayout> = BTreeMap::new();
        for d in &rules.diodes {
            by_cell.insert(d.cell.as_str(), d);
        }
        let junctions: HashMap<&str, i32> = read
            .junctions
            .iter()
            .map(|(cell, j)| (cell.as_str(), *j))
            .collect();
        let own: Vec<&em_network::Shape> = shapes
            .iter()
            .enumerate()
            .filter(|(k, s)| s.net.is_empty() && &*paths[*k] == path)
            .map(|(_, s)| s)
            .collect();
        let wells: Vec<Rect> = shapes
            .iter()
            .filter(|s| &*s.layer == "nwell")
            .map(|s| s.rect)
            .collect();
        let mut every_taps: Vec<usize> = taps.values().flatten().copied().collect();
        every_taps.sort_unstable();
        let mut drawings = Vec::new();
        for (k, shape) in shapes.iter().enumerate() {
            if &*shape.layer != "diff" || shape.net.is_empty() || &*paths[k] != path {
                continue;
            }
            let rect = shape.rect;
            for (cell, layout) in &by_cell {
                let markers: Vec<&str> = layout.markers.iter().map(|m| m.layer.as_str()).collect();
                let marked = own
                    .iter()
                    .any(|s| markers.contains(&&*s.layer) && s.rect.overlaps(&rect));
                let implanted = own
                    .iter()
                    .any(|s| *s.layer == *layout.implant && s.rect.contains(&rect));
                if !marked || !implanted {
                    continue;
                }
                let around: Vec<Rect> = wells
                    .iter()
                    .copied()
                    .filter(|w| w.contains(&rect))
                    .collect();
                let in_well = junctions.get(cell).copied() == Some(Junction::P_IN_NWELL.to_i32());
                if in_well != !around.is_empty() {
                    continue;
                }
                let ties: Vec<usize> = if in_well {
                    every_taps
                        .iter()
                        .copied()
                        .filter(|&t| around.iter().any(|w| shapes[t].rect.overlaps(w)))
                        .collect()
                } else {
                    every_taps
                        .iter()
                        .copied()
                        .filter(|&t| !wells.iter().any(|w| shapes[t].rect.overlaps(w)))
                        .collect()
                };
                if let Some(tap) = nearest_tap(&rect, &ties, shapes) {
                    drawings.push((
                        k,
                        tap,
                        (
                            cell.to_string(),
                            shape.net.to_string(),
                            shapes[tap].net.to_string(),
                        ),
                    ));
                }
            }
        }
        for (name, device) in placed_diodes {
            let junction = read
                .junctions
                .iter()
                .find(|(cell, _)| *cell == device.cell)
                .map(|(_, j)| *j);
            let (inner, outer) = if junction == Some(Junction::N_IN_SUBSTRATE.to_i32()) {
                ("c", "a")
            } else {
                ("a", "c")
            };
            let (inner_end, outer_end) = if inner == "a" {
                (&device.a, &device.c)
            } else {
                (&device.c, &device.a)
            };
            let net = net_of(path, inner_end);
            let other = net_of(path, outer_end);
            let mut size = [i128::from(device.width_nm), i128::from(device.length_nm)];
            size.sort();
            let diffusions: Vec<(usize, usize)> = drawings
                .iter()
                .filter(|(k, _, nets)| {
                    let (w, h) = shapes[*k].rect.spans();
                    let mut drawn_size = [w, h];
                    drawn_size.sort();
                    nets.0 == device.cell && nets.1 == net && nets.2 == other && drawn_size == size
                })
                .map(|(k, tap, _)| (*k, *tap))
                .collect();
            if junction.is_none() || diffusions.is_empty() {
                continue;
            }
            drawn.push(name.clone());
            let whole = diffusions
                .iter()
                .map(|(k, _)| area(&shapes[*k].rect))
                .try_fold(0i128, |sum, a| {
                    sum.checked_add(a?)
                        .ok_or_else(|| Raised::Overflow(PAST_127_BITS.to_string()))
                })?;
            for (k, tap) in diffusions {
                let part = area(&shapes[k].rect)?;
                found.push(inlet(
                    name,
                    inner,
                    region(k)?,
                    Amount::Int(part),
                    Amount::Int(whole),
                ));
                entries.push(shapes[k].rect);
                found.push(inlet(
                    name,
                    outer,
                    region(tap)?,
                    Amount::Int(part),
                    Amount::Int(whole),
                ));
                entries.push(shapes[k].rect);
            }
        }
    }
    drawn.sort();
    drawn.dedup();
    held.sort_unstable();
    held.dedup();
    Ok(Inlets {
        inlets: found,
        kinds: kinds.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        passives: passives
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        drawn,
        faces,
        entries,
        held,
    })
}

/// Independent pre-4b finger recognition kept as reference: clones every
/// module of `package` directly and calls `fingers::recognised`, of cells
/// that record no finger, never calling `tree_fingers::of_tree*`, `recognised*`
/// or `modules`.
fn reference_of_tree(
    tree: &Tree,
    package: &Package,
) -> Result<Vec<fingers::Found>, tree_fingers::Refused> {
    let rules = LayoutRules::default();
    let classes = fingers::Classes::of(&rules);
    let mut held = Vec::new();
    let mut last: Option<(std::rc::Rc<str>, std::sync::Arc<str>)> = None;
    for (index, shape) in tree.flat(0).enumerate() {
        let shape = shape.map_err(|_| tree_fingers::Refused::Overflow)?;
        let message = shape.message(tree);
        if !tree_fingers::reads_layer(&message.layer, &classes) {
            continue;
        }
        let path = match &last {
            Some((of, path)) if **of == *shape.path => path.clone(),
            _ => {
                let path: std::sync::Arc<str> = std::sync::Arc::from(&*shape.path);
                last = Some((shape.path.clone(), path.clone()));
                path
            }
        };
        held.push(tree_fingers::FlatShape::of(
            index, path, shape.rect, message,
        ));
    }
    let flat: Vec<fingers::Flat<'_>> = held
        .iter()
        .map(|s| fingers::Flat {
            path: &s.path,
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
            scope: &s.scope,
        })
        .collect();
    let walked: Vec<(std::rc::Rc<str>, usize)> = tree.walk(0, "").collect();
    let walk: Vec<fingers::Placed<'_>> = walked
        .iter()
        .map(|(path, at)| {
            let external = tree.external(*at).is_some();
            fingers::Placed {
                path,
                name: tree.name(*at),
                external,
                dummies: if external {
                    Vec::new()
                } else {
                    tree_fingers::dummies(tree, *at)
                },
                fingers: Vec::new(),
            }
        })
        .collect();
    let all_modules: Vec<(&str, Vec<(String, circuit_rust_proto::ledare::Mosfet)>)> = package
        .modules
        .iter()
        .map(|m| {
            let mosfets = match &m.body {
                Some(module::Body::Netlist(netlist)) => netlist
                    .devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::Mosfet(mosfet)) => {
                            Some((d.name.clone(), (**mosfet).clone()))
                        }
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            (m.name.as_str(), mosfets)
        })
        .collect();
    let found = fingers::recognised(&flat, &walk, &all_modules, &classes);
    let mut found = found.map_err(|problems| {
        tree_fingers::Refused::Fingers(tree_fingers::FingerError {
            cell: tree.name(0).to_string(),
            problems,
        })
    })?;
    for finger in &mut found {
        finger.source_diffusion = held[finger.source_diffusion].index;
        finger.drain_diffusion = held[finger.drain_diffusion].index;
    }
    Ok(found)
}

/// Independent pre-4b passive-unit reading kept as reference: scans
/// `package.modules` anew via `circuit::modules::Modules::of` and runs the
/// pre-4b unit recognition without calling `signoff_cells::passive_units*`
/// or `passive_units::units*`, by the units' nets alone, reading no cell's
/// record of its units.
fn reference_passive_units(
    tree: &Tree,
    package: &Package,
    rules: &LayoutRules,
) -> Result<Vec<passive_units::Unit>, signoff_cells::Failure> {
    use geometry::{Rect, Region};
    use std::collections::BTreeMap;

    let mut paths: Vec<(std::rc::Rc<str>, passive_units::Shape)> = Vec::new();
    let mut wells = Vec::new();
    for shape in tree.flat(0) {
        let shape = shape?;
        let message = shape.message(tree);
        if message.layer == "nwell" {
            wells.push(shape.rect);
        }
        paths.push((
            shape.path.clone(),
            passive_units::Shape {
                layer: message.layer.clone(),
                rect: shape.rect,
                net: message.net.clone(),
            },
        ));
    }
    let mut by_path: HashMap<&str, Vec<passive_units::Shape>> = HashMap::new();
    for (path, shape) in &paths {
        by_path.entry(path).or_default().push(shape.clone());
    }
    let mut placements: HashMap<String, geometry::Transform> = HashMap::new();
    for placed in tree.placed(0, "") {
        let (path, _, transform) = placed?;
        placements.insert(path.to_string(), transform);
    }
    let names: HashSet<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
    let identity = geometry::Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut placed_cells = Vec::new();
    for (path, at) in tree.walk(0, "") {
        if tree.external(at).is_some() {
            continue;
        }
        let placement = placements.get(&*path).copied().unwrap_or(identity);
        let name = tree.name(at);
        let read = names.contains(name);
        let mut turned_plates = Vec::new();
        if read {
            for turned in &tree.geometry(at).turned {
                for plate in &turned.plates {
                    let r = placement
                        .checked_rect(&cell_tree::rect(Some(plate)))
                        .ok_or(signoff_cells::Failure::Overflow)?;
                    turned_plates.push((r, turned.device.clone()));
                }
            }
        }
        placed_cells.push(passive_units::Placed {
            path: path.to_string(),
            name: name.to_owned(),
            quarter: placement.rotation % 180 != 0,
            turned: turned_plates,
            // The reference reads no record of the units (`Geometry.passives`),
            // as the recognition read none before it: every placed cell gives
            // its units' devices by their nets.
            passives: Vec::new(),
            shapes: if read {
                by_path.get(&*path).cloned().unwrap_or_default()
            } else {
                Vec::new()
            },
        });
    }

    // Inline pre-4b `passive_units::units` using `circuit::modules::Modules::of`.
    let modules = circuit::modules::Modules::of(package);
    let wells_region = Region::new(wells);
    let heads: BTreeSet<&str> = rules.resistors.iter().map(|r| r.head.as_str()).collect();
    let cut_layers: BTreeSet<&str> = rules
        .cuts
        .iter()
        .filter(|c| c.below.iter().any(|b| heads.contains(b.as_str())))
        .map(|c| c.name.as_str())
        .collect();
    let mut stack: Vec<&str> = Vec::new();
    for cut in &rules.cuts {
        if !stack.contains(&cut.above.as_str()) {
            stack.push(&cut.above);
        }
    }
    let mut above: HashMap<&str, Vec<String>> = HashMap::new();
    for c in &rules.capacitors {
        let top = rules
            .cuts
            .iter()
            .find(|cut| cut.name == c.plate_cut)
            .map_or("", |cut| cut.above.as_str());
        let over = match stack.iter().position(|layer| *layer == top) {
            Some(at) => stack[at..].iter().map(|s| (*s).to_owned()).collect(),
            None => Vec::new(),
        };
        above.insert(c.plate.as_str(), over);
    }
    let resistor_layers: Vec<(&str, &str)> = rules
        .resistors
        .iter()
        .map(|r| (r.body.as_str(), r.head.as_str()))
        .collect();
    let capacitor_layers: Vec<(&str, &str)> = rules
        .capacitors
        .iter()
        .map(|c| (c.plate.as_str(), c.bottom.as_str()))
        .collect();
    let problem = |where_: &str, said: String| -> String { format!("{where_}{said}") };
    struct RefPassive<'a> {
        a: &'a str,
        b: &'a str,
        size: (i128, i128),
        multiplier: i32,
    }
    fn make_pools<'a>(devs: &BTreeMap<&'a str, RefPassive<'a>>) -> HashMap<&'a str, &'a str> {
        let mut groups: BTreeMap<(&'a str, i128, i128), Vec<&'a str>> = BTreeMap::new();
        for (&n, d) in devs {
            if d.a == d.b {
                groups.entry((d.a, d.size.0, d.size.1)).or_default().push(n);
            }
        }
        groups
            .into_values()
            .filter(|ns| ns.len() > 1)
            .flat_map(|ns| {
                let first = ns[0];
                ns.into_iter().map(move |n| (n, first))
            })
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    fn match_dev<'a>(
        devs: &BTreeMap<&'a str, RefPassive<'a>>,
        pools: &HashMap<&'a str, &'a str>,
        nets: (&str, &str),
        ordered_key: bool,
        size: (i128, i128),
        between: &str,
        kind: &str,
        dummies: bool,
    ) -> Result<&'a str, String> {
        let cands: Vec<&'a str> = devs
            .iter()
            .filter(|(_, d)| {
                if ordered_key {
                    (d.a, d.b) == nets
                } else {
                    let k = if d.a <= d.b { (d.a, d.b) } else { (d.b, d.a) };
                    k == nets
                }
            })
            .map(|(&n, _)| n)
            .collect();
        match cands.len() {
            0 => Err(format!("{between} is no {kind} of the module")),
            1 => Ok(cands[0]),
            _ if !dummies => Err(format!(
                "{between} is {}, which are on the same nets: the units of parallel {kind}s \
                 can't be told apart",
                cands.join(" or ")
            )),
            _ => match cands.iter().copied().find(|&n| devs[n].size == size) {
                Some(sized) => Ok(pools.get(sized).copied().unwrap_or(sized)),
                None => Err(format!(
                    "{between} is {}, none of them of its size",
                    cands.join(" or ")
                )),
            },
        }
    }
    let mut found: Vec<passive_units::Unit> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for at in &placed_cells {
        let where_: String = if at.path.is_empty() {
            at.name.clone()
        } else {
            format!("{} ({})", at.path, at.name)
        };
        let recorded: HashMap<Rect, &str> =
            at.turned.iter().map(|(r, d)| (*r, d.as_str())).collect();
        let Some(module) = modules.get(at.name.as_str()) else {
            problems.push(problem(
                &where_,
                format!(": the circuit has no module {}", at.name),
            ));
            continue;
        };
        let devices = match &module.body {
            Some(module::Body::Netlist(netlist)) => netlist.devices.as_slice(),
            _ => &[],
        };
        let mut resistors: BTreeMap<&str, RefPassive<'_>> = BTreeMap::new();
        let mut capacitors: BTreeMap<&str, RefPassive<'_>> = BTreeMap::new();
        for d in devices {
            match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors.insert(
                        &d.name,
                        RefPassive {
                            a: &r.a,
                            b: &r.b,
                            size: (i128::from(r.width_nm), i128::from(r.length_nm)),
                            multiplier: r.multiplier,
                        },
                    );
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors.insert(
                        &d.name,
                        RefPassive {
                            a: &c.a,
                            b: &c.b,
                            size: (i128::from(c.width_nm), i128::from(c.length_nm)),
                            multiplier: c.multiplier,
                        },
                    );
                }
                Some(
                    device::Kind::Mosfet(_)
                    | device::Kind::PdkDiode(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => {}
            }
        }
        let mut pools = make_pools(&resistors);
        pools.extend(make_pools(&capacitors));
        let shapes = &at.shapes;
        let view: Vec<passive_shapes::Shape<'_>> = shapes
            .iter()
            .map(|s| passive_shapes::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let cut_rects: Vec<(Rect, usize)> = shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| cut_layers.contains(s.layer.as_str()))
            .map(|(k, s)| (s.rect, k))
            .collect();
        let cuts_within = |head_rects: &[Rect]| -> usize {
            let mut hit = BTreeSet::new();
            for h in head_rects {
                for &(c, k) in &cut_rects {
                    if h.contains(&c) {
                        hit.insert(k);
                    }
                }
            }
            hit.len()
        };
        let mut own: Vec<passive_units::Unit> = Vec::new();
        let (strips, wrong) = passive_shapes::strips(&view, &resistor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(": resistor body at {}: {p}", shapes[k].rect),
            ));
        }
        for strip in strips {
            let body = shapes[strip.body].rect;
            let (a, b) = (
                shapes[strip.start[0]].net.as_str(),
                shapes[strip.end[0]].net.as_str(),
            );
            let (width, height) = body.spans();
            let size = match strip.direction {
                passive_shapes::Direction::X => (height, width),
                passive_shapes::Direction::Y => (width, height),
            };
            let key = if a <= b { (a, b) } else { (b, a) };
            let name = match match_dev(
                &resistors,
                &pools,
                key,
                false,
                size,
                &format!(" (between {a} and {b})"),
                "resistor",
                a == b,
            ) {
                Ok(n) => n,
                Err(w) => {
                    problems.push(problem(&where_, format!(": resistor body at {body}{w}")));
                    continue;
                }
            };
            let r = &resistors[name];
            let (first, second) = match strip.direction {
                passive_shapes::Direction::X => ("left", "right"),
                passive_shapes::Direction::Y => ("bottom", "top"),
            };
            let a_side = (r.a != r.b).then_some(if a == r.a { first } else { second });
            let heads_of =
                |end: &[usize]| -> Vec<Rect> { end.iter().map(|&h| shapes[h].rect).collect() };
            let contacts = vec![
                cuts_within(&heads_of(&strip.start)),
                cuts_within(&heads_of(&strip.end)),
            ];
            let (well, region) = wells_region.lying(&body);
            own.push(passive_units::Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: passive_units::Kind::Resistor,
                body,
                direction: Some(strip.direction),
                a_side,
                contacts,
                head: shapes[strip.start[0]].layer.clone(),
                well,
                region,
                over: None,
                dummy: r.a == r.b,
            });
        }
        let (plates, wrong) = passive_shapes::plates(&view, &capacitor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(
                    ": top plate of {} at {} is {p}",
                    shapes[k].net, shapes[k].rect
                ),
            ));
        }
        for plate in plates {
            let (top, bottom) = (&shapes[plate.top], &shapes[plate.bottoms[0]]);
            let across = recorded.contains_key(&top.rect) != at.quarter;
            let (w, h) = top.rect.spans();
            let sized = if across { (h, w) } else { (w, h) };
            let name = match match_dev(
                &capacitors,
                &pools,
                (top.net.as_str(), bottom.net.as_str()),
                true,
                sized,
                &format!(" (from {} to {})", top.net, bottom.net),
                "capacitor",
                top.net == bottom.net,
            ) {
                Ok(n) => n,
                Err(w) => {
                    problems.push(problem(&where_, format!(": top plate at {}{w}", top.rect)));
                    continue;
                }
            };
            let misread = recorded
                .get(&top.rect)
                .filter(|&&named| pools.get(named).copied().unwrap_or(named) != name);
            if let Some(named) = misread {
                problems.push(problem(
                    &where_,
                    format!(
                        ": top plate at {} is {named}'s, as the cell records its turn, but is read \
                         as {name}'s, of another size in its own frame",
                        top.rect
                    ),
                ));
                continue;
            }
            let (well, region) = wells_region.lying(&top.rect);
            let c = &capacitors[name];
            own.push(passive_units::Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: passive_units::Kind::Capacitor,
                body: top.rect,
                direction: None,
                a_side: None,
                contacts: Vec::new(),
                head: String::new(),
                well,
                region,
                over: Some(above.get(top.layer.as_str()).cloned().unwrap_or_default()),
                dummy: c.a == c.b,
            });
        }
        let mut counts: HashMap<&str, i64> = HashMap::new();
        for unit in &own {
            *counts.entry(unit.device.as_str()).or_default() += 1;
        }
        let mut expected: BTreeMap<&str, i64> = BTreeMap::new();
        let mut members_map: HashMap<&str, Vec<&str>> = HashMap::new();
        for (&name, p) in resistors.iter().chain(capacitors.iter()) {
            let first = pools.get(name).copied().unwrap_or(name);
            *expected.entry(first).or_default() += i64::from(p.multiplier);
            members_map.entry(first).or_default().push(name);
        }
        for (name, mult) in expected {
            let count = counts.get(name).copied().unwrap_or(0);
            if count != mult {
                let what = if mult == 1 { "unit" } else { "units" };
                let mut who = members_map[name].clone();
                who.sort_unstable();
                let has = if who.len() > 1 { "have" } else { "has" };
                problems.push(problem(
                    &where_,
                    format!(
                        ": {} {has} {mult} {what} in the schematic but {count} in the cell",
                        who.join(" and ")
                    ),
                ));
            }
        }
        found.extend(own);
    }
    if !problems.is_empty() {
        return Err(signoff_cells::Failure::Units(passive_units::UnitError {
            cell: tree.name(0).to_owned(),
            problems,
        }));
    }
    found.sort_by(|a, b| (&a.path, a.body.y0, a.body.x0).cmp(&(&b.path, b.body.y0, b.body.x0)));
    Ok(found)
}

struct RefRead {
    measured: Option<matching_measures::Measured>,
    nets: RefNets,
    wiring: Option<matching_cell::Pending>,
}

/// Independent pre-4b per-sibling cell reader kept as reference: rebuilds
/// `modules` and runs `reference_of_tree`, `reference_passive_units`,
/// `RefNets::new`, `reference_flat_of` and `reference_inlets_of` fresh on
/// every call — sharing zero 4b-modified code paths with `matching_cell`.
fn reference_per_sibling_read(
    tree: &Tree,
    package: &Package,
    rules: Option<&LayoutRules>,
    wired: Option<&Pdk>,
    contacts: &[String],
    groups: &[Asked],
) -> Result<RefRead, CellFailure> {
    use matching_measures::{Axis, Edge, Finger, Kind, Measured, Shape, Side, Unit};

    let fingers = reference_of_tree(tree, package).map_err(|refused| match refused {
        tree_fingers::Refused::Fingers(error) => {
            CellFailure::Cells(signoff_cells::Failure::Fingers(error))
        }
        tree_fingers::Refused::Overflow => CellFailure::Cells(signoff_cells::Failure::Overflow),
    })?;
    let units = match rules {
        Some(rules) => reference_passive_units(tree, package, rules).map_err(CellFailure::Cells)?,
        None => Vec::new(),
    };
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut schematic: HashSet<(&str, &str)> = HashSet::new();
    let with_fingers: HashSet<&str> = fingers.iter().map(|f| f.module.as_str()).collect();
    for module in with_fingers {
        let Some(module::Body::Netlist(netlist)) =
            modules.get(module).and_then(|m| m.body.as_ref())
        else {
            continue;
        };
        for d in &netlist.devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind
                && m.s == m.d
                && m.g == m.b
            {
                schematic.insert((module, d.name.as_str()));
            }
        }
    }
    let dummies: HashSet<(&str, &str)> = (fingers.iter())
        .filter(|f| f.dummy || schematic.contains(&(f.module.as_str(), f.device.as_str())))
        .map(|f| (f.path.as_str(), f.device.as_str()))
        .collect();
    let nets = RefNets::new(tree, 0, package);

    let mut first_unit: HashMap<(String, &str), &passive_units::Unit> = HashMap::new();
    for u in &units {
        first_unit
            .entry((u.path.clone(), u.device.as_str()))
            .or_insert(u);
    }
    let mut metal: HashSet<&'static str> = HashSet::new();
    for group in groups {
        let skipped: HashSet<&str> = match group.kind.as_str() {
            "mosfet" => HashSet::new(),
            "resistor" => matching_measures::inapplicable_rules(Kind::Resistor)
                .into_iter()
                .collect(),
            "capacitor" => matching_measures::inapplicable_rules(Kind::Capacitor)
                .into_iter()
                .collect(),
            other => {
                return Err(CellFailure::Raised(signoff_readings::Raised::new(
                    signoff_readings::Class::ValueError,
                    format!("no kind {other:?}"),
                )));
            }
        };
        let applying =
            |rule: &str| group.rules.iter().any(|r| r == rule) && !skipped.contains(rule);
        if applying(matching_measures::NO_UNRELATED) {
            metal = matching_measures::METALS.into_iter().collect();
            break;
        }
        if applying(matching_measures::SAME_METAL) {
            let over = (group.members.iter())
                .find_map(|m| first_unit.get(&(group.path.clone(), m.as_str())))
                .and_then(|u| u.over.clone());
            match over {
                None => metal.extend(matching_measures::METALS),
                Some(over) => metal.extend(
                    (matching_measures::METALS.into_iter()).filter(|m| over.iter().any(|o| o == m)),
                ),
            }
        }
        if applying(matching_measures::NO_MIM) {
            metal.insert(matching_measures::MIM);
        }
    }
    let kinds: HashSet<&str> = groups.iter().map(|g| g.kind.as_str()).collect();
    let asked: HashSet<&str> = groups
        .iter()
        .flat_map(|g| g.rules.iter().map(String::as_str))
        .collect();
    let under = asked.contains(matching_measures::NO_UNRELATED);
    let cuts = asked.contains(matching_measures::SAME_CONTACTS);
    let contacts: HashSet<&str> = contacts.iter().map(String::as_str).collect();

    let wiring = match wired {
        None => None,
        Some(pdk) => {
            let (flat, flat_nets) = reference_flat_of(tree, package)?;
            let walk: Vec<(String, String)> = (tree.walk(0, ""))
                .map(|(path, at)| (path.to_string(), tree.name(at).to_string()))
                .collect();
            let mut ends: HashMap<(String, String), String> = HashMap::new();
            for (path, name) in &walk {
                let Some(module) = modules.get(name.as_str()) else {
                    continue;
                };
                let Some(module::Body::Netlist(netlist)) = &module.body else {
                    continue;
                };
                for d in &netlist.devices {
                    let term_nets: Vec<&String> = match &d.kind {
                        Some(device::Kind::Mosfet(m)) => vec![&m.b],
                        Some(device::Kind::PdkResistor(r)) => vec![&r.a, &r.b, &r.body],
                        Some(device::Kind::PdkCapacitor(c)) => vec![&c.a, &c.b],
                        Some(device::Kind::PdkDiode(di)) => vec![&di.a, &di.c],
                        Some(
                            device::Kind::IdealResistor(_)
                            | device::Kind::IdealCapacitor(_)
                            | device::Kind::IdealInductor(_)
                            | device::Kind::VoltageSource(_)
                            | device::Kind::CurrentSource(_)
                            | device::Kind::Vcvs(_)
                            | device::Kind::Vccs(_)
                            | device::Kind::Switch(_),
                        )
                        | None => Vec::new(),
                    };
                    for net in term_nets {
                        ends.insert((path.clone(), net.clone()), flat_nets.net(path, net));
                    }
                }
            }
            let (em_fingers, refused) = match reference_of_tree(tree, package) {
                Ok(found) => (
                    Some(
                        found
                            .into_iter()
                            .map(|f| em_network::entering::Finger {
                                path: f.path,
                                device: f.device,
                                channel: f.channel,
                                source_diffusion: f.source_diffusion,
                                drain_diffusion: f.drain_diffusion,
                                dummy: f.dummy,
                            })
                            .collect::<Vec<_>>(),
                    ),
                    None,
                ),
                Err(r) => (None, Some(r)),
            };
            let holds: Vec<(String, bool)> = (pdk.resistor_classes.iter())
                .map(|c| (c.name.clone(), c.heads_in_model))
                .collect();
            let junctions: Vec<(String, i32)> = (pdk.diode_classes.iter())
                .map(|c| (c.cell.clone(), c.junction.to_i32()))
                .collect();
            let read = em_network::entering::Read {
                shapes: &flat.shapes,
                paths: &flat.paths,
                local_nets: &flat.local_nets,
                quarter_cells: &flat.quarter_cells,
                turned_plates: &flat.turned_plates,
                unread: None,
                walk: &walk,
                package,
                ends: &ends,
                fingers: em_fingers.as_deref(),
                rules: &pdk.layout,
                holds: &holds,
                junctions: &junctions,
            };
            let inlets = reference_inlets_of(&read, true, true).map_err(|r| match r {
                em_network::entering::Refused::Raised(em_network::Raised::Electromigration(w)) => {
                    CellFailure::Electromigration(w)
                }
                em_network::entering::Refused::Raised(other) => {
                    CellFailure::Raised(signoff_readings::Raised::new(
                        signoff_readings::Class::ValueError,
                        format!("{other:?}"),
                    ))
                }
                em_network::entering::Refused::Unread => {
                    CellFailure::Raised(signoff_readings::Raised::new(
                        signoff_readings::Class::ValueError,
                        "a name that isn't text".to_string(),
                    ))
                }
                em_network::entering::Refused::Fingers => match refused {
                    Some(tree_fingers::Refused::Fingers(e)) => {
                        CellFailure::Electromigration(e.to_string())
                    }
                    _ => CellFailure::Cells(signoff_cells::Failure::Overflow),
                },
            })?;
            Some(matching_cell::Pending::new(flat, inlets, pdk.clone()))
        }
    };

    let axis = |d: fingers::Direction| match d {
        fingers::Direction::X => Axis::X,
        fingers::Direction::Y => Axis::Y,
    };
    let shape_axis = |d: passive_shapes::Direction| match d {
        passive_shapes::Direction::X => Axis::X,
        passive_shapes::Direction::Y => Axis::Y,
    };
    let side = |s: fingers::Side| match s {
        fingers::Side::Left => Side::Left,
        fingers::Side::Right => Side::Right,
        fingers::Side::Bottom => Side::Bottom,
        fingers::Side::Top => Side::Top,
    };
    let side_word = |w: &str| match w {
        "left" => Some(Side::Left),
        "right" => Some(Side::Right),
        "bottom" => Some(Side::Bottom),
        "top" => Some(Side::Top),
        _ => None,
    };

    let measured = if kinds.is_empty() {
        None
    } else {
        let others = asked.contains(matching_measures::COMPACTNESS);
        let passives = kinds.contains("resistor") || kinds.contains("capacitor");
        let wells = asked.contains(matching_measures::SAME_WELL_EDGES);
        let crossed_fingers: Vec<Finger> = if kinds.contains("mosfet") || others {
            (fingers.iter())
                .map(|f| Finger {
                    path: f.path.clone(),
                    device: f.device.clone(),
                    channel: f.channel,
                    direction: axis(f.direction),
                    source: f.source.map(side),
                    diffusion: f.diffusion,
                    well: f.well,
                    region: f.region.map(|r| r as i64),
                    wells: if wells {
                        f.wells
                            .iter()
                            .map(|e| Edge {
                                x0: e.x0,
                                y0: e.y0,
                                x1: e.x1,
                                y1: e.y1,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    },
                    dummy: dummies.contains(&(f.path.as_str(), f.device.as_str())),
                })
                .collect()
        } else {
            Vec::new()
        };
        let crossed_units: Vec<Unit> = if passives || others {
            (units.iter())
                .map(|u| Unit {
                    path: u.path.clone(),
                    device: u.device.clone(),
                    kind: match u.kind {
                        passive_units::Kind::Resistor => Kind::Resistor,
                        passive_units::Kind::Capacitor => Kind::Capacitor,
                    },
                    body: u.body,
                    direction: u.direction.map(shape_axis),
                    a_side: u.a_side.and_then(side_word),
                    contacts: u.contacts.iter().map(|&c| c as i64).collect(),
                    well: u.well,
                    region: u.region.map(|r| r as i64),
                    over: u.over.clone(),
                    dummy: u.dummy,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut layers: [Vec<(String, Vec<Shape>)>; 2] = [Vec::new(), Vec::new()];
        let mut at: [HashMap<String, usize>; 2] = [HashMap::new(), HashMap::new()];
        let (mut diffusion, mut cut_rects) = (Vec::new(), Vec::new());
        let mut names: Vec<String> = Vec::new();
        let mut ids: HashMap<String, u32> = HashMap::new();
        let mut id = |name: String| -> u32 {
            if let Some(&found) = ids.get(&name) {
                return found;
            }
            let found = names.len() as u32;
            ids.insert(name.clone(), found);
            names.push(name);
            found
        };
        for shape in tree.flat(0) {
            let shape = shape.map_err(|_| CellFailure::Cells(signoff_cells::Failure::Overflow))?;
            let message = shape.message(tree);
            let layer = message.layer.as_str();
            let mut push = |kind: usize, id: &mut dyn FnMut(String) -> u32| {
                let net = id(nets.net(&shape.path, &message.net));
                let scope = id(drawing(&shape.path, &message.scope));
                let i = match at[kind].get(layer) {
                    Some(&i) => i,
                    None => {
                        at[kind].insert(layer.to_string(), layers[kind].len());
                        layers[kind].push((layer.to_string(), Vec::new()));
                        layers[kind].len() - 1
                    }
                };
                layers[kind][i].1.push(Shape {
                    rect: shape.rect,
                    net,
                    scope,
                });
            };
            if matching_measures::METALS.contains(&layer) {
                if metal.contains(layer) {
                    push(0, &mut id);
                }
            } else if matching_measures::UNDER_METALS.contains(&layer) && !message.net.is_empty() {
                if under {
                    push(1, &mut id);
                }
            } else if contacts.contains(layer) && cuts {
                cut_rects.push(shape.rect);
            }
            if layer == DIFFUSION && !message.net.is_empty() && cuts {
                let net = id(nets.net(&shape.path, &message.net));
                diffusion.push((shape.rect, net));
            }
        }
        let [metal_shapes, under_shapes] = layers;
        Some(Measured::new(
            crossed_fingers,
            crossed_units,
            metal_shapes,
            under_shapes,
            diffusion,
            cut_rects,
            names,
        ))
    };
    Ok(RefRead {
        measured,
        nets,
        wiring,
    })
}

/// Independent pre-4b copy of `groups`: builds `modules` directly from
/// `package.modules` and collects groups without calling `groups` or
/// `groups_with_modules`.
fn reference_groups<'p>(tree: &Tree, package: &'p Package) -> Result<Vec<Group<'p>>, Fault> {
    let modules: HashMap<&str, &'p Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut found = Vec::new();
    let mut stack = vec![(0usize, String::new())];
    while let Some((at, path)) = stack.pop() {
        let Some(&module) = modules.get(tree.name(at)) else {
            continue;
        };
        if tree.external(at).is_some() {
            continue;
        }
        let Some(netlist) = netlist(module) else {
            continue;
        };
        for instance in tree.cells()[at].instances.iter().rev() {
            let child = if path.is_empty() {
                instance.name.clone()
            } else {
                format!("{path}/{}", instance.name)
            };
            stack.push((instance.cell, child));
        }
        for intent in &netlist.intents {
            let Some(intent::Kind::Match(group)) = &intent.kind else {
                continue;
            };
            if group.geometry.is_empty() {
                continue;
            }
            let properties: Vec<i32> = group.geometry.iter().map(|g| g.to_i32()).collect();
            let level = grade(&properties);
            let members = sorted_by_key(&group.members, |m: &String| m.as_str());
            let rules = (properties.iter())
                .map(|&p| rule_of(p).ok_or_else(|| raised("KeyError", &p.to_string())))
                .collect::<Result<Vec<_>, Fault>>()?;
            let named: Vec<&str> = members.iter().map(String::as_str).collect();
            let name = group_name(&path, &named);
            found.push(Group {
                path: path.clone(),
                module,
                members,
                level,
                rules,
                name,
            });
        }
    }
    found.sort_by(|a, b| {
        (!a.path.is_empty(), &a.path, &a.name).cmp(&(!b.path.is_empty(), &b.path, &b.name))
    });
    Ok(found)
}

struct RefCells<'p> {
    pdk: &'p str,
    poly: Option<f64>,
    read: HashMap<String, RefRead>,
}

impl RefCells<'_> {
    fn crossed(&mut self, at: &str) -> Result<&mut matching_measures::wiring::Wiring, Fault> {
        let Some(poly) = self.poly else {
            return Err(Fault::Reported(format!(
                "{}'s sign-off file gives no resistance of poly (signoff.poly_resistance), by \
                 which the same wiring meshes a net's poly",
                self.pdk
            )));
        };
        let read = self.read.get_mut(at).expect("a cell read for its groups");
        let pending = read
            .wiring
            .as_mut()
            .ok_or_else(|| raised("AssertionError", ""))?;
        pending.prepare().map_err(read_fault)?;
        pending.cross(poly).map_err(read_fault)?;
        Ok(pending.wiring().expect("crossed"))
    }
}

fn ref_members(
    module: &Module,
    names: &[String],
    kind: &str,
    nets: &RefNets,
    path: &str,
) -> Result<Members, Fault> {
    let named = |net: &str| nets.net(path, net);
    let mut crossed = Vec::with_capacity(names.len());
    let mut wired: Vec<(String, Terminals)> = Vec::new();
    let mut wired_at: HashMap<String, usize> = HashMap::new();
    let mut wire = |name: &str, terminals: Terminals| match wired_at.get(name) {
        Some(&k) => wired[k].1 = terminals,
        None => {
            wired_at.insert(name.to_string(), wired.len());
            wired.push((name.to_string(), terminals));
        }
    };
    let netlist_devices = netlist(module).map(|n| n.devices.as_slice()).unwrap_or(&[]);
    if kind == "mosfet" {
        let mut devices: HashMap<&str, &circuit_rust_proto::ledare::Mosfet> = HashMap::new();
        for d in netlist_devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                devices.insert(d.name.as_str(), m);
            }
        }
        for name in names {
            let m = devices.get(name.as_str()).ok_or_else(|| key_error(name))?;
            crossed.push(Member {
                name: name.clone(),
                own: [&m.d, &m.g, &m.s, &m.b]
                    .into_iter()
                    .map(|net| named(net))
                    .collect(),
                class: m.device_class.clone(),
                polarity: i64::from(m.polarity.to_i32()),
            });
        }
        for name in names {
            let m = devices[name.as_str()];
            wire(
                name,
                vec![
                    ("d".to_string(), m.d.clone()),
                    ("g".to_string(), m.g.clone()),
                    ("s".to_string(), m.s.clone()),
                ],
            );
        }
    } else {
        let resistor = kind == "resistor";
        let mut devices: HashMap<&str, (String, String, Option<String>, String)> = HashMap::new();
        for d in netlist_devices {
            if !unit_passive(circuit::devices::kind(d)) {
                continue;
            }
            let found = match (&d.kind, resistor) {
                (Some(device::Kind::PdkResistor(r)), true) => (
                    r.a.clone(),
                    r.b.clone(),
                    Some(r.body.clone()),
                    r.device_class.clone(),
                ),
                (
                    None
                    | Some(
                        device::Kind::Mosfet(_)
                        | device::Kind::PdkCapacitor(_)
                        | device::Kind::PdkDiode(_)
                        | device::Kind::IdealResistor(_)
                        | device::Kind::IdealCapacitor(_)
                        | device::Kind::IdealInductor(_)
                        | device::Kind::VoltageSource(_)
                        | device::Kind::CurrentSource(_)
                        | device::Kind::Vcvs(_)
                        | device::Kind::Vccs(_)
                        | device::Kind::Switch(_),
                    ),
                    true,
                ) => (
                    String::new(),
                    String::new(),
                    Some(String::new()),
                    String::new(),
                ),
                (Some(device::Kind::PdkCapacitor(c)), false) => {
                    (c.a.clone(), c.b.clone(), None, c.device_class.clone())
                }
                (
                    None
                    | Some(
                        device::Kind::Mosfet(_)
                        | device::Kind::PdkResistor(_)
                        | device::Kind::PdkDiode(_)
                        | device::Kind::IdealResistor(_)
                        | device::Kind::IdealCapacitor(_)
                        | device::Kind::IdealInductor(_)
                        | device::Kind::VoltageSource(_)
                        | device::Kind::CurrentSource(_)
                        | device::Kind::Vcvs(_)
                        | device::Kind::Vccs(_)
                        | device::Kind::Switch(_),
                    ),
                    false,
                ) => (String::new(), String::new(), None, String::new()),
            };
            devices.insert(d.name.as_str(), found);
        }
        for name in names {
            let (a, b, body, class) = devices.get(name.as_str()).ok_or_else(|| key_error(name))?;
            let mut own = vec![named(a), named(b)];
            if let Some(body) = body {
                own.push(named(body));
            }
            crossed.push(Member {
                name: name.clone(),
                own: own.into_iter().collect(),
                class: class.clone(),
                polarity: 0,
            });
        }
        for name in names {
            let (a, b, _, _) = &devices[name.as_str()];
            wire(
                name,
                vec![("a".to_string(), a.clone()), ("b".to_string(), b.clone())],
            );
        }
    }
    Ok(Members { crossed, wired })
}

fn ref_same_wiring(
    cells: &mut RefCells<'_>,
    at: &str,
    path: &str,
    module: &Module,
    members: &[(String, Terminals)],
    unit: &str,
) -> Result<(MatchingRule, Parts), Fault> {
    let shared = matching_measures::wiring::shared(members)
        .ok_or_else(|| raised("IndexError", "list index out of range"))?;
    let read = cells.read.get(at).expect("a cell read for its groups");
    let named: HashMap<String, String> = (shared.iter())
        .map(|(local, _)| (local.clone(), read.nets.net(path, local)))
        .collect();
    let flat: Vec<(String, String)> = (members.iter())
        .map(|(member, _)| (flat_name(path, member), member.clone()))
        .collect();
    let prefix = flat_name(path, "");
    let ports: Vec<String> = module.ports.iter().map(|p| p.name.clone()).collect();
    let placed = Placed {
        prefix: &prefix,
        ports: &ports,
    };
    let placed = (!path.is_empty()).then_some(&placed);
    let wiring = if shared.is_empty() {
        None
    } else {
        Some(cells.crossed(at)?)
    };
    let (verdict, spreads) = matching_measures::wiring::same_wiring(
        wiring, &flat, members, &shared, &named, placed, unit,
    )
    .map_err(wiring_fault)?;
    let rule = MatchingRule {
        rule: SAME_WIRING.to_string(),
        value: verdict.value.unwrap_or_default(),
        limit: WIRING * 100.0,
        unit: "%".to_string(),
        passed: verdict.passed,
        detail: verdict.detail,
        ..Default::default()
    };
    let spreads = (spreads.into_iter())
        .map(|(net, spread)| (net, Part::Float(spread)))
        .collect();
    Ok((rule, spreads))
}

/// Each rule's result, by rule, as the report kept it before the evidence,
/// and the quantities that each one's verdict depends on: the reference's
/// own, so that it shares no result type with `measured`.
type RefMeasures = (HashMap<String, MatchingRule>, HashMap<String, Parts>);

/// A rule's result as the report kept it before the evidence.
fn rule_message(found: &matching_measures::Rule) -> MatchingRule {
    MatchingRule {
        rule: found.rule.to_string(),
        value: found.value,
        limit: found.limit,
        unit: found.unit.to_string(),
        passed: found.passed,
        detail: found.detail.clone(),
        inapplicable: found.inapplicable.to_string(),
        crossings: (found.crossings.iter())
            .map(|(drawing, percent)| MatchingCrossing {
                drawing: drawing.clone(),
                percent: *percent,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn ref_measure(
    cells: &mut RefCells<'_>,
    at: &str,
    path: &str,
    group: &Group<'_>,
    kind: &str,
    rules: &[&'static str],
    related: &HashSet<String>,
    sizes: Option<&Sizes>,
) -> Result<RefMeasures, Fault> {
    let devices = match kind {
        "resistor" => Devices::Passives(Kind::Resistor),
        "capacitor" => Devices::Passives(Kind::Capacitor),
        _ => Devices::Mosfets,
    };
    let unit = match kind {
        "resistor" => "strip",
        "capacitor" => "plate",
        _ => "finger",
    };
    let read = cells.read.get(at).expect("a cell read for its groups");
    let found_members = ref_members(group.module, &group.members, kind, &read.nets, path)?;
    let measured = read.measured.as_ref().ok_or_else(|| {
        raised(
            "ValueError",
            "the cell crossed nothing to measure: it has no group",
        )
    })?;
    let asked: Vec<String> = rules.iter().map(|r| r.to_string()).collect();
    let sizes = sizes.filter(|_| rules.contains(&NON_MINIMUM));
    let found = matching_measures::measure(
        measured,
        path,
        devices,
        &found_members.crossed,
        &asked,
        related,
        sizes,
    );
    if let Some(failed) = &found.failed
        && failed.before
    {
        return Err(measuring(failed.error.clone()));
    }
    let mut out: HashMap<String, MatchingRule> = HashMap::new();
    let mut parts: HashMap<String, Parts> = HashMap::new();
    for (k, &rule) in rules.iter().enumerate() {
        if rule == SAME_WIRING {
            let (result, spreads) =
                ref_same_wiring(cells, at, path, group.module, &found_members.wired, unit)?;
            out.insert(rule.to_string(), result);
            parts.insert(rule.to_string(), spreads);
        } else if let Some(Outcome::Measured(result, own)) = found.outcomes.get(k) {
            out.insert(rule.to_string(), rule_message(result));
            if let Some(own) = own {
                parts.insert(rule.to_string(), own.clone());
            }
        } else if let Some(failed) = &found.failed {
            return Err(measuring(failed.error.clone()));
        }
        let value = out.get(rule).map(|r| r.value).unwrap_or_default();
        parts
            .entry(rule.to_string())
            .or_insert_with(|| vec![("value".to_string(), Part::Float(value))]);
    }
    Ok((out, parts))
}

/// A rule of a group as a reference measured it: its result, its detail
/// without a label, the cell whose names its detail uses, by its path in
/// the cell measured ("" where measured there), and the quantities that its
/// verdict depends on.
#[derive(Clone, Debug)]
struct RefRule {
    found: MatchingRule,
    namespace: String,
    parts: Parts,
}

/// Each rule of a group, by rule, as a reference measured it; none of an
/// unchecked group.
type RefRules = HashMap<String, RefRule>;

/// The reference's circuit of the block of `top`: `top` and the modules
/// below it, by their netlists' instances and by `cell`'s cells, each name
/// as often as `package` holds it.
fn ref_below(package: &Package, top: &str, cell: &Tree) -> Package {
    let modules: HashMap<&str, &Module> = (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut names: HashSet<String> = HashSet::new();
    let mut stack: Vec<String> = vec![top.to_string()];
    stack.extend((0..cell.cells().len()).map(|at| cell.name(at).to_string()));
    while let Some(name) = stack.pop() {
        if names.contains(&name) {
            continue;
        }
        if let Some(Some(module::Body::Netlist(n))) = modules.get(name.as_str()).map(|m| &m.body) {
            stack.extend(n.instances.iter().map(|i| i.module.clone()));
        }
        names.insert(name);
    }
    Package {
        modules: (package.modules.iter())
            .filter(|m| names.contains(&m.name))
            .cloned()
            .collect(),
        top: top.to_string(),
        ..Default::default()
    }
}

/// The rules that the reference takes of a verified block's own
/// measurement of a group of `kind` (step 4): those of the block's drawing
/// and its wiring, and a passive's rules of a channel, which don't apply.
fn ref_inherited(kind: &str, rule: &str) -> bool {
    matches!(
        rule,
        "unit_devices"
            | "gate_direction"
            | "proximity"
            | "current_direction"
            | "interdigitation"
            | "non_minimum_size"
            | "common_centroid"
            | "equal_second_moments"
            | "equal_wiring"
    ) || (kind != "mosfet" && matches!(rule, "equal_diffusion_lengths" | "same_contact_positions"))
}

/// Whether `path`, a device's or a shape's, is `frame`'s or below it.
fn ref_under(frame: &str, path: &str) -> bool {
    path == frame || path.starts_with(&format!("{frame}/"))
}

/// The reference's frame of a group at `path` below a verified instance,
/// of `Coverage::Flat`: the longest prefix of the path whose every
/// instance's cell, each at its depth, is among `tested`, as each level's
/// report, given the same tested cells, takes its verified children.
fn ref_frame(tree: &Tree, path: &str, tested: &HashSet<String>, prints: &[String]) -> String {
    let mut at = 0;
    let mut frame: Vec<&str> = Vec::new();
    for name in path.split('/') {
        let Some(instance) = tree.cells()[at].instances.iter().find(|i| i.name == name) else {
            break;
        };
        if !tested.contains(&prints[instance.cell]) {
            break;
        }
        frame.push(name);
        at = instance.cell;
    }
    frame.join("/")
}

/// `measured` with the passive units that a group in the frame at `frame`
/// reads for its end dummies, of the seeded parents, which place no block
/// turned, so that the top's axes are every frame's: the frame's own and
/// those whose bodies meet the box of the frame's shapes.
fn ref_boxed(
    tree: &Tree,
    measured: &matching_measures::Measured,
    frame: &str,
) -> matching_measures::Measured {
    let rects: Vec<geometry::Rect> = (tree.flat(0))
        .map(|s| s.expect("in 64 bits"))
        .filter(|s| ref_under(frame, &s.path))
        .map(|s| s.rect)
        .collect();
    let bbox = geometry::Rect::bounding(rects);
    let units = (measured.units.iter())
        .filter(|u| ref_under(frame, &u.path) || bbox.is_some_and(|b| b.meets(&u.body)))
        .cloned()
        .collect();
    matching_measures::Measured::new(
        measured.fingers.clone(),
        units,
        measured.metal.clone(),
        measured.under.clone(),
        measured.diffusion.clone(),
        measured.contacts.clone(),
        measured.names.clone(),
    )
}

/// Independent copy of `measured` with the evidence's semantics, of
/// `Coverage::Flat` (the pre-4b copy from `e4769012e`'s `report.rs`, its
/// child reads replaced): builds its own module maps for
/// `reference_groups`, `untested` and `placed`, runs
/// `reference_per_sibling_read` fresh on the top cell, and measures each
/// verified child's cell by itself again by itself, recursively, before
/// it, comparing a failing rule with that, sharing no orchestration with
/// `measured`. A verified child's group's same wiring and the rules of its
/// drawing are the child's own (`ref_inherited`), their shortfalls the
/// child's, the same wiring's detail labelled by the instance path of the
/// cell that names it, and the cell's wiring is read only for a group that
/// doesn't inherit it (step 3). The rest are measured where the parent
/// places the cell, the seeded parents turning none, so that its axes are
/// the group's frame's, and a passive group's end dummies of its frame's
/// units and those that meet its box (step 4). Its groups' rules beside the
/// report.
fn reference_measured(
    tree: &Tree,
    given: &Given<'_>,
    poly: &dyn Fn() -> Result<Option<f64>, Fault>,
) -> Result<(MatchingReport, Vec<RefRules>), Fault> {
    let package = given.package;
    let mut out = MatchingReport {
        cell: tree.name(0).to_string(),
        pdk: given.pdk.name.clone(),
        ..Default::default()
    };
    let mut measured_rules: Vec<RefRules> = Vec::new();
    let every = reference_groups(tree, package)?;
    let default_layout = LayoutRules::default();
    let layout = given.pdk.layout.as_option().unwrap_or(&default_layout);
    let why: Vec<String> = every.iter().map(|g| unchecked(g, Some(layout))).collect();
    let checked: Vec<usize> = (0..every.len()).filter(|&k| why[k].is_empty()).collect();
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut children: HashMap<&str, usize> = HashMap::new();
    for instance in &tree.cells()[0].instances {
        children.insert(instance.name.as_str(), instance.cell);
    }
    let foreign = given.foreign.as_ref().filter(|f| !f.is_empty());
    let heads: BTreeSet<&str> = (checked.iter())
        .map(|&k| every[k].path.as_str())
        .filter(|path| !path.is_empty())
        .map(|path| path.split('/').next().unwrap_or_default())
        .collect();
    let prints = if foreign.is_some() || (!given.tested.is_empty() && !heads.is_empty()) {
        fingerprints(tree)?
    } else {
        Vec::new()
    };
    if let Some(foreign) = foreign {
        out.untested = untested(tree, &modules, &given.tested, foreign, &prints);
    }
    if let Some(missing) = heads.iter().find(|head| !children.contains_key(*head)) {
        return Err(key_error(missing));
    }
    let own: BTreeSet<&str> = if given.tested.is_empty() {
        BTreeSet::new()
    } else {
        (heads.iter().copied())
            .filter(|head| {
                children
                    .get(head)
                    .is_some_and(|&at| given.tested.contains(&prints[at]))
            })
            .collect()
    };
    let recognised = (!checked.is_empty() && passives(package)).then_some(layout);
    // A group below a verified instance has its same wiring and the rules
    // of its drawing of the instance's cell by itself.
    let verified_group = |group: &Group<'_>| -> bool {
        let head = group.path.split('/').next().unwrap_or_default();
        !group.path.is_empty() && own.contains(head)
    };
    let inherits = |group: &Group<'_>, rule: &str| -> bool {
        verified_group(group) && ref_inherited(&kind_of(group), rule)
    };
    let wiring = checked
        .iter()
        .any(|&k| every[k].rules.contains(&SAME_WIRING) && !inherits(&every[k], SAME_WIRING));
    let poly_ohms = if wiring { poly()? } else { None };
    let wired = wiring.then_some(given.pdk);
    let contacts: Vec<String> = (layout.cuts.iter())
        .filter(|c| c.below.iter().any(|b| b == DIFFUSION))
        .map(|c| c.name.clone())
        .collect();
    let head_of = |group: &Group<'_>| -> (String, String) {
        match group.path.split_once('/') {
            Some((head, rest)) => (head.to_string(), rest.to_string()),
            None => (group.path.clone(), String::new()),
        }
    };
    if !checked.is_empty() {
        sources(tree)?;
    }
    // Each verified child's cell measured by itself, its first instance by
    // name first, with the same tested cells below it.
    let mut alone: HashMap<usize, Vec<RefRules>> = HashMap::new();
    for head in &own {
        let at = children[head];
        if alone.contains_key(&at) {
            continue;
        }
        let cell = subtree(tree, at)?;
        let circuit = ref_below(package, tree.name(at), &cell);
        let by_itself = Given {
            package: &circuit,
            pdk: given.pdk,
            sizes: given.sizes.clone(),
            estimated: given.estimated.clone(),
            tested: given.tested.clone(),
            foreign: None,
            coverage: Coverage::Flat,
        };
        let (report, rules) = reference_measured(&cell, &by_itself, poly)?;
        if !report.error.is_empty() {
            out.error = format!(
                "{head} ({}), whose cell its block's own test checks, can't be measured by \
                 itself: {}",
                tree.name(at),
                report.error
            );
            return Ok((out, measured_rules));
        }
        alone.insert(at, rules);
    }
    let mut cells = RefCells {
        pdk: &given.pdk.name,
        poly: poly_ohms,
        read: HashMap::new(),
    };
    if !checked.is_empty() {
        let groups: Vec<Asked> = (checked.iter())
            .map(|&k| {
                let g = &every[k];
                Asked {
                    path: g.path.clone(),
                    kind: kind_of(g),
                    members: g.members.clone(),
                    rules: (g.rules.iter())
                        .filter(|&&r| !inherits(g, r))
                        .map(|r| r.to_string())
                        .collect(),
                }
            })
            .collect();
        match reference_per_sibling_read(tree, package, recognised, wired, &contacts, &groups)
            .map_err(read_fault)
        {
            Err(Fault::Reported(words)) => {
                out.error = words;
                return Ok((out, measured_rules));
            }
            Err(raised) => return Err(raised),
            Ok(found) => {
                cells.read.insert(String::new(), found);
            }
        }
    }
    let holders: HashMap<String, usize> = (placed(tree, &modules).into_iter())
        .map(|(path, at, _)| (path, at))
        .collect();
    let sizes = given.sizes.as_ref();
    let mut by_path: HashMap<&str, Vec<&Group<'_>>> = HashMap::new();
    for group in &every {
        by_path.entry(group.path.as_str()).or_default().push(group);
    }
    // Each placed group's place among the groups below its instance.
    let mut seen_below: HashMap<String, usize> = HashMap::new();
    for (k, group) in every.iter().enumerate() {
        let (head, _) = head_of(group);
        let place = if group.path.is_empty() {
            0
        } else {
            let count = seen_below.entry(head.clone()).or_default();
            *count += 1;
            *count - 1
        };
        let mut entry = MatchingGroup {
            name: group.name.clone(),
            module: group.module.name.clone(),
            level: group.level.clone(),
            unchecked: why[k].clone(),
            waivers: (waivers(tree, &holders, group).into_iter())
                .map(|(drawing, why)| MatchingWaiver {
                    drawing,
                    why,
                    ..Default::default()
                })
                .collect(),
            members: (group.members.iter())
                .map(|m| match group.path.as_str() {
                    "" => m.clone(),
                    path => format!("{path}/{m}"),
                })
                .collect(),
            ..Default::default()
        };
        if !entry.unchecked.is_empty() {
            out.groups.push(entry);
            measured_rules.push(RefRules::new());
            continue;
        }
        let near = related(group, &by_path[group.path.as_str()]);
        let rules: Vec<&'static str> = (group.rules.iter().copied())
            .filter(|&r| r != NON_MINIMUM || sizes.is_some())
            .collect();
        let kind = kind_of(group);
        let measuring: Vec<&'static str> = (rules.iter().copied())
            .filter(|&r| !inherits(group, r))
            .collect();
        // A verified passive group's end dummies, of its frame's units and
        // those that meet its box, apart.
        let boxed = verified_group(group) && kind != "mosfet";
        let (apart, measuring): (Vec<&'static str>, Vec<&'static str>) =
            (measuring.into_iter()).partition(|&r| boxed && r == "end_dummies");
        let found = ref_measure(
            &mut cells,
            "",
            &group.path,
            group,
            &kind,
            &measuring,
            &near,
            sizes,
        );
        let found = match (found, apart.is_empty()) {
            (Ok((mut results, mut parts)), false) => {
                let frame = ref_frame(tree, &group.path, &given.tested, &prints);
                let read = cells.read.get_mut("").expect("the top read");
                let whole = read.measured.take().expect("crossed");
                read.measured = Some(ref_boxed(tree, &whole, &frame));
                let more = ref_measure(
                    &mut cells,
                    "",
                    &group.path,
                    group,
                    &kind,
                    &apart,
                    &near,
                    sizes,
                );
                cells.read.get_mut("").expect("the top read").measured = Some(whole);
                more.map(|(r, p)| {
                    results.extend(r);
                    parts.extend(p);
                    (results, parts)
                })
            }
            (found, _) => found,
        };
        let (mut results, mut parts) = match found {
            Err(Fault::Reported(words)) => {
                out.groups.push(entry);
                measured_rules.push(RefRules::new());
                out.error = words;
                return Ok((out, measured_rules));
            }
            Err(raised) => return Err(raised),
            Ok(found) => found,
        };
        let mut namespaces: HashMap<&str, String> = HashMap::new();
        if own.contains(head.as_str()) {
            let by_itself = &alone[&children[head.as_str()]][place];
            for rule in &rules {
                let theirs = &by_itself[*rule];
                if inherits(group, rule) {
                    // The child's own, in the child's names.
                    let namespace = match theirs.namespace.as_str() {
                        "" => head.clone(),
                        inner => format!("{head}/{inner}"),
                    };
                    let mut found = theirs.found.clone();
                    found.inner = !found.passed;
                    results.insert(rule.to_string(), found);
                    parts.insert(rule.to_string(), theirs.parts.clone());
                    namespaces.insert(rule, namespace);
                    continue;
                }
                let here = results.get_mut(*rule).expect("measured");
                if here.passed {
                    continue;
                }
                here.inner = !theirs.found.passed && !adds(&parts[*rule], &theirs.parts);
            }
        }
        entry.rules = (rules.iter())
            .map(|r| {
                let mut found = results[*r].clone();
                if let Some(namespace) = namespaces.get(r)
                    && *r == SAME_WIRING
                {
                    found.detail = format!("{} (names of {namespace})", found.detail);
                }
                found
            })
            .collect();
        measured_rules.push(
            (rules.iter())
                .map(|r| {
                    let found = RefRule {
                        found: results[*r].clone(),
                        namespace: namespaces.get(r).cloned().unwrap_or_default(),
                        parts: parts[*r].clone(),
                    };
                    (r.to_string(), found)
                })
                .collect(),
        );
        let passed: Vec<(&str, bool)> = {
            let mut found: Vec<(&str, bool)> = Vec::new();
            for r in &entry.rules {
                match found.iter_mut().find(|(rule, _)| *rule == r.rule) {
                    Some(known) => known.1 = r.passed,
                    None => found.push((&r.rule, r.passed)),
                }
            }
            found
        };
        let unmeasured: &[&str] = if sizes.is_some() { &[] } else { &[NON_MINIMUM] };
        entry.meets = matching_rules::meets(&passed, &group.level, unmeasured);
        out.groups.push(entry);
    }
    let held = (out.groups.iter())
        .filter(|g| g.rules.iter().any(|r| r.rule == NON_MINIMUM))
        .count() as i32;
    for fill in &given.estimated {
        let mut words = fill.clone();
        words.held = held;
        if fill.field == "sizes" {
            for group in &mut out.groups {
                for rule in &mut group.rules {
                    if rule.rule == NON_MINIMUM {
                        rule.estimate = words.estimate.clone();
                    }
                }
            }
        }
        out.estimated.push(words);
    }
    Ok((out, measured_rules))
}

/// The reference's report: `reference_measured`'s, without its rules.
fn reference_report(
    tree: &Tree,
    given: &Given<'_>,
    poly: impl Fn() -> Result<Option<f64>, Fault>,
) -> Result<MatchingReport, String> {
    match reference_measured(tree, given, &poly) {
        Ok((out, _)) => Ok(out),
        Err(Fault::Raised(line)) => Err(line),
        Err(Fault::Reported(words)) => Err(line("ValueError", &words)),
    }
}

fn shape_msg(
    layer: &str,
    net: &str,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> cell_rust_proto::ledare::Shape {
    cell_rust_proto::ledare::Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn mosfet_dev(name: &str, g: &str, s: &str, d: &str, pmos: bool, fingers: i32) -> Device {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "b".to_string(),
            device_class: "core".to_string(),
            polarity: if pmos {
                Polarity::PMOS.into()
            } else {
                Polarity::NMOS.into()
            },
            finger_width_nm: 1000,
            length_nm: 280,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Seeded differential test holding `matching_check::report` (with its
/// shared module map across `matching_cell`, `tree_fingers`,
/// `passive_units`, `Nets`, `Flat` and `inlets_holding`) to the pre-4b
/// per-sibling rebuild across 200 seeded parents with distinct tested
/// siblings, untested siblings, repeated placements, nested subcells,
/// passives, `equal_wiring`, duplicate module names, external cells,
/// missing/non-netlist modules, channel/count/passive/wiring errors, and
/// parent-vs-alone failing rules; the same wiring inherited from a tested
/// sibling, without the parent's network, or measured in the parent of an
/// untested one.
#[test]
fn shared_modules_report_matches_per_sibling_rebuild_on_seeded_parents() {
    use cell_rust_proto::ledare::{ExternalGds, Geometry, Library, Pin as CellPin, Placement};
    use circuit_rust_proto::ledare::{
        Connection, Instance, Intent, MatchGroup, PdkResistor, match_group,
    };

    let pin_msg = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| CellPin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let pdk = gf180_pdk();
    let res_rule = pdk
        .layout
        .resistors
        .first()
        .expect("gf180 resistor")
        .clone();
    let res_class = pdk
        .resistor_classes
        .first()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "ppolyf_u".to_string());
    let contact_cut = pdk
        .layout
        .cuts
        .iter()
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "contact".to_string());

    let mut state = 0xfeed_face_cafe_babe_u64;
    let mut next = || -> usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };

    let (
        mut ok_clean,
        mut reported_errors,
        mut passive_errors,
        mut with_passives,
        mut with_clean_resistor,
        mut with_wiring,
        mut with_wiring_pin,
        mut with_duplicates,
        mut with_nested,
        mut with_inner_shortfall,
        mut placed_members,
    ) = (0usize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    let mut with_given_evidence = 0usize;
    let (mut inherited_wiring, mut measured_wiring) = (0usize, 0usize);
    let mut unread_refusals = 0usize;

    for seed in 0..200usize {
        let n_sibs = 1 + (next() % 5);
        let inject_error = seed % 3 == 1;
        let error_kind = seed % 7;
        let enable_passive = seed % 3 == 0 || (inject_error && error_kind == 4);
        let enable_wiring = seed % 4 == 0;
        // The sibling whose group asks for the same wiring is untested on
        // some seeds, so that the parent measures it.
        let untested_wiring = enable_wiring && seed % 8 == 4;

        let mut cells: Vec<CellMessage> = Vec::new();
        let mut mods: Vec<Module> = Vec::new();
        let mut top_placements: Vec<Placement> = Vec::new();
        let mut top_instances: Vec<Instance> = Vec::new();
        let mut top_shapes: Vec<cell_rust_proto::ledare::Shape> = Vec::new();
        let mut top_pins: Vec<CellPin> = Vec::new();
        let mut top_nets: Vec<String> = Vec::new();
        let mut foreign: HashMap<String, String> = HashMap::new();

        // Unrelated unplaced modules (including an unplaced resistor on some
        // seeds to trigger `passive_units_with_modules` on MOSFET siblings).
        for u in 0..(1 + next() % 3) {
            mods.push(Module {
                name: format!("extra_{u}"),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices: vec![mosfet_dev("MX", "gx", "sx", "dx", false, 1)],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        if enable_passive {
            with_passives += 1;
            mods.push(Module {
                name: "extra_res".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices: vec![Device {
                        name: "R_EXTRA".to_string(),
                        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                            a: "a".to_string(),
                            b: "b".to_string(),
                            body: "b".to_string(),
                            device_class: res_class.clone(),
                            cell: res_rule.cell.clone(),
                            width_nm: 1000,
                            length_nm: 4000,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }

        let mut tested_cell_names: HashSet<String> = HashSet::new();

        for k in 0..n_sibs {
            let cname = format!("sib_{k}");
            let is_tested = (next() % 4 != 0 || k == 0) && !(k == 0 && untested_wiring);
            if is_tested {
                tested_cell_names.insert(cname.clone());
            } else if next() % 2 == 0 {
                foreign.insert(cname.clone(), "other_block".to_string());
            }

            let is_nested = k == 0 && seed % 5 == 0;
            let sibling_err = inject_error && k == n_sibs - 1;
            let is_resistor_sib = enable_passive
                && k == n_sibs - 1
                && (seed % 6 == 0 || (sibling_err && error_kind == 4));
            let pmos = next() % 2 == 1;
            let mismatch_parent = k == 0 && !inject_error && seed % 5 == 2;
            let mut wired_source_port: Option<&str> = None;

            if sibling_err && error_kind == 6 {
                // External GDS cell placed in parent.
                cells.push(CellMessage {
                    name: cname.clone(),
                    body: Some(cell_body::Body::ExternalGds(Box::new(ExternalGds {
                        gds: b"gds".to_vec(),
                        cell: "ext".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                top_placements.push(Placement {
                    name: format!("X{k}"),
                    cell: cname.clone(),
                    x: (k as i64) * 10_000,
                    y: 0,
                    ..Default::default()
                });
                top_instances.push(Instance {
                    name: format!("X{k}"),
                    module: cname,
                    ..Default::default()
                });
                continue;
            }

            if is_resistor_sib {
                // A resistor pair sibling using gf180's resistor layers.
                let mut rshapes = vec![
                    shape_msg(&res_rule.body, "", 0, 0, 1000, 4000),
                    shape_msg(&res_rule.head, "a0", 0, -500, 1000, 0),
                    shape_msg(&res_rule.head, "s", 0, 4000, 1000, 4500),
                    shape_msg(&res_rule.body, "", 2000, 0, 3000, 4000),
                    shape_msg(&res_rule.head, "a1", 2000, -500, 3000, 0),
                    shape_msg(&res_rule.head, "s", 2000, 4000, 3000, 4500),
                ];
                if sibling_err && error_kind == 4 {
                    // Drop the second strip -> passive UnitError.
                    rshapes.truncate(3);
                }
                cells.push(CellMessage {
                    name: cname.clone(),
                    body: Some(cell_body::Body::Geometry(Box::new(Geometry {
                        shapes: rshapes,
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                let rdev = |name: &str, a: &str| Device {
                    name: name.to_string(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        a: a.to_string(),
                        b: "s".to_string(),
                        body: "b".to_string(),
                        device_class: res_class.clone(),
                        cell: res_rule.cell.clone(),
                        width_nm: 1000,
                        length_nm: 4000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                };
                let rmod = Module {
                    name: cname.clone(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["a0".into(), "a1".into(), "s".into(), "b".into()],
                        devices: vec![rdev("R0", "a0"), rdev("R1", "a1")],
                        intents: vec![Intent {
                            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                                members: vec!["R0".into(), "R1".into()],
                                geometry: vec![
                                    match_group::Geometry::UNIT_DEVICES.into(),
                                    match_group::Geometry::PROXIMITY.into(),
                                ],
                                ..Default::default()
                            }))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                };
                mods.push(rmod);
            } else {
                // MOSFET pair sibling (possibly nested inside a wrapper cell).
                let leaf_name = if is_nested {
                    with_nested += 1;
                    format!("inner_{k}")
                } else {
                    cname.clone()
                };
                let g0 = format!("g0_{k}");
                let g1 = format!("g1_{k}");
                // On `mismatch_parent`, make M1 rotated (gate along X) so
                // gate_direction fails in both sibling and parent (inner=true),
                // or add a stray metal in parent to test inner=false.
                let mut shapes = vec![
                    // M0 (gate along Y)
                    shape_msg("diff", "s", 0, 0, 500, 1000),
                    shape_msg("diff", "", 500, 0, 780, 1000),
                    shape_msg("diff", "d0", 780, 0, 1280, 1000),
                    shape_msg(
                        "poly",
                        if sibling_err && error_kind == 1 {
                            "bad_gate"
                        } else {
                            &g0
                        },
                        500,
                        -300,
                        780,
                        1300,
                    ),
                    // M1
                    shape_msg("diff", "s", 2000, 0, 2500, 1000),
                    shape_msg("diff", "", 2500, 0, 2780, 1000),
                    shape_msg("diff", "d1", 2780, 0, 3280, 1000),
                    shape_msg("poly", &g1, 2500, -300, 2780, 1300),
                    shape_msg(
                        if pmos { "pplus" } else { "nplus" },
                        "",
                        -100,
                        -100,
                        3380,
                        1100,
                    ),
                ];
                if pmos {
                    shapes.push(shape_msg("nwell", "", -300, -500, 3580, 1500));
                }
                let mut leaf_pins: Vec<CellPin> = Vec::new();
                if enable_wiring {
                    // Add contacts, m1 straps on shared net `s`, a pin near M0
                    // so `same wiring` measures resistance to `"pin"`, and bulk
                    // tap so the network is complete.
                    shapes.extend([
                        shape_msg(&contact_cut, "s", 140, 390, 360, 610),
                        shape_msg(&contact_cut, "s", 2140, 390, 2360, 610),
                        shape_msg("m1", "s", 0, 200, 2500, 800),
                        shape_msg("tap", "b", 0, -1200, 500, -700),
                        shape_msg(&contact_cut, "b", 140, -1060, 360, -840),
                        shape_msg("m1", "b", 0, -1200, 500, -700),
                    ]);
                    if k == 0 {
                        leaf_pins.push(pin_msg("s", "m1", 0, 200, 200, 800));
                        wired_source_port = Some(if is_nested { "top_s" } else { "s" });
                    }
                }
                if mismatch_parent {
                    // Put an m1 bar on an unrelated net over M0 in parent
                    // (plus NO_UNRELATED) and make M0 & M1 far apart in sibling
                    // to exercise `adds` / `inner` attribution.
                    shapes[4] = shape_msg("diff", "s", 25000, 0, 25500, 1000);
                    shapes[5] = shape_msg("diff", "", 25500, 0, 25780, 1000);
                    shapes[6] = shape_msg("diff", "d1", 25780, 0, 26280, 1000);
                    shapes[7] = shape_msg("poly", &g1, 25500, -300, 25780, 1300);
                    shapes[8] = shape_msg(
                        if pmos { "pplus" } else { "nplus" },
                        "",
                        -100,
                        -100,
                        26380,
                        1100,
                    );
                    if pmos {
                        shapes[9] = shape_msg("nwell", "", -300, -500, 26580, 1500);
                    }
                    top_shapes.push(shape_msg(
                        "m1",
                        "aggressor",
                        (k as i64) * 35_000 + 400,
                        0,
                        (k as i64) * 35_000 + 900,
                        1000,
                    ));
                }
                let pmos_dummy = !inject_error && !mismatch_parent && k == 0 && seed % 5 == 1;
                if pmos_dummy {
                    // Place a schematic dummy MD (s == d, g == b) right between
                    // M0 and M1 so COMPACTNESS must recognise it as a dummy
                    // through the shared `modules` map in `matching_cell`.
                    shapes.extend([
                        shape_msg("diff", "dum", 1280, 0, 1500, 1000),
                        shape_msg("diff", "", 1500, 0, 1780, 1000),
                        shape_msg("diff", "dum", 1780, 0, 2000, 1000),
                        shape_msg("poly", "b", 1500, -300, 1780, 1300),
                    ]);
                }
                let mut geom_rules = vec![
                    match_group::Geometry::UNIT_DEVICES.into(),
                    match_group::Geometry::GATE_DIRECTION.into(),
                    match_group::Geometry::PROXIMITY.into(),
                    match_group::Geometry::SAME_WELL.into(),
                    match_group::Geometry::SAME_CONTACT_POSITIONS.into(),
                ];
                if enable_wiring && k == 0 {
                    with_wiring += 1;
                    geom_rules.push(match_group::Geometry::EQUAL_WIRING.into());
                }
                if mismatch_parent {
                    geom_rules.push(match_group::Geometry::NO_UNRELATED_CONDUCTORS.into());
                }
                if pmos_dummy {
                    geom_rules.push(match_group::Geometry::COMPACT_PLACEMENT.into());
                }
                cells.push(CellMessage {
                    name: leaf_name.clone(),
                    body: Some(cell_body::Body::Geometry(Box::new(Geometry {
                        shapes,
                        pins: leaf_pins,
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                let expected_f = if sibling_err && error_kind == 2 { 2 } else { 1 };
                let mut leaf_devices = vec![
                    mosfet_dev("M0", &g0, "s", "d0", pmos, expected_f),
                    mosfet_dev("M1", &g1, "s", "d1", pmos, 1),
                ];
                if pmos_dummy {
                    leaf_devices.push(mosfet_dev("MD", "b", "dum", "dum", pmos, 1));
                }
                let real_leaf_mod = Module {
                    name: leaf_name.clone(),
                    body: if sibling_err && error_kind == 3 {
                        Some(module::Body::Cards(Box::default()))
                    } else {
                        Some(module::Body::Netlist(Box::new(Netlist {
                            nets: vec![
                                "b".into(),
                                "d0".into(),
                                "d1".into(),
                                "dum".into(),
                                g0.clone(),
                                g1.clone(),
                                "s".into(),
                            ],
                            devices: leaf_devices,
                            intents: vec![Intent {
                                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                                    members: vec!["M0".into(), "M1".into()],
                                    geometry: geom_rules,
                                    ..Default::default()
                                }))),
                                ..Default::default()
                            }],
                            ..Default::default()
                        })))
                    },
                    ..Default::default()
                };
                if sibling_err && error_kind == 0 {
                    // Missing module for leaf cell -> FingerError.
                } else if seed % 4 == 2 && k == 0 {
                    // Duplicate module name: decoy first (wrong gate), real last.
                    with_duplicates += 1;
                    mods.push(Module {
                        name: leaf_name.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![
                                mosfet_dev("M0", "decoy_g0", "s", "d0", pmos, 1),
                                mosfet_dev("M1", "decoy_g1", "s", "d1", pmos, 1),
                            ],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    mods.push(real_leaf_mod);
                } else if sibling_err && error_kind == 5 {
                    // Duplicate module name: real first, broken last (last wins).
                    with_duplicates += 1;
                    mods.push(real_leaf_mod);
                    mods.push(Module {
                        name: leaf_name.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            devices: vec![mosfet_dev("M0", "wrong_last", "s", "d0", pmos, 1)],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                } else {
                    mods.push(real_leaf_mod);
                }

                if is_nested {
                    let wrapper_pins = if wired_source_port.is_some() {
                        vec![pin_msg("top_s", "m1", 0, 200, 200, 800)]
                    } else {
                        Vec::new()
                    };
                    cells.push(CellMessage {
                        name: cname.clone(),
                        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "U0".to_string(),
                                cell: leaf_name.clone(),
                                x: 0,
                                y: 0,
                                ..Default::default()
                            }],
                            pins: wrapper_pins,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    mods.push(Module {
                        name: cname.clone(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            nets: vec!["top_s".into(), "top_b".into()],
                            instances: vec![Instance {
                                name: "U0".to_string(),
                                module: leaf_name,
                                connections: vec![
                                    Connection {
                                        port: "s".to_string(),
                                        net: "top_s".to_string(),
                                        ..Default::default()
                                    },
                                    Connection {
                                        port: "b".to_string(),
                                        net: "top_b".to_string(),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                }
            }

            let copies = if next() % 5 == 0 { 2 } else { 1 };
            for copy in 0..copies {
                let iname = if copy == 0 {
                    format!("X{k}")
                } else {
                    format!("X{k}_dup")
                };
                let mut connections = Vec::new();
                if copy == 0
                    && let Some(port) = wired_source_port
                {
                    top_nets.push("top_s_0".to_string());
                    top_pins.push(pin_msg("top_s_0", "m1", 0, 200, 200, 800));
                    connections.push(Connection {
                        port: port.to_string(),
                        net: "top_s_0".to_string(),
                        ..Default::default()
                    });
                }
                top_placements.push(Placement {
                    name: iname.clone(),
                    cell: cname.clone(),
                    x: (k as i64 * 2 + copy as i64) * 35_000,
                    y: 0,
                    ..Default::default()
                });
                top_instances.push(Instance {
                    name: iname,
                    module: cname.clone(),
                    connections,
                    ..Default::default()
                });
            }
        }

        cells.push(CellMessage {
            name: "top".to_string(),
            body: Some(cell_body::Body::Geometry(Box::new(Geometry {
                shapes: top_shapes,
                placements: top_placements,
                pins: top_pins,
                ..Default::default()
            }))),
            ..Default::default()
        });
        mods.push(Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: top_nets,
                instances: top_instances,
                ..Default::default()
            }))),
            ..Default::default()
        });

        let library = Library {
            cells,
            top: "top".to_string(),
            pdk: pdk.name.clone(),
            ..Default::default()
        };
        let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
        let package = Package {
            modules: mods,
            top: "top".to_string(),
            ..Default::default()
        };
        let prints = fingerprints(&tree).expect("fingerprints");
        let tested: HashSet<String> = (0..tree.cells().len())
            .filter(|&at| tested_cell_names.contains(tree.name(at)))
            .map(|at| prints[at].clone())
            .collect();
        let given = Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested,
            foreign: (!foreign.is_empty()).then_some(foreign),
            coverage: Coverage::Flat,
        };

        let poly_val = || Ok(Some(10.0));
        let expected = reference_report(&tree, &given, poly_val);
        let actual = report(&tree, &given, poly_val);
        // The reference reads the whole parent and refuses a malformed cell
        // that no group reads, which the cell's own sign-off and the
        // parent's refuse (decisions/signoff.md); the report reads only
        // what its groups measure, and measures them.
        if let (Ok(whole), Ok(scoped)) = (&expected, &actual)
            && unread_refusal(whole, scoped)
        {
            unread_refusals += 1;
        } else {
            assert_eq!(actual, expected, "seed {seed} diverged");
        }
        // The crate's own reference evaluator, which reads the whole parent
        // too, agrees in every field.
        let whole = reference_measurement(&tree, &given, None, poly_val).map(|m| m.report());
        assert_eq!(whole, expected, "seed {seed}: the crate's reference");

        // The same parent of scoped indices, each tested sibling a direct
        // child without children of its own, the same coverage: its report
        // is the flat one, whether each child's measurement by itself is
        // made again or given as the evidence that the child's own report
        // writes (where every child's report is written at all).
        let siblings: Vec<usize> = (0..tree.cells().len())
            .filter(|&at| tested_cell_names.contains(tree.name(at)))
            .collect();
        let child_indices: Vec<matching_scope::Given> = (siblings.iter())
            .map(|&at| index_of(tree.name(at), Some((tree.name(at), &prints[at])), &[]))
            .collect();
        let names: Vec<&str> = siblings.iter().map(|&at| tree.name(at)).collect();
        let scope = Scope::of(
            &pdk.name,
            &index_of("top", Some(("top", &prints[0])), &names),
            &child_indices,
        )
        .expect("the seed's scope");
        let mut given_evidence: Vec<Imported> = Vec::new();
        let mut whole = true;
        for &at in &siblings {
            let cell = subtree(&tree, at).expect("the sibling's cells");
            let own = below(&package, tree.name(at), &cell);
            match own_evidence(&cell, &own, &pdk, &scope, tree.name(at), Vec::new()) {
                Ok(found) => given_evidence.push(found),
                Err(_) => whole = false,
            }
        }
        let scoped = |evidence: Vec<Imported>| Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested: given.tested.clone(),
            foreign: given.foreign.clone(),
            coverage: Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("top"),
                evidence,
                inputs: Some(digested_inputs()),
            }),
        };
        assert_eq!(
            report(&tree, &scoped(Vec::new()), poly_val),
            actual,
            "seed {seed}: the children measured again"
        );
        if whole {
            with_given_evidence += 1;
            assert_eq!(
                report(&tree, &scoped(given_evidence), poly_val),
                actual,
                "seed {seed}: the children's evidence"
            );
        }

        if let Ok(rep) = &actual {
            // Each group's members, as the table's places name devices:
            // its name's, a placed block's by its path and "/" each.
            for g in &rep.groups {
                let (path, joined) = g.name.rsplit_once('/').unwrap_or(("", &g.name));
                let named: Vec<String> = (joined.split('+'))
                    .map(|m| match path {
                        "" => m.to_string(),
                        _ => format!("{path}/{m}"),
                    })
                    .collect();
                assert_eq!(g.members, named, "seed {seed}: {}", g.name);
                if !path.is_empty() {
                    placed_members += 1;
                }
            }
            if rep.error.is_empty() {
                ok_clean += 1;
                if rep
                    .groups
                    .iter()
                    .any(|g| g.rules.iter().any(|r| !r.passed && r.inner))
                {
                    with_inner_shortfall += 1;
                }
                if rep
                    .groups
                    .iter()
                    .any(|g| g.name.contains("R0") && g.name.contains("R1"))
                {
                    with_clean_resistor += 1;
                }
                if rep.groups.iter().any(|g| {
                    g.rules
                        .iter()
                        .any(|r| r.rule == SAME_WIRING && r.detail.contains("pin"))
                }) {
                    with_wiring_pin += 1;
                }
                for rule in (rep.groups.iter()).flat_map(|g| g.rules.iter()) {
                    if rule.rule == SAME_WIRING {
                        if rule.detail.ends_with("(names of X0)") {
                            inherited_wiring += 1;
                        } else {
                            measured_wiring += 1;
                        }
                    }
                }
            } else {
                reported_errors += 1;
                if rep
                    .error
                    .contains("its passives aren't the schematic's resistors and capacitors")
                {
                    passive_errors += 1;
                }
            }
        }
    }

    assert!(ok_clean >= 100, "ok_clean={ok_clean}");
    assert!(reported_errors >= 40, "reported_errors={reported_errors}");
    assert!(passive_errors >= 5, "passive_errors={passive_errors}");
    assert!(with_passives >= 40, "with_passives={with_passives}");
    assert!(
        with_clean_resistor >= 10,
        "with_clean_resistor={with_clean_resistor}"
    );
    assert!(with_wiring >= 30, "with_wiring={with_wiring}");
    assert!(with_wiring_pin >= 15, "with_wiring_pin={with_wiring_pin}");
    assert!(with_duplicates >= 30, "with_duplicates={with_duplicates}");
    assert!(with_nested >= 20, "with_nested={with_nested}");
    assert!(
        with_inner_shortfall >= 20,
        "with_inner_shortfall={with_inner_shortfall}"
    );
    assert!(placed_members >= 100, "placed_members={placed_members}");
    assert!(
        with_given_evidence >= 150,
        "with_given_evidence={with_given_evidence}"
    );
    assert!(
        inherited_wiring >= 10 && measured_wiring >= 5,
        "inherited_wiring={inherited_wiring} measured_wiring={measured_wiring}"
    );
    assert!(unread_refusals >= 3, "unread_refusals={unread_refusals}");
}

/// Whether `whole`, a report of a parent read whole, refused the devices
/// of cells that no group of `scoped`, the report of the same parent read
/// only where its groups need it, reads: `whole` stopped on fingers or
/// passives that aren't the circuit's, each problem's placement holding no
/// group of `scoped`, which measured every group without an error.
fn unread_refusal(whole: &MatchingReport, scoped: &MatchingReport) -> bool {
    let refused = (whole
        .error
        .contains("its fingers aren't the schematic's MOSFETs")
        || whole.error.contains("its passives aren't the schematic's"))
        && whole.groups.is_empty();
    let placements: Vec<&str> = (whole.error.lines().skip(1))
        .filter_map(|line| line.trim_start().split([' ', ':']).next())
        .collect();
    refused
        && scoped.error.is_empty()
        && !placements.is_empty()
        && placements.iter().all(|placement| {
            let held = format!("{placement}/");
            !scoped.groups.iter().any(|g| g.name.starts_with(&held))
        })
}

/// The label of a test's target `name`.
fn label_of(name: &str) -> String {
    format!("@@//t:{name}")
}

/// The tested index of the test's target `name` on gf180mcuD, drawing
/// `cell` (its name and fingerprint), of `children`, targets by name.
fn index_of(name: &str, cell: Option<(&str, &str)>, children: &[&str]) -> matching_scope::Given {
    let children: Vec<String> = children.iter().map(|c| label_of(c)).collect();
    matching_scope::Given {
        source: format!("{name}_index.binpb"),
        index: matching_scope::index(
            &label_of(name),
            "gf180mcuD",
            cell.map(|(name, fingerprint)| matching_scope::Drawn {
                name: name.to_string(),
                fingerprint: fingerprint.to_string(),
            }),
            &children,
        ),
    }
}

/// The digests of a test's descriptor and configuration.
fn digested_inputs() -> Inputs {
    Inputs {
        descriptor: "descriptor".to_string(),
        configuration: "configuration".to_string(),
    }
}

/// The evidence that the own report of the test's target `name` writes of
/// `cell`, its cells, with `package`, its own circuit, in `scope`, given its
/// children's evidence `children`, as matching_report.rs writes it: its
/// provenance of `package`, `digested_inputs` and its coverage. What the
/// report refused where it did.
fn own_evidence(
    cell: &Tree,
    package: &Package,
    pdk: &Pdk,
    scope: &Scope,
    name: &str,
    children: Vec<Imported>,
) -> Result<Imported, String> {
    let label = label_of(name);
    let prints = fingerprints(cell).map_err(|_| "fingerprints".to_string())?;
    let given = Given {
        package,
        pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        foreign: None,
        coverage: Coverage::Scoped(Scoped {
            scope,
            target: label.clone(),
            evidence: children,
            inputs: Some(digested_inputs()),
        }),
    };
    let found = measurement(cell, &given, Some(prints.clone()), || Ok(Some(10.0)))?;
    let inputs = digested_inputs();
    let identity = Identity {
        target: label.clone(),
        fingerprint: prints[0].clone(),
        provenance: Provenance {
            circuit: evidence::circuit(package, cell.name(0)).expect("a circuit"),
            descriptor: inputs.descriptor,
            configuration: inputs.configuration,
            coverage: scope.coverage(&label).expect("its coverage").to_string(),
        },
    };
    Ok(Imported {
        source: format!("{name}_evidence.binpb"),
        evidence: found.evidence(&identity),
    })
}

/// The leaf of `three_levels`: a pair M0 and M1 far apart, of which a group
/// asks for the unit devices, proximity (failing), the same metal, no
/// unrelated conductors, the same wiring (failing: M1's source is wired
/// far from the pin on `s`) and the same contact positions.
fn leaf_of(contact_cut: &str) -> (CellMessage, Module) {
    leaf_drawn(contact_cut, "leaf", 25_000)
}

/// `leaf_of`'s pair, its cell and module named `name`, M1 `apart` from M0.
fn leaf_drawn(contact_cut: &str, name: &str, apart: i64) -> (CellMessage, Module) {
    use cell_rust_proto::ledare::{Geometry, Pin as CellPin};
    use circuit_rust_proto::ledare::{Intent, MatchGroup, match_group};
    let x = apart;
    let shapes = vec![
        shape_msg("diff", "s", 0, 0, 500, 1000),
        shape_msg("diff", "", 500, 0, 780, 1000),
        shape_msg("diff", "d0", 780, 0, 1280, 1000),
        shape_msg("poly", "g0", 500, -300, 780, 1300),
        shape_msg("diff", "s", x, 0, x + 500, 1000),
        shape_msg("diff", "", x + 500, 0, x + 780, 1000),
        shape_msg("diff", "d1", x + 780, 0, x + 1280, 1000),
        shape_msg("poly", "g1", x + 500, -300, x + 780, 1300),
        shape_msg("nplus", "", -100, -100, x + 1380, 1100),
        shape_msg(contact_cut, "s", 140, 390, 360, 610),
        shape_msg(contact_cut, "s", x + 140, 390, x + 360, 610),
        shape_msg("m1", "s", 0, 200, x + 500, 800),
        shape_msg("tap", "b", 0, -1200, 500, -700),
        shape_msg(contact_cut, "b", 140, -1060, 360, -840),
        shape_msg("m1", "b", 0, -1200, 500, -700),
    ];
    let cell = CellMessage {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes,
            pins: vec![CellPin {
                net: "s".to_string(),
                layer: "m1".to_string(),
                rect: buffa::MessageField::some(CellRect {
                    x0: 0,
                    y0: 200,
                    x1: 200,
                    y1: 800,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module = Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["b", "d0", "d1", "g0", "g1", "s"]
                .map(String::from)
                .to_vec(),
            devices: vec![
                mosfet_dev("M0", "g0", "s", "d0", false, 1),
                mosfet_dev("M1", "g1", "s", "d1", false, 1),
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M0".into(), "M1".into()],
                    geometry: vec![
                        match_group::Geometry::UNIT_DEVICES.into(),
                        match_group::Geometry::PROXIMITY.into(),
                        match_group::Geometry::EQUAL_METAL_COVERAGE.into(),
                        match_group::Geometry::NO_UNRELATED_CONDUCTORS.into(),
                        match_group::Geometry::EQUAL_WIRING.into(),
                        match_group::Geometry::SAME_CONTACT_POSITIONS.into(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    (cell, module)
}

/// A conductor of `net` on `layer`, a square of 4 um around (x, y).
fn square(layer: &str, net: &str, x: i64, y: i64) -> cell_rust_proto::ledare::Shape {
    shape_msg(layer, net, x - 2000, y - 2000, x + 2000, y + 2000)
}

/// Three levels, each turned a quarter: `mid` places the leaf at XG, with
/// m2 of its own over M0's gate where `mid_over`; `top` places `mid` at XH,
/// with m3 of its own over XH/XG/M1's gate where `top_over`, and, where
/// `direct`, the leaf itself at XD, unturned, with its two drains on one
/// net of the top's where `tied`.
fn three_levels(
    contact_cut: &str,
    mid_over: bool,
    top_over: bool,
    direct: bool,
    tied: bool,
) -> (Tree, Package) {
    use cell_rust_proto::ledare::{Geometry, Library, Pin as CellPin, Placement};
    use circuit_rust_proto::ledare::{Connection, Instance};
    let pin = |net: &str, x0: i64, y0: i64, x1: i64, y1: i64| CellPin {
        net: net.to_string(),
        layer: "m1".to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let placement = |name: &str, cell: &str, x: i64, rotation: i32| Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        y: 0,
        rotation,
        ..Default::default()
    };
    let instance = |name: &str, module: &str, port: &str, net: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: vec![Connection {
            port: port.to_string(),
            net: net.to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let (leaf, leaf_module) = leaf_of(contact_cut);
    // The leaf turned a quarter, (x, y) to (-y, x): its pin at (-800, 0) to
    // (-200, 200), M0 by the origin and M1 25 um up.
    let mid = CellMessage {
        name: "mid".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: if mid_over {
                vec![square("m2", "mid_over", 0, 640)]
            } else {
                Vec::new()
            },
            placements: vec![placement("XG", "leaf", 0, 90)],
            pins: vec![pin("hs", -800, 0, -200, 200)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid_module = Module {
        name: "mid".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["hs".into(), "mid_over".into()],
            instances: vec![instance("XG", "leaf", "s", "hs")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    // `mid` turned a quarter and moved 100 um, (x, y) to (100 um - y, x):
    // the leaf turned a half, its M1 by (74.4 um, -0.5 um).
    let mut shapes = Vec::new();
    if top_over {
        shapes.push(square("m3", "top_over", 74_360, -500));
    }
    let mut placements = vec![placement("XH", "mid", 100_000, 90)];
    let mut instances = vec![instance("XH", "mid", "hs", "ps")];
    let mut pins = vec![pin("ps", 99_800, -800, 100_000, -200)];
    if direct {
        placements.push(placement("XD", "leaf", 200_000, 0));
        let mut placed = instance("XD", "leaf", "s", "pd");
        if tied {
            // Its drains, two ports, on one net of the top's.
            for port in ["d0", "d1"] {
                placed.connections.push(Connection {
                    port: port.to_string(),
                    net: "pd_tied".to_string(),
                    ..Default::default()
                });
            }
        }
        instances.push(placed);
        pins.push(pin("pd", 200_000, 200, 200_200, 800));
    }
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes,
            placements,
            pins,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_module = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "ps".into(),
                "pd".into(),
                "pd_tied".into(),
                "top_over".into(),
            ],
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![leaf, mid, top],
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
    let package = Package {
        modules: vec![leaf_module, mid_module, top_module],
        top: "top".to_string(),
        ..Default::default()
    };
    (tree, package)
}

fn contact_cut_of(pdk: &Pdk) -> String {
    (pdk.layout.cuts.iter())
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.clone())
        .expect("a contact")
}

/// Whose each rule's shortfall of `group` is in `found`: the rules that
/// fall short, each with whether it is a placed block's.
fn shortfalls(found: &MatchingReport, group: &str) -> Vec<(String, bool)> {
    let group = (found.groups.iter())
        .find(|g| g.name == group)
        .unwrap_or_else(|| panic!("no group {group}"));
    (group.rules.iter())
        .filter(|r| !r.passed)
        .map(|r| (r.rule.clone(), r.inner))
        .collect()
}

/// Three levels, each turned: a shortfall is the leaf's where its
/// own measurement falls as far short, the middle block's where the
/// middle block's wire adds to it and the top's doesn't, and the top's
/// where its own wire adds to it, a directly placed leaf's drains tied by
/// the top or not; the same report whether each child's
/// measurement by itself is the evidence that its own report wrote (each
/// level comparing with its direct children's alone), made again of the
/// scoped indices, or made again of the flat tested cells. With the
/// evidence given, no child is measured again and only the top cell is
/// read, and no wiring's network is built: the same wiring of every group
/// is the leaf's own, inherited level by level, in the leaf's names (its
/// `s`, which the middle block calls `hs` and the top `ps`), labelled by
/// the path of the leaf's cell where the report shows it.
#[test]
fn three_levels_compare_with_their_direct_children_s_evidence() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    for (top_over, direct, tied) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, true, true),
    ] {
        let (tree, package) = three_levels(&cut, true, top_over, direct, tied);
        let prints = fingerprints(&tree).unwrap();
        let at = |name: &str| {
            (0..tree.cells().len())
                .find(|&k| tree.name(k) == name)
                .unwrap()
        };
        let (leaf, mid) = (at("leaf"), at("mid"));
        let mut top_children = vec!["mid"];
        if direct {
            top_children.insert(0, "leaf");
        }
        let scope = Scope::of(
            "gf180mcuD",
            &index_of("top", Some(("top", &prints[0])), &top_children),
            &[
                index_of("mid", Some(("mid", &prints[mid])), &["leaf"]),
                index_of("leaf", Some(("leaf", &prints[leaf])), &[]),
            ],
        )
        .unwrap();
        // Each level's own report, bottom up, of its direct children's
        // evidence.
        let leaf_cells = subtree(&tree, leaf).unwrap();
        let mid_cells = subtree(&tree, mid).unwrap();
        let leaf_evidence = own_evidence(
            &leaf_cells,
            &below(&package, "leaf", &leaf_cells),
            &pdk,
            &scope,
            "leaf",
            Vec::new(),
        )
        .unwrap();
        let mid_evidence = own_evidence(
            &mid_cells,
            &below(&package, "mid", &mid_cells),
            &pdk,
            &scope,
            "mid",
            vec![leaf_evidence.clone()],
        )
        .unwrap();
        let mut children = vec![mid_evidence.clone()];
        if direct {
            children.push(leaf_evidence.clone());
        }
        let tested: HashSet<String> = [prints[leaf].clone(), prints[mid].clone()].into();
        let given = |coverage: Coverage<'_>| {
            let given = Given {
                package: &package,
                pdk: &pdk,
                sizes: None,
                estimated: Vec::new(),
                tested: tested.clone(),
                foreign: None,
                coverage,
            };
            REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
            let found = report(&tree, &given, || Ok(Some(10.0))).unwrap();
            let stats = REPORT_STATS.with(|s| s.borrow_mut().take().unwrap());
            (found, stats)
        };
        let scoped = |evidence: Vec<Imported>| {
            Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("top"),
                evidence,
                inputs: Some(digested_inputs()),
            })
        };
        let (imported, imported_stats) = given(scoped(children));
        let (again, again_stats) = given(scoped(Vec::new()));
        let (flat, flat_stats) = given(Coverage::Flat);
        let case = format!("top_over={top_over} direct={direct} tied={tied}");
        assert!(imported.error.is_empty(), "{case}: {}", imported.error);
        assert_eq!(imported, again, "{case}");
        assert_eq!(imported, flat, "{case}");
        // The top reads the leaf by itself along XH/XG where its wire
        // crosses it, and the top whole only where it ties XD's drains,
        // which can join the diffusion that the leaf's contact positions
        // read; the rest is the children's own.
        let leaf_read = |times: usize| vec!["leaf".to_string(); times];
        let untouched = usize::from(!top_over) + usize::from(direct && !tied);
        assert_eq!(
            imported_stats,
            ReportStats {
                reads: usize::from(tied),
                frames: usize::from(top_over),
                placements: 1 + usize::from(direct),
                untouched,
                fallbacks: usize::from(tied),
                canonical: leaf_read(usize::from(top_over)),
                ..Default::default()
            },
            "{case}"
        );
        // `mid` and the leaf, each once however often placed; the leaf's
        // wiring alone is meshed, by itself. `mid` reads the leaf by itself
        // along XG, under its own wire, as the top does along XH/XG.
        let made = ReportStats {
            reads: 1 + usize::from(tied),
            reconstructed: 2,
            networks: 1,
            frames: 1 + usize::from(top_over),
            placements: 2 + usize::from(direct),
            untouched,
            fallbacks: usize::from(tied),
            canonical: leaf_read(1 + usize::from(top_over)),
            ..Default::default()
        };
        assert_eq!(again_stats, made, "{case}");
        assert_eq!(flat_stats, made, "{case}");
        // The middle block's wire over M0 is its own shortfall, as are the
        // leaf's own; the top's m3 over M1 adds a layer and a member's
        // share.
        let mut want = vec![
            ("proximity".to_string(), true),
            ("equal_metal_coverage".to_string(), true),
            ("no_unrelated_conductors".to_string(), true),
            ("equal_wiring".to_string(), true),
        ];
        if top_over {
            want[1].1 = false;
            want[2].1 = false;
        }
        assert_eq!(shortfalls(&imported, "XH/XG/M0+M1"), want, "{case}");
        if direct {
            // The leaf's own strap on `s` crosses M0's gate alone.
            assert_eq!(
                shortfalls(&imported, "XD/M0+M1"),
                [
                    ("proximity".to_string(), true),
                    ("equal_metal_coverage".to_string(), true),
                    ("equal_wiring".to_string(), true)
                ],
                "{case}"
            );
        }
        // The middle block's own evidence: its wire's shortfalls are its
        // own, which it compared with the leaf's.
        let mid_alone = (mid_evidence.evidence.groups.iter())
            .find(|g| g.path == "XG")
            .unwrap();
        let failing: Vec<&str> = (mid_alone.rules.iter())
            .filter(|r| !r.passed)
            .map(|r| r.rule.as_str())
            .collect();
        assert_eq!(
            failing,
            [
                "proximity",
                "equal_metal_coverage",
                "no_unrelated_conductors",
                "equal_wiring"
            ]
        );
        let detail = |found: &MatchingReport, group: &str, rule: &str| {
            let g = found.groups.iter().find(|g| g.name == group).unwrap();
            g.rules
                .iter()
                .find(|r| r.rule == rule)
                .unwrap()
                .detail
                .clone()
        };
        let child_detail = |rule: &str| {
            mid_alone
                .rules
                .iter()
                .find(|r| r.rule == rule)
                .unwrap()
                .detail
                .clone()
        };
        // What each says in words, of its own names: the middle block's
        // evidence names its own nets; the top's report, where nothing of
        // the top's reaches the leaf, the middle block's words labelled by
        // whose names they are, and where the top's wire crosses it, its
        // own names of them, which the comparison never reads.
        assert_eq!(
            child_detail("no_unrelated_conductors"),
            "100 % of M0's gate area under m2 of mid_over"
        );
        assert_eq!(
            detail(&imported, "XH/XG/M0+M1", "no_unrelated_conductors"),
            if top_over {
                "100 % of M0's gate area under m2 of XH/mid_over, and 100 % of M1's under m3 of \
                 top_over"
                    .to_string()
            } else {
                "100 % of M0's gate area under m2 of mid_over (names of XH)".to_string()
            },
            "{case}"
        );
        assert_eq!(
            detail(&imported, "XH/XG/M0+M1", "no_unrelated_conductors"),
            detail(&flat, "XH/XG/M0+M1", "no_unrelated_conductors"),
            "{case}"
        );
        // The same wiring is the leaf's own at every level, in its names:
        // the middle block's evidence keeps the leaf's text and says whose
        // names it uses, and the top's report labels it once, by the
        // path of the leaf's cell.
        let leaf_wiring = (leaf_evidence.evidence.groups[0].rules.iter())
            .find(|r| r.rule == "equal_wiring")
            .unwrap();
        assert!(!leaf_wiring.passed && leaf_wiring.namespace.is_empty());
        assert!(
            (leaf_wiring.detail).starts_with("each member's wiring on s to its pin"),
            "{}",
            leaf_wiring.detail
        );
        let mid_wiring = (mid_alone.rules.iter())
            .find(|r| r.rule == "equal_wiring")
            .unwrap();
        assert_eq!(mid_wiring.namespace, "XG");
        assert_eq!(
            (&mid_wiring.detail, mid_wiring.value, &mid_wiring.parts),
            (&leaf_wiring.detail, leaf_wiring.value, &leaf_wiring.parts)
        );
        assert_eq!(
            detail(&imported, "XH/XG/M0+M1", "equal_wiring"),
            format!("{} (names of XH/XG)", leaf_wiring.detail),
            "{case}"
        );
        if direct {
            assert_eq!(
                detail(&imported, "XD/M0+M1", "equal_wiring"),
                format!("{} (names of XD)", leaf_wiring.detail),
                "{case}"
            );
        }
        // The top's own evidence, for its parents, names the leaf's cell by
        // its path and keeps the leaf's text, unlabelled.
        let top_evidence = own_evidence(&tree, &package, &pdk, &scope, "top", {
            let mut given = vec![mid_evidence.clone()];
            if direct {
                given.push(leaf_evidence.clone());
            }
            given
        })
        .unwrap();
        let top_wiring = (top_evidence.evidence.groups.iter())
            .find(|g| g.path == "XH/XG")
            .and_then(|g| g.rules.iter().find(|r| r.rule == "equal_wiring"))
            .unwrap();
        assert_eq!(
            (top_wiring.namespace.as_str(), &top_wiring.detail),
            ("XH/XG", &leaf_wiring.detail)
        );
    }
}

/// P -> L -> G, L without a layout: the leaf placed in the top directly is
/// tested (not untested) but no child of the top's, so its shortfalls are
/// the top's and its evidence is refused; with a direct edge, they are the
/// leaf's. Two children that draw the leaf alike are one where their own
/// tests take the same cells below them for their children's, and refused
/// where not.
#[test]
fn a_leaf_below_a_target_without_a_layout_is_no_child() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (tree, package) = three_levels(&cut, false, false, true, false);
    let prints = fingerprints(&tree).unwrap();
    let at = |name: &str| {
        (0..tree.cells().len())
            .find(|&k| tree.name(k) == name)
            .unwrap()
    };
    let (leaf, mid) = (at("leaf"), at("mid"));
    let leaf_index = index_of("leaf", Some(("leaf", &prints[leaf])), &[]);
    let mid_index = index_of("mid", Some(("mid", &prints[mid])), &["leaf"]);
    let foreign: HashMap<String, String> = [
        ("leaf".to_string(), "//t:leaf".to_string()),
        ("mid".to_string(), "//t:mid".to_string()),
    ]
    .into();
    let tested: HashSet<String> = [prints[leaf].clone(), prints[mid].clone()].into();
    let run = |scope: Option<&Scope>, evidence: Vec<Imported>| {
        let given = Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested: tested.clone(),
            foreign: Some(foreign.clone()),
            coverage: match scope {
                None => Coverage::Flat,
                Some(scope) => Coverage::Scoped(Scoped {
                    scope,
                    target: label_of("top"),
                    evidence,
                    inputs: Some(digested_inputs()),
                }),
            },
        };
        report(&tree, &given, || Ok(Some(10.0)))
    };
    let flat = run(None, Vec::new()).unwrap();
    let through = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &["l", "mid"]),
        &[
            leaf_index.clone(),
            mid_index.clone(),
            index_of("l", None, &["leaf"]),
        ],
    )
    .unwrap();
    let found = run(Some(&through), Vec::new()).unwrap();
    assert!(found.untested.is_empty());
    // XD's group is the top's, measured wholly where the top places it, as
    // where no cell is tested, its same wiring too, to the top's pin of
    // `pd`; XH's as with the flat set.
    let measured_here = report(
        &tree,
        &Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested: HashSet::new(),
            foreign: None,
            coverage: Coverage::Flat,
        },
        || Ok(Some(10.0)),
    )
    .unwrap();
    let mut want = flat.clone();
    for (group, here) in want.groups.iter_mut().zip(&measured_here.groups) {
        if group.name.starts_with("XD/") {
            *group = here.clone();
        }
    }
    let wiring = |found: &MatchingReport| {
        (found.groups.iter().find(|g| g.name == "XD/M0+M1"))
            .and_then(|g| g.rules.iter().find(|r| r.rule == "equal_wiring"))
            .unwrap()
            .clone()
    };
    assert!(
        wiring(&found)
            .detail
            .starts_with("each member's wiring on pd to its pin")
    );
    assert!(!wiring(&found).inner);
    assert!(wiring(&flat).detail.ends_with("(names of XD)") && wiring(&flat).inner);
    assert_ne!(found, flat);
    assert_eq!(found, want);
    let leaf_cells = subtree(&tree, leaf).unwrap();
    let leaf_evidence = own_evidence(
        &leaf_cells,
        &below(&package, "leaf", &leaf_cells),
        &pdk,
        &through,
        "leaf",
        Vec::new(),
    )
    .unwrap();
    assert_eq!(
        run(Some(&through), vec![leaf_evidence]),
        Err(
            "ValueError: leaf_evidence.binpb is the matching evidence of @@//t:leaf, which \
             isn't a direct child of @@//t:top"
                .to_string()
        )
    );
    // A direct edge beside: the leaf is the top's child.
    let direct = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &["l", "leaf", "mid"]),
        &[
            leaf_index.clone(),
            mid_index.clone(),
            index_of("l", None, &["leaf"]),
        ],
    )
    .unwrap();
    assert_eq!(run(Some(&direct), Vec::new()).unwrap(), flat);

    // Two children that draw the leaf alike.
    let twins = |b_children: &[&str], more: Vec<matching_scope::Given>| {
        let mut below = vec![
            mid_index.clone(),
            leaf_index.clone(),
            index_of("a", Some(("leaf", &prints[leaf])), &[]),
            index_of("b", Some(("leaf", &prints[leaf])), b_children),
        ];
        below.extend(more);
        Scope::of(
            "gf180mcuD",
            &index_of("top", Some(("top", &prints[0])), &["a", "b", "mid"]),
            &below,
        )
        .unwrap()
    };
    let alike = twins(&["l"], vec![index_of("l", None, &["leaf"])]);
    assert_eq!(run(Some(&alike), Vec::new()).unwrap(), flat);
    let unlike = twins(&["x"], vec![index_of("x", Some(("x", "fx")), &[])]);
    assert_eq!(
        run(Some(&unlike), Vec::new()),
        Err(
            "ValueError: XD is the cell that both @@//t:a and @@//t:b draw, whose own tests \
             take other cells below them for their children's, so that which of them it is \
             would change what its groups are compared with"
                .to_string()
        )
    );
}

/// A child's evidence of the same drawing but another intent, or another
/// source and drain, is stale: its circuit isn't the parent's.
#[test]
fn a_child_s_evidence_of_another_circuit_is_stale() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (tree, package) = three_levels(&cut, false, false, true, false);
    let prints = fingerprints(&tree).unwrap();
    let leaf = (0..tree.cells().len())
        .find(|&k| tree.name(k) == "leaf")
        .unwrap();
    let scope = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &["leaf"]),
        &[index_of("leaf", Some(("leaf", &prints[leaf])), &[])],
    )
    .unwrap();
    let leaf_cells = subtree(&tree, leaf).unwrap();
    type Change = Box<dyn Fn(&mut Netlist)>;
    let changed: [Change; 2] = [
        Box::new(|n| {
            if let Some(intent::Kind::Match(group)) = &mut n.intents[0].kind {
                group.geometry.pop();
            }
        }),
        Box::new(|n| {
            if let Some(device::Kind::Mosfet(m)) = &mut n.devices[0].kind {
                (m.s, m.d) = (m.d.clone(), m.s.clone());
            }
        }),
    ];
    for change in changed {
        let mut own = below(&package, "leaf", &leaf_cells);
        if let Some(module::Body::Netlist(netlist)) = &mut own.modules[0].body {
            change(netlist);
        }
        let found = own_evidence(&leaf_cells, &own, &pdk, &scope, "leaf", Vec::new()).unwrap();
        let given = Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested: HashSet::new(),
            foreign: None,
            coverage: Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("top"),
                evidence: vec![found],
                inputs: Some(digested_inputs()),
            }),
        };
        assert_eq!(
            report(&tree, &given, || Ok(Some(10.0))),
            Err(
                "ValueError: leaf_evidence.binpb is stale: @@//t:leaf's matching evidence was \
                 measured of another circuit than this report's"
                    .to_string()
            )
        );
    }
}

/// Repeated placements of a tested child cell with failing rules (including
/// `same wiring` and mixed parent-added failures across instances) match
/// `reference_report` identically while measuring the child cell by itself
/// once, however often it is placed.
#[test]
fn repeated_tested_child_reads_and_alone_measures_are_deduplicated() {
    use cell_rust_proto::ledare::{Geometry, Library, Pin as CellPin, Placement};
    use circuit_rust_proto::ledare::{Connection, Instance, Intent, MatchGroup, match_group};

    let pin_msg = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| CellPin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let pdk = gf180_pdk();
    let contact_cut = pdk
        .layout
        .cuts
        .iter()
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "contact".to_string());

    // Leaf cell: M0 and M1 far apart (fails `distance`) with asymmetric m1
    // wiring to the `s` pin (fails `same wiring`), clean `same metal` and
    // `no unrelated conductors` by itself.
    let leaf_shapes = vec![
        shape_msg("diff", "s", 0, 0, 500, 1000),
        shape_msg("diff", "", 500, 0, 780, 1000),
        shape_msg("diff", "d0", 780, 0, 1280, 1000),
        shape_msg("poly", "g0", 500, -300, 780, 1300),
        shape_msg("diff", "s", 25000, 0, 25500, 1000),
        shape_msg("diff", "", 25500, 0, 25780, 1000),
        shape_msg("diff", "d1", 25780, 0, 26280, 1000),
        shape_msg("poly", "g1", 25500, -300, 25780, 1300),
        shape_msg("nplus", "", -100, -100, 26380, 1100),
        shape_msg(&contact_cut, "s", 140, 390, 360, 610),
        shape_msg(&contact_cut, "s", 25140, 390, 25360, 610),
        shape_msg("m1", "s", 0, 200, 25500, 800),
        shape_msg("tap", "b", 0, -1200, 500, -700),
        shape_msg(&contact_cut, "b", 140, -1060, 360, -840),
        shape_msg("m1", "b", 0, -1200, 500, -700),
    ];
    let leaf_cell = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: leaf_shapes,
            pins: vec![pin_msg("s", "m1", 0, 200, 200, 800)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_mod = Module {
        name: "leaf".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "b".into(),
                "d0".into(),
                "d1".into(),
                "g0".into(),
                "g1".into(),
                "s".into(),
            ],
            devices: vec![
                mosfet_dev("M0", "g0", "s", "d0", false, 1),
                mosfet_dev("M1", "g1", "s", "d1", false, 1),
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M0".into(), "M1".into()],
                    geometry: vec![
                        match_group::Geometry::UNIT_DEVICES.into(),
                        match_group::Geometry::PROXIMITY.into(),
                        match_group::Geometry::EQUAL_METAL_COVERAGE.into(),
                        match_group::Geometry::NO_UNRELATED_CONDUCTORS.into(),
                        match_group::Geometry::EQUAL_WIRING.into(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Place 4 copies of `leaf`:
    // - X0: no parent shapes (fails distance + same wiring -> inner=true)
    // - X1: parent m2 aggressor over M0 gate (also fails same metal + no unrelated -> inner=false)
    // - X2: no parent shapes (all failing rules already cached)
    // - X3: parent m2 aggressor over M1 gate (all failing rules already cached)
    let mut top_placements = Vec::new();
    let mut top_instances = Vec::new();
    let mut top_shapes = Vec::new();
    let mut top_pins = Vec::new();
    let mut top_nets = vec!["aggressor".to_string()];
    for i in 0..4i64 {
        let name = format!("X{i}");
        let x_off = i * 40_000;
        let s_net = format!("top_s_{i}");
        top_nets.push(s_net.clone());
        top_pins.push(pin_msg(&s_net, "m1", x_off, 200, x_off + 200, 800));
        top_placements.push(Placement {
            name: name.clone(),
            cell: "leaf".to_string(),
            x: x_off,
            y: 0,
            ..Default::default()
        });
        top_instances.push(Instance {
            name,
            module: "leaf".to_string(),
            connections: vec![Connection {
                port: "s".to_string(),
                net: s_net,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    // Aggressor over X1's M0 gate (500..780) and X3's M1 gate (25500..25780).
    top_shapes.push(shape_msg(
        "m2",
        "aggressor",
        40_000 + 400,
        0,
        40_000 + 900,
        1000,
    ));
    top_shapes.push(shape_msg(
        "m2",
        "aggressor",
        3 * 40_000 + 25_400,
        0,
        3 * 40_000 + 25_900,
        1000,
    ));

    let top_cell = CellMessage {
        name: "top".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: top_shapes,
            placements: top_placements,
            pins: top_pins,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: top_nets,
            instances: top_instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![leaf_cell, top_cell],
        top: "top".to_string(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
    let package = Package {
        modules: vec![leaf_mod, top_mod],
        top: "top".to_string(),
        ..Default::default()
    };
    let prints = fingerprints(&tree).expect("fingerprints");
    let tested: HashSet<String> = (0..tree.cells().len())
        .filter(|&at| tree.name(at) == "leaf")
        .map(|at| prints[at].clone())
        .collect();
    let given = Given {
        package: &package,
        pdk: &pdk,
        sizes: None,
        estimated: Vec::new(),
        tested,
        foreign: None,
        coverage: Coverage::Flat,
    };

    let expected = reference_report(&tree, &given, || Ok(Some(10.0)));
    REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
    let actual = report(&tree, &given, || Ok(Some(10.0)));
    let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));

    assert_eq!(actual, expected);
    let rep = actual.expect("report ok");
    assert!(rep.error.is_empty(), "{}", rep.error);
    assert_eq!(rep.groups.len(), 4);
    // Verify mixed attribution: X0 has only inner shortfalls; X1 adds parent
    // non-inner shortfalls on `same metal` and `no unrelated conductors`.
    let rule_of = |g_idx: usize, name: &str| {
        rep.groups[g_idx]
            .rules
            .iter()
            .find(|r| r.rule == name)
            .unwrap()
    };
    assert!(!rule_of(0, "proximity").passed && rule_of(0, "proximity").inner);
    assert!(!rule_of(0, SAME_WIRING).passed && rule_of(0, SAME_WIRING).inner);
    assert!(rule_of(0, "no_unrelated_conductors").passed);
    assert!(
        !rule_of(1, "no_unrelated_conductors").passed
            && !rule_of(1, "no_unrelated_conductors").inner
    );
    assert!(
        !rule_of(1, "equal_metal_coverage").passed && !rule_of(1, "equal_metal_coverage").inner
    );
    assert!(!rule_of(1, SAME_WIRING).passed && rule_of(1, SAME_WIRING).inner);
    assert!(
        !rule_of(3, "no_unrelated_conductors").passed
            && !rule_of(3, "no_unrelated_conductors").inner
    );

    // 4 placements of `leaf`, whose measurement by itself is made once and
    // read whole once; the parent reads no cell whole, and reads the leaf
    // by itself once for the two copies that the aggressor crosses, each
    // along its own frame; the other two are the leaf's own.
    assert_eq!(
        stats,
        ReportStats {
            reads: 1,
            reconstructed: 1,
            networks: 1,
            frames: 2,
            placements: 4,
            untouched: 2,
            canonical: vec!["leaf".to_string()],
            ..Default::default()
        }
    );
}

/// Repeated placements of multiple distinct tested child cells (including
/// cells whose own wiring refuses because of an off-metal child pin) are
/// measured by themselves once each, in deterministic first-instance-name
/// order, the first that stops being the report's error, and match
/// `reference_report` identically.
#[test]
fn deduplicated_child_reads_preserve_first_instance_error_order() {
    use cell_rust_proto::ledare::{Geometry, Library, Pin as CellPin, Placement};
    use circuit_rust_proto::ledare::{Connection, Instance, Intent, MatchGroup, match_group};

    let pin_msg = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| CellPin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let pdk = gf180_pdk();
    let contact_cut = pdk
        .layout
        .cuts
        .iter()
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "contact".to_string());

    // Asymmetric m1 wiring on `s` so `same wiring` fails in `top` and triggers
    // `alone` measurement. For `bad_b` / `bad_c`, place the child's own `s` pin
    // off its m1 at distinct coordinates so `top` (which uses its own pins)
    // succeeds, while `alone` refuses naming `bad_b`'s pin before `bad_c`'s.
    let make_cell = |name: &str, pin_x: i64| CellMessage {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape_msg("diff", "s", 0, 0, 500, 1000),
                shape_msg("diff", "", 500, 0, 780, 1000),
                shape_msg("diff", "d0", 780, 0, 1280, 1000),
                shape_msg("poly", "g0", 500, -300, 780, 1300),
                shape_msg("diff", "s", 25000, 0, 25500, 1000),
                shape_msg("diff", "", 25500, 0, 25780, 1000),
                shape_msg("diff", "d1", 25780, 0, 26280, 1000),
                shape_msg("poly", "g1", 25500, -300, 25780, 1300),
                shape_msg("nplus", "", -100, -100, 26380, 1100),
                shape_msg(&contact_cut, "s", 140, 390, 360, 610),
                shape_msg(&contact_cut, "s", 25140, 390, 25360, 610),
                shape_msg("m1", "s", 0, 200, 25500, 800),
                shape_msg("tap", "b", 0, -1200, 500, -700),
                shape_msg(&contact_cut, "b", 140, -1060, 360, -840),
                shape_msg("m1", "b", 0, -1200, 500, -700),
            ],
            pins: vec![pin_msg("s", "m1", pin_x, 200, pin_x + 200, 800)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let make_mod = |name: &str| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "b".into(),
                "d0".into(),
                "d1".into(),
                "g0".into(),
                "g1".into(),
                "s".into(),
            ],
            devices: vec![
                mosfet_dev("M0", "g0", "s", "d0", false, 1),
                mosfet_dev("M1", "g1", "s", "d1", false, 1),
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M0".into(), "M1".into()],
                    geometry: vec![
                        match_group::Geometry::UNIT_DEVICES.into(),
                        match_group::Geometry::EQUAL_WIRING.into(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // 5 placements of 3 unique tested cells:
    // X0, X1 -> ok_cell (pin on m1 at 0..200)
    // X2, X4 -> bad_b (pin off m1 at 30000..30200)
    // X3     -> bad_c (pin off m1 at 35000..35200)
    let placements_spec = [
        ("X0", "ok_cell", 0i64),
        ("X1", "ok_cell", 40_000),
        ("X2", "bad_b", 80_000),
        ("X3", "bad_c", 120_000),
        ("X4", "bad_b", 160_000),
    ];
    let mut top_nets = Vec::new();
    let mut top_pins = Vec::new();
    let mut top_instances = Vec::new();
    for &(name, module, x) in &placements_spec {
        let s_net = format!("top_s_{name}");
        top_nets.push(s_net.clone());
        top_pins.push(pin_msg(&s_net, "m1", x, 200, x + 200, 800));
        top_instances.push(Instance {
            name: name.to_string(),
            module: module.to_string(),
            connections: vec![Connection {
                port: "s".to_string(),
                net: s_net,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let top_cell = CellMessage {
        name: "top".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            placements: placements_spec
                .iter()
                .map(|&(name, cell, x)| Placement {
                    name: name.to_string(),
                    cell: cell.to_string(),
                    x,
                    y: 0,
                    ..Default::default()
                })
                .collect(),
            pins: top_pins,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: top_nets,
            instances: top_instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![
            make_cell("ok_cell", 0),
            make_cell("bad_b", 30_000),
            make_cell("bad_c", 35_000),
            top_cell,
        ],
        top: "top".to_string(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
    let package = Package {
        modules: vec![
            make_mod("ok_cell"),
            make_mod("bad_b"),
            make_mod("bad_c"),
            top_mod,
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let prints = fingerprints(&tree).expect("fingerprints");
    let tested: HashSet<String> = (0..tree.cells().len())
        .filter(|&at| tree.name(at) != "top")
        .map(|at| prints[at].clone())
        .collect();
    let given = Given {
        package: &package,
        pdk: &pdk,
        sizes: None,
        estimated: Vec::new(),
        tested,
        foreign: None,
        coverage: Coverage::Flat,
    };

    let expected = reference_report(&tree, &given, || Ok(Some(10.0)));
    REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
    let actual = report(&tree, &given, || Ok(Some(10.0)));
    let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
    assert_eq!(actual, expected);
    let rep = actual.expect("reported error");
    assert!(
        rep.error.contains("(30, 0.2)-(30.2, 0.8)"),
        "expected bad_b's off-metal pin error, got: {}",
        rep.error
    );
    // `ok_cell` is measured by itself once (for both X0 and X1), then
    // `bad_b`'s own measurement stops at its wiring, which is the report's
    // error before the top cell is read or `bad_c` measured.
    assert!(
        rep.error.starts_with(
            "X2 (bad_b), whose cell its block's own test checks, can't be measured by itself: "
        ),
        "{}",
        rep.error
    );
    assert!(rep.groups.is_empty());
    assert_eq!(stats.reconstructed, 2);
    assert_eq!(stats.reads, 2);
}

/// Child-read errors of the children's measurements by themselves, made
/// before any group rule is measured or the top cell read, preserve
/// deterministic first-instance-name precedence across distinct failing
/// tested child cells and match `reference_report` identically.
#[test]
fn eager_child_read_errors_preserve_first_instance_order() {
    use cell_rust_proto::ledare::{Geometry, Library, Pin as CellPin, Placement};
    use circuit_rust_proto::ledare::{Connection, Instance, Intent, MatchGroup, match_group};

    let pin_msg = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| CellPin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let pdk = gf180_pdk();
    let contact_cut = pdk
        .layout
        .cuts
        .iter()
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "contact".to_string());

    // A failing child cell places a subcell `sub_b` / `sub_c` containing a
    // MOSFET (`M_err_b` / `M_err_c`) whose local gate net `"g_err"` is wired
    // to `""` on the subcell's instance in `bad_b` / `bad_c`, while `top`
    // overlays a named `"top_gate"` poly over its channel. `tree_fingers`
    // reads local shape nets (so it matches in both `top` and
    // `subtree(child)`), whereas `inlets_holding_with_modules` checks
    // flattened non-empty poly nets across all paths: reading `top` succeeds
    // via `top`'s `"top_gate"`, while reading `subtree(child)` fails eagerly
    // inside `matching_cell::read_with_modules` before any group rule is
    // measured, naming `S0/M_err_b` vs `S0/M_err_c`.
    let make_sub_cell = |name: &str| CellMessage {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape_msg("diff", "s", 4000, 0, 4500, 1000),
                shape_msg("diff", "", 4500, 0, 4780, 1000),
                shape_msg("diff", "d_err", 4780, 0, 5280, 1000),
                shape_msg("poly", "g_err", 4500, -300, 4780, 1300),
                shape_msg("nplus", "", 3900, -100, 5380, 1100),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let make_sub_mod = |name: &str, dev_name: &str| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b".into(), "d_err".into(), "g_err".into(), "s".into()],
            devices: vec![mosfet_dev(dev_name, "g_err", "s", "d_err", false, 1)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let make_cell = |name: &str, sub_cell: Option<&str>| CellMessage {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape_msg("diff", "s", 0, 0, 500, 1000),
                shape_msg("diff", "", 500, 0, 780, 1000),
                shape_msg("diff", "d0", 780, 0, 1280, 1000),
                shape_msg("poly", "g0", 500, -300, 780, 1300),
                shape_msg("diff", "s", 2000, 0, 2500, 1000),
                shape_msg("diff", "", 2500, 0, 2780, 1000),
                shape_msg("diff", "d1", 2780, 0, 3280, 1000),
                shape_msg("poly", "g1", 2500, -300, 2780, 1300),
                shape_msg("nplus", "", -100, -100, 3380, 1100),
                shape_msg(&contact_cut, "s", 140, 390, 360, 610),
                shape_msg(&contact_cut, "s", 2140, 390, 2360, 610),
                shape_msg("m1", "s", 0, 200, 2500, 800),
                shape_msg("tap", "b", 0, -1200, 500, -700),
                shape_msg(&contact_cut, "b", 140, -1060, 360, -840),
                shape_msg("m1", "b", 0, -1200, 500, -700),
            ],
            placements: sub_cell
                .into_iter()
                .map(|cell| Placement {
                    name: "S0".to_string(),
                    cell: cell.to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                })
                .collect(),
            pins: vec![pin_msg("s", "m1", 0, 200, 200, 800)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let make_mod = |name: &str, sub_mod: Option<&str>| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "b".into(),
                "d0".into(),
                "d1".into(),
                "g0".into(),
                "g1".into(),
                "s".into(),
            ],
            devices: vec![
                mosfet_dev("M0", "g0", "s", "d0", false, 1),
                mosfet_dev("M1", "g1", "s", "d1", false, 1),
            ],
            instances: sub_mod
                .into_iter()
                .map(|m| Instance {
                    name: "S0".to_string(),
                    module: m.to_string(),
                    connections: vec![Connection {
                        port: "g_err".to_string(),
                        net: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M0".into(), "M1".into()],
                    geometry: vec![
                        match_group::Geometry::UNIT_DEVICES.into(),
                        match_group::Geometry::EQUAL_WIRING.into(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    for (order_label, placements_spec, want_fragment) in [
        (
            "bad_b first (X2 before X3)",
            [
                ("X0", "ok_cell", 0i64),
                ("X1", "ok_cell", 10_000),
                ("X2", "bad_b", 20_000),
                ("X3", "bad_c", 30_000),
                ("X4", "bad_b", 40_000),
            ],
            "S0/M_err_b's finger at ",
        ),
        (
            "bad_c first (X2 before X3)",
            [
                ("X0", "ok_cell", 0i64),
                ("X1", "ok_cell", 10_000),
                ("X2", "bad_c", 20_000),
                ("X3", "bad_b", 30_000),
                ("X4", "bad_c", 40_000),
            ],
            "S0/M_err_c's finger at ",
        ),
    ] {
        let mut top_nets = vec!["top_gate".to_string()];
        let mut top_pins = Vec::new();
        let mut top_shapes = Vec::new();
        let mut top_instances = Vec::new();
        for &(name, module, x) in &placements_spec {
            let s_net = format!("top_s_{name}");
            top_nets.push(s_net.clone());
            top_pins.push(pin_msg(&s_net, "m1", x, 200, x + 200, 800));
            if module != "ok_cell" {
                top_shapes.push(shape_msg(
                    "poly",
                    "top_gate",
                    x + 4500,
                    -300,
                    x + 4780,
                    1300,
                ));
            }
            top_instances.push(Instance {
                name: name.to_string(),
                module: module.to_string(),
                connections: vec![Connection {
                    port: "s".to_string(),
                    net: s_net,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        let top_cell = CellMessage {
            name: "top".to_string(),
            body: Some(cell_body::Body::Geometry(Box::new(Geometry {
                shapes: top_shapes,
                placements: placements_spec
                    .iter()
                    .map(|&(name, cell, x)| Placement {
                        name: name.to_string(),
                        cell: cell.to_string(),
                        x,
                        y: 0,
                        ..Default::default()
                    })
                    .collect(),
                pins: top_pins,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let top_mod = Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: top_nets,
                instances: top_instances,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let library = Library {
            cells: vec![
                make_sub_cell("sub_b"),
                make_sub_cell("sub_c"),
                make_cell("ok_cell", None),
                make_cell("bad_b", Some("sub_b")),
                make_cell("bad_c", Some("sub_c")),
                top_cell,
            ],
            top: "top".to_string(),
            pdk: pdk.name.clone(),
            ..Default::default()
        };
        let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
        let package = Package {
            modules: vec![
                make_sub_mod("sub_b", "M_err_b"),
                make_sub_mod("sub_c", "M_err_c"),
                make_mod("ok_cell", None),
                make_mod("bad_b", Some("sub_b")),
                make_mod("bad_c", Some("sub_c")),
                top_mod,
            ],
            top: "top".to_string(),
            ..Default::default()
        };
        let prints = fingerprints(&tree).expect("fingerprints");
        let tested: HashSet<String> = (0..tree.cells().len())
            .filter(|&at| matches!(tree.name(at), "ok_cell" | "bad_b" | "bad_c"))
            .map(|at| prints[at].clone())
            .collect();
        let given = Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested,
            foreign: None,
            coverage: Coverage::Flat,
        };

        let expected = reference_report(&tree, &given, || Ok(Some(10.0)));
        REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
        let actual = report(&tree, &given, || Ok(Some(10.0)));
        let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
        assert_eq!(actual, expected, "{order_label}");
        let rep = actual.expect("reported error");
        assert!(
            rep.error.contains(want_fragment),
            "{order_label}: expected {want_fragment:?}, got {:?}",
            rep.error
        );
        // Measure `ok_cell` by itself once (for both X0 and X1), then fail
        // on the first failing child cell's own reading without measuring the
        // second failing child or reading the top cell.
        assert_eq!(stats.reconstructed, 2, "{order_label}");
        assert_eq!(stats.reads, 2, "{order_label}");
    }
}

/// When a parent ties two ports of a child together, non-parallel matched
/// resistors inside the child still keep separate inlets on their shared net
/// so `same wiring` reports their actual wire-resistance spread instead of
/// collapsing to 0 %.
#[test]
fn same_wiring_keeps_child_resistors_separate_when_parent_ties_ports() {
    use cell_rust_proto::ledare::{
        Cell as CellMessage, Geometry, Library, Pin as PinMessage, Placement, cell as cell_body,
    };
    use circuit_rust_proto::ledare::{
        Connection, Instance, Intent, MatchGroup, PdkResistor, Port, match_group,
    };

    let pdk = gf180_pdk();
    let res_rule = &pdk.layout.resistors[0];
    let res_class = &pdk.resistor_classes[0].name;
    let rdev = |name: &str, a: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: "mid".to_string(),
            body: "vss".to_string(),
            device_class: res_class.clone(),
            cell: res_rule.cell.clone(),
            width_nm: 1000,
            length_nm: 4000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "sub".to_string(),
        ports: ["p1", "p2", "mid", "vss"]
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p1".into(), "p2".into(), "mid".into(), "vss".into()],
            devices: vec![rdev("R0", "p1"), rdev("R1", "p2")],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["R0".into(), "R1".into()],
                    geometry: vec![match_group::Geometry::EQUAL_WIRING.into()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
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
        ports: ["vdd", "out", "vss"]
            .iter()
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vdd".into(), "out".into(), "vss".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![
                    conn("p1", "vdd"),
                    conn("p2", "vdd"),
                    conn("mid", "out"),
                    conn("vss", "vss"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    // R0 at x=0..1000 sits right next to the `out` pin; R1 at x=40000..41000
    // reaches the `out` pin through a long narrow m1 wire so their wiring
    // resistances on `mid` differ sharply.
    let child_shapes = vec![
        shape_msg(&res_rule.body, "", 0, 0, 1000, 4000),
        shape_msg(&res_rule.head, "p1", 0, -600, 1000, 0),
        shape_msg(&res_rule.head, "mid", 0, 4000, 1000, 4600),
        shape_msg("contact", "mid", 390, 4190, 610, 4410),
        shape_msg("m1", "mid", 0, 4000, 1000, 4600),
        shape_msg(&res_rule.body, "", 40000, 0, 41000, 4000),
        shape_msg(&res_rule.head, "p2", 40000, -600, 41000, 0),
        shape_msg(&res_rule.head, "mid", 40000, 4000, 41000, 4600),
        shape_msg("contact", "mid", 40390, 4190, 40610, 4410),
        shape_msg("m1", "mid", 1000, 4150, 41000, 4450),
    ];
    let child_cell = CellMessage {
        name: "sub".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: child_shapes,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = CellMessage {
        name: "top".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
            pins: vec![PinMessage {
                net: "out".to_string(),
                layer: "m1".to_string(),
                rect: buffa::MessageField::some(CellRect {
                    x0: 0,
                    y0: 4000,
                    x1: 1000,
                    y1: 4600,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![child_cell, top_cell],
        top: "top".to_string(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
    let package = Package {
        modules: vec![top_mod, child_mod],
        top: "top".to_string(),
        ..Default::default()
    };
    let given = Given {
        package: &package,
        pdk: &pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        foreign: None,
        coverage: Coverage::Flat,
    };
    let found = report(&tree, &given, || Ok(Some(10.0))).expect("matching report");
    let group = found
        .groups
        .iter()
        .find(|g| g.name == "X1/R0+R1")
        .expect("child matched group");
    let same_wiring = group
        .rules
        .iter()
        .find(|r| r.rule == "equal_wiring")
        .expect("same wiring rule");
    assert!(
        !same_wiring.passed,
        "R0 and R1 have grossly asymmetric m1 wiring on mid; same wiring must fail: {same_wiring:?}"
    );
    assert!(
        same_wiring.value.is_finite() && same_wiring.value > same_wiring.limit,
        "expected a finite spread above limit (not a disconnected member), got {same_wiring:?}"
    );
    assert!(
        same_wiring.detail.contains("out"),
        "expected same wiring detail to name net out, got {same_wiring:?}"
    );
}

/// A placed block's port that its parent joins to an internal net with
/// nothing else on it, no pin and no device outside the block, leaves the
/// same wiring of the block's group nothing to compare on it, as on an
/// unconnected port, rather than measure the members to the block's own
/// filler resistor (`RS`) on the port, near one member. Where the block's
/// own test checks the cell placed, the group's same wiring is that test's
/// measurement, to the filler, as the block's own cell has no pin on
/// `mid`: its shortfall the block's, in its names, the parent's net
/// unseen, and no network of the parent's built.
#[test]
fn same_wiring_of_a_placed_port_joined_by_nothing_outside_is_the_members_alone() {
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement};
    use circuit_rust_proto::ledare::{
        Connection, Instance, Intent, MatchGroup, PdkResistor, Port, match_group,
    };

    let pdk = gf180_pdk();
    let res_rule = &pdk.layout.resistors[0];
    let res_class = &pdk.resistor_classes[0].name;
    let rdev = |name: &str, a: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: "mid".to_string(),
            body: "vss".to_string(),
            device_class: res_class.clone(),
            cell: res_rule.cell.clone(),
            width_nm: 1000,
            length_nm: 4000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let ports = |names: &[&str]| {
        (names.iter())
            .map(|n| Port {
                name: (*n).to_string(),
                ..Default::default()
            })
            .collect()
    };
    let child_mod = Module {
        name: "sub".to_string(),
        ports: ports(&["p1", "p2", "mid", "vss"]),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p1".into(), "p2".into(), "mid".into(), "vss".into()],
            devices: vec![rdev("R0", "p1"), rdev("R1", "p2"), rdev("RS", "vss")],
            intents: vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["R0".into(), "R1".into()],
                    geometry: vec![match_group::Geometry::EQUAL_WIRING.into()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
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
        ports: ports(&["a", "b", "vss"]),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "n".into(), "vss".into()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "sub".to_string(),
                connections: vec![
                    conn("p1", "a"),
                    conn("p2", "b"),
                    conn("mid", "n"),
                    conn("vss", "vss"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    // R0 at x=0, R1 at x=40000 and the filler RS beside R1 at x=44000,
    // their `mid` heads joined by one m1 wire: to RS, R1 is near and R0 far.
    let mut child_shapes = Vec::new();
    for (x, a) in [(0, "p1"), (40000, "p2"), (44000, "vss")] {
        child_shapes.extend([
            shape_msg(&res_rule.body, "", x, 0, x + 1000, 4000),
            shape_msg(&res_rule.head, a, x, -600, x + 1000, 0),
            shape_msg(&res_rule.head, "mid", x, 4000, x + 1000, 4600),
            shape_msg("contact", "mid", x + 390, 4190, x + 610, 4410),
        ]);
    }
    child_shapes.push(shape_msg("m1", "mid", 0, 4150, 45000, 4450));
    let child_cell = CellMessage {
        name: "sub".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: child_shapes,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = CellMessage {
        name: "top".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "sub".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        cells: vec![child_cell, top_cell],
        top: "top".to_string(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid tree");
    let package = Package {
        modules: vec![top_mod, child_mod],
        top: "top".to_string(),
        ..Default::default()
    };
    let given = Given {
        package: &package,
        pdk: &pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        coverage: Coverage::Flat,
        foreign: None,
    };
    let found = report(&tree, &given, || Ok(Some(10.0))).expect("matching report");
    let group = (found.groups.iter())
        .find(|g| g.name == "X1/R0+R1")
        .expect("child matched group");
    let same_wiring = (group.rules.iter())
        .find(|r| r.rule == "equal_wiring")
        .expect("same wiring rule");
    assert!(
        same_wiring.passed && same_wiring.detail == "nothing but the members on n",
        "X1's mid is joined by nothing outside X1, so RS is no node: {same_wiring:?}"
    );
    assert_eq!(
        reference_report(&tree, &given, || Ok(Some(10.0))).as_ref(),
        Ok(&found)
    );

    // The block's own test checks the cell placed.
    let prints = fingerprints(&tree).unwrap();
    let sub = cell_at(&tree, "sub");
    let scope = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &["sub"]),
        &[index_of("sub", Some(("sub", &prints[sub])), &[])],
    )
    .unwrap();
    let sub_cells = subtree(&tree, sub).unwrap();
    let own = own_evidence(
        &sub_cells,
        &below(&package, "sub", &sub_cells),
        &pdk,
        &scope,
        "sub",
        Vec::new(),
    )
    .unwrap();
    let theirs = evidence_rule(&own, "", &["R0", "R1"], "equal_wiring");
    assert!(!theirs.passed, "{theirs:?}");
    assert!(
        (theirs.detail).starts_with("each member's wiring on mid to its other terminals"),
        "{theirs:?}"
    );
    let (tested, stats) = counted_report(
        &tree,
        &package,
        &pdk,
        HashSet::new(),
        Coverage::Scoped(Scoped {
            scope: &scope,
            target: label_of("top"),
            evidence: vec![own.clone()],
            inputs: Some(digested_inputs()),
        }),
    );
    let tested = tested.unwrap();
    let inherited = rule_of_group(&tested, "X1/R0+R1", "equal_wiring");
    assert_eq!(
        (
            inherited.value,
            inherited.passed,
            inherited.inner,
            &inherited.detail
        ),
        (
            theirs.value,
            false,
            true,
            &format!("{} (names of X1)", theirs.detail)
        )
    );
    assert_eq!(stats.networks, 0);
    let flat = Given {
        tested: [prints[sub].clone()].into(),
        ..given
    };
    assert_eq!(
        reference_report(&tree, &flat, || Ok(Some(10.0))),
        Ok(tested)
    );
}

/// A resistor `name` of gf180mcuD's first class, 1 by 4 um, from `a` to
/// `b`, its body on `vss`.
fn resistor_dev(pdk: &Pdk, name: &str, a: &str, b: &str) -> Device {
    use circuit_rust_proto::ledare::PdkResistor;
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            device_class: pdk.resistor_classes[0].name.clone(),
            cell: pdk.layout.resistors[0].cell.clone(),
            width_nm: 1000,
            length_nm: 4000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A resistor's strip drawn at `x`, its head of `a` below it and its head
/// of `b` above it, with a contact on `b`'s.
fn resistor_shapes(pdk: &Pdk, x: i64, a: &str, b: &str) -> Vec<cell_rust_proto::ledare::Shape> {
    let rule = &pdk.layout.resistors[0];
    vec![
        shape_msg(&rule.body, "", x, 0, x + 1000, 4000),
        shape_msg(&rule.head, a, x, -600, x + 1000, 0),
        shape_msg(&rule.head, b, x, 4000, x + 1000, 4600),
        shape_msg("contact", b, x + 390, 4190, x + 610, 4410),
    ]
}

/// A group of `members` that asks for the same wiring alone.
fn wiring_group(members: &[&str]) -> circuit_rust_proto::ledare::Intent {
    use circuit_rust_proto::ledare::{Intent, MatchGroup, match_group};
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: vec![match_group::Geometry::EQUAL_WIRING.into()],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The ports `names`.
fn ports_of(names: &[&str]) -> Vec<circuit_rust_proto::ledare::Port> {
    (names.iter())
        .map(|n| circuit_rust_proto::ledare::Port {
            name: n.to_string(),
            ..Default::default()
        })
        .collect()
}

/// An instance `name` of `module`, its ports on the nets of `connections`.
fn instance_of(
    name: &str,
    module: &str,
    connections: &[(&str, &str)],
) -> circuit_rust_proto::ledare::Instance {
    use circuit_rust_proto::ledare::{Connection, Instance};
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: (connections.iter())
            .map(|(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A pin of `net` on m1.
fn m1_pin(net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> cell_rust_proto::ledare::Pin {
    cell_rust_proto::ledare::Pin {
        net: net.to_string(),
        layer: "m1".to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A cell `name` of `shapes`, `placements` and `pins`.
fn cell_of(
    name: &str,
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    placements: Vec<cell_rust_proto::ledare::Placement>,
    pins: Vec<cell_rust_proto::ledare::Pin>,
) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(
            cell_rust_proto::ledare::Geometry {
                shapes,
                placements,
                pins,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// A placement `name` of `cell` at (x, 0).
fn placement_of(name: &str, cell: &str, x: i64) -> cell_rust_proto::ledare::Placement {
    cell_rust_proto::ledare::Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        ..Default::default()
    }
}

/// A module `name` of `ports`, `devices`, `instances` and `intents`, its
/// nets those that they name.
fn module_of(
    name: &str,
    ports: &[&str],
    devices: Vec<Device>,
    instances: Vec<circuit_rust_proto::ledare::Instance>,
    intents: Vec<circuit_rust_proto::ledare::Intent>,
) -> Module {
    Module {
        name: name.to_string(),
        ports: ports_of(ports),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The tree of `cells`, the last its top, on gf180mcuD.
fn tree_of(cells: Vec<CellMessage>) -> Tree {
    use cell_rust_proto::ledare::Library;
    let top = cells.last().expect("a top").name.clone();
    let library = Library {
        cells,
        top,
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("valid tree")
}

/// The index of `tree`'s cell `name`.
fn cell_at(tree: &Tree, name: &str) -> usize {
    (0..tree.cells().len())
        .find(|&k| tree.name(k) == name)
        .unwrap_or_else(|| panic!("no cell {name}"))
}

/// A report of `tree` and `package` with `tested` and `coverage`, and what
/// it counted of its work.
fn counted_report(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    tested: HashSet<String>,
    coverage: Coverage<'_>,
) -> (Result<MatchingReport, String>, ReportStats) {
    let given = Given {
        package,
        pdk,
        sizes: None,
        estimated: Vec::new(),
        tested,
        foreign: None,
        coverage,
    };
    REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
    let found = report(tree, &given, || Ok(Some(10.0)));
    let stats = REPORT_STATS.with(|s| s.borrow_mut().take().unwrap());
    (found, stats)
}

/// The rule `rule` of `found`'s group `group`.
fn rule_of_group(found: &MatchingReport, group: &str, rule: &str) -> MatchingRule {
    (found.groups.iter().find(|g| g.name == group))
        .and_then(|g| g.rules.iter().find(|r| r.rule == rule))
        .unwrap_or_else(|| panic!("no {group}: {rule}"))
        .clone()
}

/// The evidence's rule `rule` of its group of `path` and `members`.
fn evidence_rule<'e>(
    found: &'e Imported,
    path: &str,
    members: &[&str],
    rule: &str,
) -> &'e matching_evidence_rust_proto::ledare::MatchingRuleEvidence {
    (found.evidence.groups.iter())
        .find(|g| g.path == path && g.members == members)
        .and_then(|g| g.rules.iter().find(|r| r.rule == rule))
        .unwrap_or_else(|| panic!("no {path}/{members:?}: {rule}"))
}

/// What a sweep counts of a matching report, as counts.rs's `matching`
/// does by `matching_reading::shortfalls`: each measured group's rule that
/// falls short and isn't a placed block's own.
fn sweep_counted(found: &MatchingReport) -> Vec<String> {
    (found.groups.iter())
        .filter(|g| g.unchecked.is_empty())
        .flat_map(|g| {
            (g.rules.iter())
                .filter(|r| !r.passed && !r.inner)
                .map(move |r| format!("{}: {}", g.name, r.rule))
        })
        .collect()
}

/// A block, `arr`, whose port `top` its parent hides on a net of its own,
/// as an ADC hides its capacitor array's: R0 and R1, a group that asks for
/// the same wiring, RA and RB, another, and a filler, RS, each with its `b`
/// on `top`, along one m1 bar whose pin is by R0 (x = 0), RA at 10 um, RB
/// at 30 um, R1 at 40 um and RS at 44 um, so that both groups fall short by
/// themselves. The parent joins `top` to its net `n`, which has no pin, and
/// `n` to its own resistor RP's head 1 mm away by a narrow m1 wire.
fn hidden_port(pdk: &Pdk) -> (Tree, Package) {
    let mut shapes = Vec::new();
    for (x, a) in [
        (0, "a0"),
        (10_000, "a2"),
        (30_000, "a3"),
        (40_000, "a1"),
        (44_000, "vss"),
    ] {
        shapes.extend(resistor_shapes(pdk, x, a, "top"));
    }
    shapes.push(shape_msg("m1", "top", 0, 4150, 45_000, 4450));
    let arr = cell_of(
        "arr",
        shapes,
        Vec::new(),
        vec![m1_pin("top", 0, 4000, 1000, 4600)],
    );
    let arr_module = module_of(
        "arr",
        &["a0", "a1", "a2", "a3", "top", "vss"],
        vec![
            resistor_dev(pdk, "R0", "a0", "top"),
            resistor_dev(pdk, "R1", "a1", "top"),
            resistor_dev(pdk, "RA", "a2", "top"),
            resistor_dev(pdk, "RB", "a3", "top"),
            resistor_dev(pdk, "RS", "vss", "top"),
        ],
        Vec::new(),
        vec![wiring_group(&["R0", "R1"]), wiring_group(&["RA", "RB"])],
    );
    let mut top_shapes = resistor_shapes(pdk, -1_001_000, "pa", "n");
    top_shapes.push(shape_msg("m1", "n", -1_001_000, 4150, 1000, 4450));
    let top = cell_of(
        "top",
        top_shapes,
        vec![placement_of("X1", "arr", 0)],
        Vec::new(),
    );
    let top_module = module_of(
        "top",
        &["pa", "vss"],
        vec![resistor_dev(pdk, "RP", "pa", "n")],
        vec![instance_of(
            "X1",
            "arr",
            &[
                ("a0", "p0"),
                ("a1", "p1"),
                ("a2", "p2"),
                ("a3", "p3"),
                ("top", "n"),
                ("vss", "vss"),
            ],
        )],
        Vec::new(),
    );
    let package = Package {
        modules: vec![arr_module, top_module],
        top: "top".to_string(),
        ..Default::default()
    };
    (tree_of(vec![arr, top]), package)
}

/// A block's port that its parent hides on a net without a pin and joins,
/// 1 mm away, to a device of its own: where the block's own test checks the
/// cell placed, each group's same wiring is the block's own measurement to
/// its pin, its shortfall the block's, in the block's names, which the
/// report labels, and the parent builds no wiring's network, given the
/// block's evidence, or the block's alone, made again; where none does,
/// the parent measures it to its own device alone, the block's filler and
/// other group no node, and the long wire, common to every member, hides
/// the block's shortfall, as the rule can't see a parent's common wire
/// (decisions/signoff.md, "A matched group from moderate up asks for the
/// same wiring, ..."). The reference evaluator agrees with both.
#[test]
fn a_hidden_port_s_wiring_is_the_tested_block_s_and_measured_outside_an_untested_one() {
    let pdk = gf180_pdk();
    let (tree, package) = hidden_port(&pdk);
    let prints = fingerprints(&tree).unwrap();
    let arr = cell_at(&tree, "arr");
    let scope = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &["arr"]),
        &[index_of("arr", Some(("arr", &prints[arr])), &[])],
    )
    .unwrap();
    let arr_cells = subtree(&tree, arr).unwrap();
    let own = own_evidence(
        &arr_cells,
        &below(&package, "arr", &arr_cells),
        &pdk,
        &scope,
        "arr",
        Vec::new(),
    )
    .unwrap();
    let scoped = |evidence: Vec<Imported>| {
        Coverage::Scoped(Scoped {
            scope: &scope,
            target: label_of("top"),
            evidence,
            inputs: Some(digested_inputs()),
        })
    };
    let tested: HashSet<String> = [prints[arr].clone()].into();
    let none = HashSet::new;
    let (imported, imported_stats) =
        counted_report(&tree, &package, &pdk, none(), scoped(vec![own.clone()]));
    let (again, again_stats) = counted_report(&tree, &package, &pdk, none(), scoped(Vec::new()));
    let (flat, flat_stats) = counted_report(&tree, &package, &pdk, tested.clone(), Coverage::Flat);
    let (untested, untested_stats) = counted_report(&tree, &package, &pdk, none(), Coverage::Flat);
    let (imported, untested) = (imported.unwrap(), untested.unwrap());
    assert_eq!(Ok(&imported), again.as_ref());
    assert_eq!(Ok(&imported), flat.as_ref());
    // No wiring's network of the parent's, and nothing read, given the
    // evidence, as nothing of the parent's reaches the block; the block's
    // alone, made again.
    assert_eq!(
        imported_stats,
        ReportStats {
            placements: 1,
            untouched: 1,
            ..Default::default()
        }
    );
    let made = ReportStats {
        reads: 1,
        reconstructed: 1,
        networks: 1,
        placements: 1,
        untouched: 1,
        ..Default::default()
    };
    assert_eq!((again_stats, flat_stats), (made.clone(), made));
    assert_eq!(
        untested_stats,
        ReportStats {
            reads: 1,
            reconstructed: 0,
            networks: 1,
            frames: 0,
            ..Default::default()
        }
    );
    for (group, members) in [("X1/R0+R1", ["R0", "R1"]), ("X1/RA+RB", ["RA", "RB"])] {
        // The block's own, to its pin, in its names.
        let theirs = evidence_rule(&own, "", &members, "equal_wiring");
        assert!(!theirs.passed && theirs.value > 10.0, "{group}: {theirs:?}");
        assert!(
            (theirs.detail).starts_with("each member's wiring on top to its pin"),
            "{group}: {theirs:?}"
        );
        let found = rule_of_group(&imported, group, "equal_wiring");
        assert_eq!(
            (found.value, found.passed, found.inner, &found.detail),
            (
                theirs.value,
                false,
                true,
                &format!("{} (names of X1)", theirs.detail)
            ),
            "{group}"
        );
        // Measured in the parent, to RP alone, the long wire common.
        let here = rule_of_group(&untested, group, "equal_wiring");
        assert!(
            here.passed && !here.inner && here.value < theirs.value / 3.0,
            "{group}: {here:?}"
        );
        assert!(
            (here.detail).starts_with("each member's wiring on n to its other terminals"),
            "{group}: {here:?}"
        );
    }
    // The sweep counts neither: the block's own shortfalls, and none here.
    assert!(sweep_counted(&imported).is_empty());
    assert!(sweep_counted(&untested).is_empty());
    let given = |tested: HashSet<String>| Given {
        package: &package,
        pdk: &pdk,
        sizes: None,
        estimated: Vec::new(),
        tested,
        foreign: None,
        coverage: Coverage::Flat,
    };
    let poly = || Ok(Some(10.0));
    assert_eq!(reference_report(&tree, &given(tested), poly), Ok(imported));
    assert_eq!(reference_report(&tree, &given(none()), poly), Ok(untested));
}

/// A parent that places `copies` of `three_levels`' leaf, each 60 um
/// apart, and a digital block of 40 NMOS transistors without groups beside
/// them, `dig`, every transistor's source on its rail `vss`, and joins the
/// leaves' `s` and `dig`'s `vss` to its own `vss` by an m1 rail along them,
/// with its pin at the rail's left end.
fn shared_supply(contact_cut: &str, copies: usize) -> (Tree, Package) {
    let (leaf, leaf_module) = leaf_of(contact_cut);
    let mut shapes = Vec::new();
    let mut devices = Vec::new();
    for k in 0..40i64 {
        let x = k * 2000;
        let (g, d) = (format!("g{k}"), format!("d{k}"));
        shapes.extend([
            shape_msg("diff", "vss", x, 0, x + 500, 1000),
            shape_msg("diff", "", x + 500, 0, x + 780, 1000),
            shape_msg("diff", &d, x + 780, 0, x + 1280, 1000),
            shape_msg("poly", &g, x + 500, -300, x + 780, 1300),
            shape_msg(contact_cut, "vss", x + 140, 390, x + 360, 610),
        ]);
        devices.push(mosfet_dev(&format!("M{k}"), &g, "vss", &d, false, 1));
    }
    shapes.push(shape_msg("nplus", "", -100, -100, 80_000, 1100));
    shapes.push(shape_msg("m1", "vss", 0, 200, 79_000, 800));
    let dig = cell_of(
        "dig",
        shapes,
        Vec::new(),
        vec![m1_pin("vss", 0, 200, 200, 800)],
    );
    let dig_module = module_of("dig", &["vss"], devices, Vec::new(), Vec::new());
    let mut placements = vec![placement_of("XDIG", "dig", -100_000)];
    let mut instances = vec![instance_of("XDIG", "dig", &[("vss", "vss")])];
    for k in 0..copies {
        let name = format!("XA{k}");
        placements.push(placement_of(&name, "leaf", k as i64 * 60_000));
        instances.push(instance_of(&name, "leaf", &[("s", "vss")]));
    }
    let right = copies as i64 * 60_000;
    let top = cell_of(
        "top",
        vec![shape_msg("m1", "vss", -100_000, 200, right, 800)],
        placements,
        vec![m1_pin("vss", -100_000, 200, -99_800, 800)],
    );
    let top_module = module_of("top", &["vss"], Vec::new(), instances, Vec::new());
    let package = Package {
        modules: vec![leaf_module, dig_module, top_module],
        top: "top".to_string(),
        ..Default::default()
    };
    (tree_of(vec![leaf, dig, top]), package)
}

/// A tested analog block placed once and ten times beside a digital block
/// on the parent's `vss`, which the analog block's group's sources share:
/// given the blocks' evidence, the parent builds no wiring's network, of
/// `vss` or any net, and measures no block again, every copy's same wiring
/// the analog block's own, to its pin; made again, the analog block's
/// alone is measured, once, and its wiring alone meshed; where no test
/// checks the analog block, the parent meshes its `vss`, the digital
/// block's sources and all, and measures each copy to its pin.
#[test]
fn a_tested_block_sharing_a_supply_with_a_digital_sibling_builds_no_network() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    for copies in [1, 10] {
        let (tree, package) = shared_supply(&cut, copies);
        let prints = fingerprints(&tree).unwrap();
        let (leaf, dig) = (cell_at(&tree, "leaf"), cell_at(&tree, "dig"));
        let scope = Scope::of(
            "gf180mcuD",
            &index_of("top", Some(("top", &prints[0])), &["dig", "leaf"]),
            &[
                index_of("leaf", Some(("leaf", &prints[leaf])), &[]),
                index_of("dig", Some(("dig", &prints[dig])), &[]),
            ],
        )
        .unwrap();
        let evidence = |at: usize, name: &str| {
            let cells = subtree(&tree, at).unwrap();
            own_evidence(
                &cells,
                &below(&package, name, &cells),
                &pdk,
                &scope,
                name,
                Vec::new(),
            )
            .unwrap()
        };
        let (leaf_evidence, dig_evidence) = (evidence(leaf, "leaf"), evidence(dig, "dig"));
        let scoped = |evidence: Vec<Imported>| {
            Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("top"),
                evidence,
                inputs: Some(digested_inputs()),
            })
        };
        let none = HashSet::new;
        let (imported, imported_stats) = counted_report(
            &tree,
            &package,
            &pdk,
            none(),
            scoped(vec![leaf_evidence.clone(), dig_evidence]),
        );
        let (again, again_stats) =
            counted_report(&tree, &package, &pdk, none(), scoped(Vec::new()));
        let (untested, untested_stats) =
            counted_report(&tree, &package, &pdk, none(), Coverage::Flat);
        let (imported, untested) = (imported.unwrap(), untested.unwrap());
        let case = format!("copies={copies}");
        assert_eq!(Ok(&imported), again.as_ref(), "{case}");
        // The parent's `vss` rail crosses every copy's gates, so each
        // copy's metal rules are measured again along its frame, of the
        // leaf read by itself once; the digital block, which nothing
        // measures, isn't read.
        let canonical = vec!["leaf".to_string()];
        assert_eq!(
            imported_stats,
            ReportStats {
                frames: copies,
                placements: copies,
                canonical: canonical.clone(),
                ..Default::default()
            },
            "{case}"
        );
        assert_eq!(
            again_stats,
            ReportStats {
                reads: 1,
                reconstructed: 1,
                networks: 1,
                frames: copies,
                placements: copies,
                canonical,
                ..Default::default()
            },
            "{case}"
        );
        assert_eq!(
            untested_stats,
            ReportStats {
                reads: 1,
                reconstructed: 0,
                networks: 1,
                frames: 0,
                ..Default::default()
            },
            "{case}"
        );
        assert_eq!(imported.groups.len(), copies, "{case}");
        let theirs = evidence_rule(&leaf_evidence, "", &["M0", "M1"], "equal_wiring");
        for k in 0..copies {
            let group = format!("XA{k}/M0+M1");
            let found = rule_of_group(&imported, &group, "equal_wiring");
            assert_eq!(
                (found.value, found.passed, found.inner, &found.detail),
                (
                    theirs.value,
                    theirs.passed,
                    !theirs.passed,
                    &format!("{} (names of XA{k})", theirs.detail)
                ),
                "{case}: {group}"
            );
            let here = rule_of_group(&untested, &group, "equal_wiring");
            assert!(
                (here.detail).starts_with("each member's wiring on vss to its pin") && !here.inner,
                "{case}: {group}: {here:?}"
            );
        }
    }
}

/// A sweep's point: a parent that places `child`, a leaf of `leaf_drawn`'s
/// drawn `apart`, at XA, its `s` on the parent's `s`, whose pin is by the
/// leaf's; with the scope of its target, whose direct child is the leaf's
/// target, by the leaf's name, and the leaf's evidence.
fn sweep_point(
    contact_cut: &str,
    pdk: &Pdk,
    child: &str,
    apart: i64,
) -> (Tree, Package, Scope, Imported) {
    let (leaf, leaf_module) = leaf_drawn(contact_cut, child, apart);
    let top = cell_of(
        "top",
        Vec::new(),
        vec![placement_of("XA", child, 0)],
        vec![m1_pin("s", 0, 200, 200, 800)],
    );
    let top_module = module_of(
        "top",
        &["s"],
        Vec::new(),
        vec![instance_of("XA", child, &[("s", "s")])],
        Vec::new(),
    );
    let package = Package {
        modules: vec![leaf_module, top_module],
        top: "top".to_string(),
        ..Default::default()
    };
    let tree = tree_of(vec![leaf, top]);
    let prints = fingerprints(&tree).unwrap();
    let at = cell_at(&tree, child);
    let scope = Scope::of(
        "gf180mcuD",
        &index_of("top", Some(("top", &prints[0])), &[child]),
        &[index_of(child, Some((child, &prints[at])), &[])],
    )
    .unwrap();
    let cells = subtree(&tree, at).unwrap();
    let own = own_evidence(
        &cells,
        &below(&package, child, &cells),
        pdk,
        &scope,
        child,
        Vec::new(),
    )
    .unwrap();
    (tree, package, scope, own)
}

/// A sweep's points, each a parent that places a variant of the child that
/// the sweep declares, a target with its own evidence, as `ledare_sweep`
/// makes them: each point's same wiring is its own variant's, the block at
/// its own parameters' or the variant's drawn 40 um apart, and its
/// shortfall the variant's, which the sweep doesn't count; where a point's
/// child is told to no report as tested, as a direct caller's, the parent
/// measures it to its own pin and the sweep counts its shortfall.
#[test]
fn a_sweep_s_points_inherit_their_own_child_variants_same_wiring() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let mut values = Vec::new();
    for (child, apart) in [("leaf", 25_000), ("leaf_far", 40_000)] {
        let (tree, package, scope, own) = sweep_point(&cut, &pdk, child, apart);
        let (found, stats) = counted_report(
            &tree,
            &package,
            &pdk,
            HashSet::new(),
            Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("top"),
                evidence: vec![own.clone()],
                inputs: Some(digested_inputs()),
            }),
        );
        let found = found.unwrap();
        assert_eq!(stats.networks, 0, "{child}");
        let theirs = evidence_rule(&own, "", &["M0", "M1"], "equal_wiring");
        let inherited = rule_of_group(&found, "XA/M0+M1", "equal_wiring");
        assert_eq!(
            (inherited.value, inherited.passed, inherited.inner),
            (theirs.value, false, true),
            "{child}"
        );
        values.push(theirs.value);
        let counted = sweep_counted(&found);
        assert!(
            !counted.iter().any(|item| item.ends_with("equal_wiring")),
            "{child}: {counted:?}"
        );
        let (measured, measured_stats) =
            counted_report(&tree, &package, &pdk, HashSet::new(), Coverage::Flat);
        let measured = measured.unwrap();
        assert_eq!(measured_stats.networks, 1, "{child}");
        let here = rule_of_group(&measured, "XA/M0+M1", "equal_wiring");
        assert!(
            !here.passed && !here.inner && here.detail.starts_with("each member's wiring on s"),
            "{child}: {here:?}"
        );
        assert!(
            sweep_counted(&measured).contains(&"XA/M0+M1: equal_wiring".to_string()),
            "{child}"
        );
    }
    assert!(values[1] > values[0], "{values:?}");
}

/// A cell drawn elsewhere, which the same wiring's network can't read
/// flat, refuses the wiring only where a group that the report measures
/// asks for it: where every group that asks for it is a tested block's,
/// whose same wiring is its own, the parent builds no network and
/// measures the rest; where the block is untested, its group's wiring is
/// measured in the parent, and refused.
#[test]
fn a_cell_drawn_elsewhere_refuses_the_wiring_only_where_the_parent_measures_it() {
    use cell_rust_proto::ledare::ExternalGds;
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (leaf, leaf_module) = leaf_of(&cut);
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell_body::Body::ExternalGds(Box::new(ExternalGds {
            gds: b"gds".to_vec(),
            cell: "ext".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = cell_of(
        "top",
        Vec::new(),
        vec![
            placement_of("XA", "leaf", 0),
            placement_of("XE", "ext", 100_000),
        ],
        vec![m1_pin("s", 0, 200, 200, 800)],
    );
    let top_module = module_of(
        "top",
        &["s"],
        Vec::new(),
        vec![
            instance_of("XA", "leaf", &[("s", "s")]),
            instance_of("XE", "ext", &[]),
        ],
        Vec::new(),
    );
    let package = Package {
        modules: vec![
            leaf_module,
            module_of("ext", &[], Vec::new(), Vec::new(), Vec::new()),
            top_module,
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let tree = tree_of(vec![leaf, external, top]);
    let prints = fingerprints(&tree).unwrap();
    let tested: HashSet<String> = [prints[cell_at(&tree, "leaf")].clone()].into();
    let (found, stats) = counted_report(&tree, &package, &pdk, tested, Coverage::Flat);
    let found = found.unwrap();
    assert!(found.error.is_empty(), "{}", found.error);
    assert_eq!(stats.networks, 1, "the leaf's own, by itself");
    assert!(rule_of_group(&found, "XA/M0+M1", "equal_wiring").inner);
    let (refused, _) = counted_report(&tree, &package, &pdk, HashSet::new(), Coverage::Flat);
    let refused = refused.unwrap();
    assert!(
        refused.error.contains("drawn elsewhere"),
        "{}",
        refused.error
    );
}

#[path = "report_frames_tests.rs"]
mod frames;

#[path = "report_contract_tests.rs"]
mod contract;

#[path = "report_interference_tests.rs"]
mod interference;
