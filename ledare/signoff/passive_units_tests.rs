// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of strips and plates made up for them: a resistor's strip,
//! its heads' cuts and its terminal a's side, a pool of dummies, a turned
//! plate, the problems in the Python's words and order, and the work that
//! many strips' cuts cost. passive_units_test holds the rest, through the
//! binding, on cells that the layout draws.

use circuit_rust_proto::ledare::{Device, Module, Netlist};
use pdk_rust_proto::ledare::{CapacitorLayout, Cut, ResistorLayout};

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, rect: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.to_owned(),
        rect,
        net: net.to_owned(),
    }
}

fn rules() -> LayoutRules {
    LayoutRules {
        cuts: vec![
            Cut {
                name: "licon".to_owned(),
                below: vec!["poly".to_owned()],
                above: "li".to_owned(),
                ..Default::default()
            },
            Cut {
                name: "via".to_owned(),
                below: vec!["li".to_owned()],
                above: "met1".to_owned(),
                ..Default::default()
            },
        ],
        resistors: vec![ResistorLayout {
            body: "rpoly".to_owned(),
            head: "poly".to_owned(),
            ..Default::default()
        }],
        capacitors: vec![CapacitorLayout {
            plate: "capm".to_owned(),
            bottom: "met1".to_owned(),
            plate_cut: "via".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str, width: i64, length: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: width,
            length_nm: length,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor(name: &str, a: &str, b: &str, width: i64, length: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: width,
            length_nm: length,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(devices: Vec<Device>) -> Package {
    Package {
        top: "cell".to_owned(),
        modules: vec![Module {
            name: "cell".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A strip along y at `x`, 1 um wide and 4 um long, its lower head on
/// `a`'s net and its upper on `b`'s, with `cuts` cuts in each head.
fn strip(x: i64, a: &str, b: &str, cuts: i64) -> Vec<Shape> {
    let mut shapes = vec![
        shape("rpoly", rect(x, 0, x + 1000, 4000), ""),
        shape("poly", rect(x, -500, x + 1000, 0), a),
        shape("poly", rect(x, 4000, x + 1000, 4500), b),
    ];
    for k in 0..cuts {
        let at = x + 100 + k * 200;
        shapes.push(shape("licon", rect(at, -400, at + 100, -300), a));
        shapes.push(shape("licon", rect(at, 4100, at + 100, 4200), b));
    }
    shapes
}

fn placed(shapes: Vec<Shape>) -> Vec<Placed> {
    vec![Placed {
        name: "cell".to_owned(),
        shapes,
        ..Default::default()
    }]
}

#[test]
fn a_resistors_strip_its_cuts_and_its_side() {
    let circuit = package(vec![resistor("R1", "b", "a", 1000, 4000)]);
    let found = units(
        "cell",
        &placed(strip(0, "a", "b", 2)),
        &[],
        &circuit,
        &rules(),
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    let unit = &found[0];
    assert_eq!((unit.device.as_str(), unit.kind), ("R1", Kind::Resistor));
    assert_eq!(unit.direction, Some(Direction::Y));
    // R1's a is the upper head's net.
    assert_eq!(unit.a_side, Some("top"));
    assert_eq!(unit.contacts, [2, 2]);
    assert_eq!(
        (unit.head.as_str(), unit.well, unit.region),
        ("poly", Within::Out, None)
    );
    assert!(!unit.dummy);
}

/// Dummies of one net and size are a pool, which its first by name stands
/// for, and its units count together.
#[test]
fn a_pool_of_dummies() {
    let circuit = package(vec![
        resistor("RD2", "x", "x", 1000, 4000),
        resistor("RD1", "x", "x", 1000, 4000),
    ]);
    let mut shapes = strip(0, "x", "x", 0);
    shapes.extend(strip(5000, "x", "x", 0));
    let found = units("cell", &placed(shapes), &[], &circuit, &rules()).unwrap();
    let devices: Vec<&str> = found.iter().map(|u| u.device.as_str()).collect();
    assert_eq!(devices, ["RD1", "RD1"]);
    assert!(found.iter().all(|u| u.dummy && u.a_side.is_none()));
}

/// A plate whose turn the cell records is read across, its width along y,
/// and the conductors above it are its cut's and those above.
#[test]
fn a_turned_plate() {
    let circuit = package(vec![capacitor("C1", "top", "bot", 2000, 1000)]);
    let plate = rect(0, 0, 1000, 2000);
    let shapes = vec![
        shape("capm", plate, "top"),
        shape("met1", rect(-500, -500, 1500, 2500), "bot"),
    ];
    let mut at = placed(shapes);
    at[0].recorded = vec![(plate, "C1".to_owned())];
    let found = units("cell", &at, &[], &circuit, &rules()).unwrap();
    assert_eq!(found[0].device, "C1");
    assert_eq!(found[0].over, Some(vec!["met1".to_owned()]));
    // A record that names another device than the plate is read as.
    at[0].recorded = vec![(plate, "C2".to_owned())];
    let error = units("cell", &at, &[], &circuit, &rules()).unwrap_err();
    assert_eq!(
        error.problems,
        [
            "cell: top plate at (0, 0)-(1, 2) um is C2's, as the cell records its turn, but is \
             read as C1's, of another size in its own frame",
            "cell: C1 has 1 unit in the schematic but 0 in the cell",
        ]
    );
}

#[test]
fn problems_in_the_pythons_words_and_order() {
    let circuit = package(vec![
        resistor("R1", "a", "b", 1000, 4000),
        resistor("R2", "a", "b", 1000, 4000),
        resistor("R3", "c", "d", 1000, 4000),
    ]);
    let mut shapes = strip(0, "a", "b", 0);
    shapes.extend(strip(5000, "e", "f", 0));
    let mut at = placed(shapes);
    at.push(Placed {
        path: "X1".to_owned(),
        name: "gone".to_owned(),
        ..Default::default()
    });
    let error = units("top", &at, &[], &circuit, &rules()).unwrap_err();
    assert_eq!(
        error.problems,
        [
            "cell: resistor body at (0, 0)-(1, 4) um (between a and b) is R1 or R2, which are \
             on the same nets: the units of parallel resistors can't be told apart",
            "cell: resistor body at (5, 0)-(6, 4) um (between e and f) is no resistor of the \
             module",
            "cell: R1 has 1 unit in the schematic but 0 in the cell",
            "cell: R2 has 1 unit in the schematic but 0 in the cell",
            "cell: R3 has 1 unit in the schematic but 0 in the cell",
            "X1 (gone): the circuit has no module gone",
        ]
    );
    assert!(error.words().starts_with(
        "top: its passives aren't the schematic's resistors and capacitors:\n  cell: resistor"
    ));
}

/// A thousand strips side by side, each with a cut in each head: each
/// cut is held to the heads that start before it ends alone, where the
/// Python held every shape to every head.
#[test]
fn each_cut_is_held_to_the_heads_near_it() {
    let n = 1000;
    let devices: Vec<Device> = (0..n)
        .map(|i| {
            resistor(
                &format!("R{i}"),
                &format!("a{i}"),
                &format!("b{i}"),
                1000,
                4000,
            )
        })
        .collect();
    let shapes: Vec<Shape> = (0..n)
        .flat_map(|i| strip(i * 2000, &format!("a{i}"), &format!("b{i}"), 1))
        .collect();
    COUNT.with(|c| c.set(0));
    let found = units("cell", &placed(shapes), &[], &package(devices), &rules()).unwrap();
    assert_eq!(found.len(), n as usize);
    assert!(found.iter().all(|u| u.contacts == [1, 1]));
    let read = COUNT.with(std::cell::Cell::get);
    // Each head reads the two cuts that start within its x, its own and
    // the other head's, and the first beyond it, but the last strip's,
    // where the Python held each of the cell's 5,000 shapes to each head,
    // ten million.
    assert_eq!(read, 6 * n as usize - 2);
}

/// A thousand strips, each its own resistor's, and a thousand dummies of
/// one net, each its own size: each unit looks its devices up once, by
/// its nets and then by its size, where the Python held each to every
/// resistor of the module, a million each.
#[test]
fn each_unit_reads_its_own_devices() {
    let n = 1000;
    let mut devices: Vec<Device> = (0..n)
        .map(|i| {
            resistor(
                &format!("R{i}"),
                &format!("a{i}"),
                &format!("b{i}"),
                1000,
                4000,
            )
        })
        .collect();
    let mut shapes: Vec<Shape> = (0..n)
        .flat_map(|i| strip(i * 2000, &format!("a{i}"), &format!("b{i}"), 0))
        .collect();
    for i in 0..n {
        let (x, w) = (10_000_000 + i * 5000, 1000 + 10 * i);
        devices.push(resistor(&format!("D{i}"), "vss", "vss", w, 4000));
        shapes.extend([
            shape("rpoly", rect(x, 0, x + w, 4000), ""),
            shape("poly", rect(x, -500, x + w, 0), "vss"),
            shape("poly", rect(x, 4000, x + w, 4500), "vss"),
        ]);
    }
    LOOKED.with(|c| c.set(0));
    let found = units("cell", &placed(shapes), &[], &package(devices), &rules()).unwrap();
    assert_eq!(found.len(), 2 * n as usize);
    assert_eq!(found[n as usize + 7].device, "D7");
    assert!(found[n as usize..].iter().all(|u| u.dummy));
    assert_eq!(LOOKED.with(std::cell::Cell::get), 2 * n as usize);
}

/// Layout rules that can't be read are refused where the first placed
/// cell whose module the circuit has is read, as the Python's
/// `passive_shapes` refused them; a cell without one before it is a
/// problem all the same, and alone it is the error.
#[test]
fn unread_rules_are_refused_where_a_cell_is_read() {
    let gone = Placed {
        path: "X1".to_owned(),
        name: "gone".to_owned(),
        ..Default::default()
    };
    let circuit = package(vec![resistor("R1", "a", "b", 1000, 4000)]);
    let alone = units_of("top", std::slice::from_ref(&gone), &[], &circuit, None);
    match alone {
        Err(Refused::Units(error)) => {
            assert_eq!(
                error.problems,
                ["X1 (gone): the circuit has no module gone"]
            );
        }
        other => panic!("{other:?}"),
    }
    let mut both = vec![gone];
    both.extend(placed(strip(0, "a", "b", 1)));
    assert_eq!(
        units_of("top", &both, &[], &circuit, None),
        Err(Refused::Rules)
    );
}

/// A strip whose sides pass 64 bits is read in 128, as Python's ints read
/// it: the one resistor on its nets, whatever its size, as the base read
/// it.
#[test]
fn a_strip_past_64_bits() {
    let (x0, x1) = (i64::MIN + 10, i64::MAX - 11);
    let shapes = vec![
        shape("rpoly", rect(x0, 0, x1, 4000), ""),
        shape("poly", rect(x0, -500, x1, 0), "a"),
        shape("poly", rect(x0, 4000, x1, 4500), "b"),
    ];
    let circuit = package(vec![resistor("R1", "a", "b", 1000, 4000)]);
    let found = units("top", &placed(shapes), &[], &circuit, &rules()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].body.x0, x0);
}

/// `units_with_modules` and `units_of_with_modules` match `units` /
/// `units_of` across duplicate module names (last-wins), unplaced modules,
/// missing modules, unread rules and unit errors.
#[test]
fn units_with_modules_matches_package_lookup_including_duplicates_and_errors() {
    let mut pkg = package(vec![resistor("R1", "a", "b", 1000, 4000)]);
    // Insert a wrong decoy with the same name before the real module, plus
    // extra unplaced modules.
    let decoy = Module {
        name: "cell".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![resistor("R_DECOY", "x", "y", 1000, 4000)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    pkg.modules.insert(0, decoy);
    pkg.modules.push(Module {
        name: "unused".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![capacitor("C_UNUSED", "top", "bot", 2000, 1000)],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let by_name: HashMap<&str, &Module> =
        pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect();
    let at = placed(strip(0, "a", "b", 1));
    assert_eq!(
        units_with_modules("cell", &at, &[], &by_name, &rules()),
        units("cell", &at, &[], &pkg, &rules())
    );
    assert_eq!(
        units_of_with_modules("cell", &at, &[], &by_name, None),
        units_of("cell", &at, &[], &pkg, None)
    );
    // Missing module error matches too.
    let gone = vec![Placed {
        path: "X1".to_owned(),
        name: "gone".to_owned(),
        ..Default::default()
    }];
    assert_eq!(
        units_with_modules("top", &gone, &[], &by_name, &rules()),
        units("top", &gone, &[], &pkg, &rules())
    );
}

/// A plate of `top` over a bottom plate of `bottom`, at `x`, 1 um by 2 um.
fn plate(x: i64, top: &str, bottom: &str) -> Vec<Shape> {
    vec![
        shape("capm", rect(x, 0, x + 1000, 2000), top),
        shape("met1", rect(x - 500, -500, x + 1500, 2500), bottom),
    ]
}

/// The problems of the units of `devices`, two plates from top to bot.
fn parallel_problems(devices: Vec<Device>) -> Vec<String> {
    let mut shapes = plate(0, "top", "bot");
    shapes.extend(plate(5000, "top", "bot"));
    units("cell", &placed(shapes), &[], &package(devices), &rules())
        .unwrap_err()
        .problems
}

#[test]
fn parallel_capacitors_of_one_cell_and_size_are_refused_with_what_to_write() {
    // Of one cell and size: written as one capacitor, which a layout may
    // draw in several subcells and fill exclusions.
    assert_eq!(
        parallel_problems(vec![
            capacitor("C1", "top", "bot", 1000, 2000),
            capacitor("C2", "top", "bot", 1000, 2000),
        ])[0],
        "cell: top plate at (0, 0)-(1, 2) um (from top to bot) is C1 or C2, which are on the \
         same nets: the units of parallel capacitors can't be told apart; they are of one cell \
         and size, so write one capacitor with their multipliers' sum, which a layout may draw \
         in several subcells and fill exclusions, unless an intent needs the two apart"
    );
    // Of two sizes: refused without the advice.
    assert_eq!(
        parallel_problems(vec![
            capacitor("C1", "top", "bot", 1000, 2000),
            capacitor("C2", "top", "bot", 2000, 2000),
        ])[0],
        "cell: top plate at (0, 0)-(1, 2) um (from top to bot) is C1 or C2, which are on the \
         same nets: the units of parallel capacitors can't be told apart"
    );
    // Of two cells: refused without the advice.
    let mut other = capacitor("C2", "top", "bot", 1000, 2000);
    if let Some(device::Kind::PdkCapacitor(c)) = &mut other.kind {
        c.cell = "other".to_owned();
    }
    assert_eq!(
        parallel_problems(vec![capacitor("C1", "top", "bot", 1000, 2000), other])[0],
        "cell: top plate at (0, 0)-(1, 2) um (from top to bot) is C1 or C2, which are on the \
         same nets: the units of parallel capacitors can't be told apart"
    );
    // Back to back: two devices, each recognised.
    let circuit = package(vec![
        capacitor("C1", "top", "bot", 1000, 2000),
        capacitor("C2", "bot", "top", 1000, 2000),
    ]);
    let mut shapes = plate(0, "top", "bot");
    shapes.extend(plate(5000, "bot", "top"));
    let found = units("cell", &placed(shapes), &[], &circuit, &rules()).unwrap();
    let devices: Vec<&str> = found.iter().map(|u| u.device.as_str()).collect();
    assert_eq!(devices, ["C1", "C2"]);
}
