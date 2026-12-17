// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of strips and plates made up for them: a resistor's strip,
//! its heads' cuts and its terminal a's side, a pool of dummies, a turned
//! plate, the problems in the Python's words and order, and the work that
//! many strips' cuts cost; and units that their cell records, each held to
//! its device, the record to its units, and the work that many recorded
//! units in parallel cost. passive_units_test holds the rest, through the
//! binding, on cells that the layout draws.

use circuit_rust_proto::ledare::{Device, Module, Netlist};
use pdk_rust_proto::ledare::{CapacitorLayout, Cut, Marker, ResistorLayout, marker};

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
    at[0].turned = vec![(plate, "C1".to_owned())];
    let found = units("cell", &at, &[], &circuit, &rules()).unwrap();
    assert_eq!(found[0].device, "C1");
    assert_eq!(found[0].over, Some(vec!["met1".to_owned()]));
    // A record that names another device than the plate is read as.
    at[0].turned = vec![(plate, "C2".to_owned())];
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

/// The body of `strip(x, ...)`.
fn body(x: i64) -> Rect {
    rect(x, 0, x + 1000, 4000)
}

/// The top plate of `plate(x, ...)`.
fn top(x: i64) -> Rect {
    rect(x, 0, x + 1000, 2000)
}

/// `device` of `multiplier` units.
fn times(mut device: Device, multiplier: i32) -> Device {
    match &mut device.kind {
        Some(device::Kind::PdkResistor(r)) => r.multiplier = multiplier,
        Some(device::Kind::PdkCapacitor(c)) => c.multiplier = multiplier,
        _ => unreachable!("a passive"),
    }
    device
}

/// `device` of the class whose cell is `cell`.
fn of_cell(mut device: Device, cell: &str) -> Device {
    match &mut device.kind {
        Some(device::Kind::PdkResistor(r)) => r.cell = cell.to_owned(),
        Some(device::Kind::PdkCapacitor(c)) => c.cell = cell.to_owned(),
        _ => unreachable!("a passive"),
    }
    device
}

/// The cell of `shapes`, which records `passives`, each a rectangle and its
/// device.
fn recorded(shapes: Vec<Shape>, passives: &[(Rect, &str)]) -> Vec<Placed> {
    let mut at = placed(shapes);
    at[0].passives = (passives.iter())
        .map(|&(r, device)| (r, device.to_owned()))
        .collect();
    at
}

/// Parallel resistors on the same nets, R2 the other way round, and
/// parallel capacitors on the same plates' nets: each unit is the device
/// that its cell records at its rectangle, its terminal a's side by its own
/// device's a; without the record, the nets refuse them, as before.
#[test]
fn a_record_tells_parallel_passives_apart() {
    let circuit = package(vec![
        resistor("R1", "a", "b", 1000, 4000),
        resistor("R2", "b", "a", 1000, 4000),
        capacitor("C1", "top", "bot", 1000, 2000),
        capacitor("C2", "top", "bot", 1000, 2000),
    ]);
    let mut shapes = strip(0, "a", "b", 1);
    shapes.extend(strip(5000, "a", "b", 1));
    shapes.extend(plate(10000, "top", "bot"));
    shapes.extend(plate(15000, "top", "bot"));
    let at = recorded(
        shapes,
        &[
            (body(0), "R1"),
            (body(5000), "R2"),
            (top(10000), "C2"),
            (top(15000), "C1"),
        ],
    );
    let found = units("cell", &at, &[], &circuit, &rules()).unwrap();
    let read: Vec<(&str, Option<&str>)> = (found.iter())
        .map(|u| (u.device.as_str(), u.a_side))
        .collect();
    assert_eq!(
        read,
        [
            ("R1", Some("bottom")),
            ("R2", Some("top")),
            ("C2", None),
            ("C1", None)
        ]
    );
    assert!(found.iter().all(|u| !u.dummy));
    let mut bare = at;
    bare[0].passives.clear();
    let error = units("cell", &bare, &[], &circuit, &rules()).unwrap_err();
    assert_eq!(
        error.problems[..2],
        [
            "cell: resistor body at (0, 0)-(1, 4) um (between a and b) is R1 or R2, which are \
             on the same nets: the units of parallel resistors can't be told apart",
            "cell: resistor body at (5, 0)-(6, 4) um (between a and b) is R1 or R2, which are \
             on the same nets: the units of parallel resistors can't be told apart",
        ]
    );
}

/// Recorded dummies of one net and size are each their own device, held to
/// their own multipliers, where the nets pool them under the first.
#[test]
fn recorded_dummies_are_their_own_devices() {
    let circuit = package(vec![
        resistor("RD1", "x", "x", 1000, 4000),
        times(resistor("RD2", "x", "x", 1000, 4000), 2),
    ]);
    let shapes: Vec<Shape> = [0, 2000, 4000]
        .into_iter()
        .flat_map(|x| strip(x, "x", "x", 0))
        .collect();
    let devices = |at: &[Placed]| -> Vec<String> {
        let found = units("cell", at, &[], &circuit, &rules()).unwrap();
        assert!(found.iter().all(|u| u.dummy && u.a_side.is_none()));
        found.into_iter().map(|u| u.device).collect()
    };
    let at = recorded(
        shapes.clone(),
        &[(body(0), "RD1"), (body(2000), "RD2"), (body(4000), "RD2")],
    );
    assert_eq!(devices(&at), ["RD1", "RD2", "RD2"]);
    assert_eq!(devices(&placed(shapes.clone())), ["RD1", "RD1", "RD1"]);
    let at = recorded(
        shapes,
        &[(body(0), "RD1"), (body(2000), "RD1"), (body(4000), "RD2")],
    );
    assert_eq!(
        units("cell", &at, &[], &circuit, &rules())
            .unwrap_err()
            .problems,
        [
            "cell: RD1 has 1 unit in the schematic but 2 in the cell",
            "cell: RD2 has 2 units in the schematic but 1 in the cell",
        ]
    );
}

/// A record's entries each name a resistor or a capacitor of the cell's own
/// module, once a rectangle, even of one device, in the record's order; a
/// strip that it leaves out is refused, and so are the entries that no unit
/// takes, by kind and place.
#[test]
fn a_records_entries_name_the_modules_passives_once() {
    let mut circuit = package(vec![
        resistor("R1", "a", "b", 1000, 4000),
        capacitor("C1", "top", "bot", 1000, 2000),
    ]);
    let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body else {
        unreachable!("a netlist");
    };
    netlist.devices.push(Device {
        name: "M1".to_owned(),
        kind: Some(device::Kind::Mosfet(Box::default())),
        ..Default::default()
    });
    let mut shapes = strip(0, "a", "b", 0);
    shapes.extend(strip(5000, "a", "b", 0));
    let at = recorded(
        shapes,
        &[
            (body(0), "R1"),
            (body(0), "R1"),
            (body(9000), "R9"),
            (body(5000), "X1/R1"),
            (body(5000), "M1"),
            (top(30000), "C1"),
            (body(20000), "R1"),
        ],
    );
    assert_eq!(
        units("cell", &at, &[], &circuit, &rules())
            .unwrap_err()
            .problems,
        [
            "cell: the cell records the strip at (0, 0)-(1, 4) um twice, of R1 and of R1",
            "cell: the cell records a unit at (9, 0)-(10, 4) um of R9, which its module hasn't",
            "cell: the cell records a unit at (5, 0)-(6, 4) um of X1/R1, a placed block's \
             device, not its module's",
            "cell: the cell records a unit at (5, 0)-(6, 4) um of M1, which is no resistor or \
             capacitor",
            "cell: resistor body at (5, 0)-(6, 4) um is no strip that the cell records",
            "cell: the cell records a strip of R1 at (20, 0)-(21, 4) um, where it draws no strip",
            "cell: the cell records a plate of C1 at (30, 0)-(31, 2) um, where it draws no plate",
            "cell: C1 has 1 unit in the schematic but 0 in the cell",
        ]
    );
}

/// The record's entries are of a kind: a strip and a plate at one
/// rectangle are two units, each its own device's; a strip where the record
/// has a plate alone is none that it records, which says so; and two strips
/// drawn at one rectangle take its one entry once.
#[test]
fn a_strip_and_a_plate_at_one_rectangle() {
    let circuit = package(vec![
        resistor("R1", "a", "b", 1000, 4000),
        capacitor("C1", "top", "bot", 1000, 4000),
    ]);
    let mut shapes = strip(0, "a", "b", 0);
    shapes.push(shape("capm", body(0), "top"));
    shapes.push(shape("met1", rect(-500, -500, 1500, 4500), "bot"));
    let both = recorded(shapes.clone(), &[(body(0), "C1"), (body(0), "R1")]);
    let found = units("cell", &both, &[], &circuit, &rules()).unwrap();
    let read: Vec<(&str, Kind)> = (found.iter())
        .map(|u| (u.device.as_str(), u.kind))
        .collect();
    assert_eq!(read, [("R1", Kind::Resistor), ("C1", Kind::Capacitor)]);
    let plate_alone = recorded(shapes.clone(), &[(body(0), "C1")]);
    assert_eq!(
        units("cell", &plate_alone, &[], &circuit, &rules())
            .unwrap_err()
            .problems,
        [
            "cell: resistor body at (0, 0)-(1, 4) um is no strip that the cell records, which \
             records a plate of C1 there",
            "cell: R1 has 1 unit in the schematic but 0 in the cell",
        ]
    );
    let mut twice = shapes;
    twice.extend(strip(0, "a", "b", 0));
    let twice = recorded(twice, &[(body(0), "C1"), (body(0), "R1")]);
    assert_eq!(
        units("cell", &twice, &[], &circuit, &rules())
            .unwrap_err()
            .problems,
        [
            "cell: resistor body at (0, 0)-(1, 4) um is drawn twice over, where the cell records \
          one strip of R1"
        ]
    );
}

/// The record names a unit's device alone: a recorded strip's nets and its
/// layers must be its device's, and so must its size where the devices on
/// its nets are of several; where they are of one size, a strip of another
/// is its device's, for the matching test to measure.
#[test]
fn a_recorded_unit_is_held_to_its_device() {
    let held = |devices: Vec<Device>, shapes: Vec<Shape>, passives: &[(Rect, &str)]| {
        units(
            "cell",
            &recorded(shapes, passives),
            &[],
            &package(devices),
            &rules(),
        )
        .map(|found| {
            (found.into_iter())
                .map(|u| u.device)
                .collect::<Vec<String>>()
        })
        .map_err(|error| error.problems)
    };
    assert_eq!(
        held(
            vec![resistor("R1", "a", "b", 1000, 4000)],
            strip(0, "c", "d", 0),
            &[(body(0), "R1")]
        )
        .unwrap_err()[0],
        "cell: resistor body at (0, 0)-(1, 4) um (between c and d) is recorded as R1's, which \
         is between a and b"
    );
    assert_eq!(
        held(
            vec![capacitor("C1", "top", "bot", 1000, 2000)],
            plate(0, "bot", "top"),
            &[(top(0), "C1")]
        )
        .unwrap_err()[0],
        "cell: top plate at (0, 0)-(1, 2) um (from bot to top) is recorded as C1's, which is \
         from top to bot"
    );
    assert_eq!(
        held(
            vec![of_cell(resistor("R1", "a", "b", 1000, 4000), "other")],
            strip(0, "a", "b", 0),
            &[(body(0), "R1")]
        )
        .unwrap_err()[0],
        "cell: resistor body at (0, 0)-(1, 4) um is recorded as R1's, of other, which the PDK's \
         layout rules don't draw"
    );
    let two_sizes = || {
        vec![
            resistor("R1", "a", "b", 1000, 4000),
            resistor("R2", "a", "b", 2000, 4000),
        ]
    };
    assert_eq!(
        held(two_sizes(), strip(0, "a", "b", 0), &[(body(0), "R2")]).unwrap_err()[0],
        "cell: resistor body at (0, 0)-(1, 4) um is 1000 x 4000 nm, recorded as R2's, of 2000 \
         x 4000 nm, beside devices of other sizes on its nets"
    );
    assert_eq!(
        held(two_sizes(), strip(0, "a", "b", 0), &[(body(0), "R1")]),
        Err(vec![
            "cell: R2 has 1 unit in the schematic but 0 in the cell".to_owned()
        ])
    );
    let one_size = vec![
        resistor("R1", "a", "b", 1000, 5000),
        resistor("R2", "a", "b", 1000, 5000),
    ];
    let mut shapes = strip(0, "a", "b", 0);
    shapes.extend(strip(5000, "a", "b", 0));
    assert_eq!(
        held(one_size, shapes, &[(body(0), "R2"), (body(5000), "R1")]),
        Ok(vec!["R2".to_owned(), "R1".to_owned()])
    );
}

/// Layout rules of three resistor classes: "hi" and "lo" drawn on the same
/// layers, told apart by a marker over the body of each, "hres" and
/// "pplus", and "diff" drawn on others.
fn classes() -> LayoutRules {
    let class = |cell: &str, body: &str, head: &str, markers: Vec<Marker>| ResistorLayout {
        cell: cell.to_owned(),
        body: body.to_owned(),
        head: head.to_owned(),
        markers,
        ..Default::default()
    };
    let marker = |layer: &str, part: marker::Part| Marker {
        layer: layer.to_owned(),
        part: part.into(),
        ..Default::default()
    };
    LayoutRules {
        resistors: vec![
            class(
                "hi",
                "rpoly",
                "poly",
                vec![marker("hres", marker::Part::BODY)],
            ),
            class(
                "lo",
                "rpoly",
                "poly",
                vec![
                    marker("pplus", marker::Part::STRIP),
                    marker("cover", marker::Part::HEADS),
                ],
            ),
            class("diff", "diffres", "diff", Vec::new()),
        ],
        ..rules()
    }
}

/// Where resistors of two classes drawn on the same layers are on a strip's
/// nets, the markers over it that tell the classes apart must be its
/// recorded device's class's; a class drawn on other layers than the
/// strip's is refused by them.
#[test]
fn a_recorded_strips_class_is_held_to_its_layers_and_markers() {
    let circuit = package(vec![
        of_cell(resistor("R1", "a", "b", 1000, 4000), "hi"),
        of_cell(resistor("R2", "a", "b", 1000, 4000), "lo"),
    ]);
    let mut shapes = strip(0, "a", "b", 0);
    shapes.push(shape("hres", rect(-200, -700, 1200, 4700), ""));
    shapes.extend(strip(5000, "a", "b", 0));
    shapes.push(shape("pplus", rect(4800, -700, 6200, 4700), ""));
    let found = units(
        "cell",
        &recorded(shapes.clone(), &[(body(0), "R1"), (body(5000), "R2")]),
        &[],
        &circuit,
        &classes(),
    )
    .unwrap();
    let devices: Vec<&str> = found.iter().map(|u| u.device.as_str()).collect();
    assert_eq!(devices, ["R1", "R2"]);
    assert_eq!(
        units(
            "cell",
            &recorded(shapes, &[(body(0), "R2"), (body(5000), "R1")]),
            &[],
            &circuit,
            &classes(),
        )
        .unwrap_err()
        .problems,
        [
            "cell: resistor body at (0, 0)-(1, 4) um is recorded as R2's, of lo, whose markers \
             of hres and pplus would be pplus, not hres",
            "cell: resistor body at (5, 0)-(6, 4) um is recorded as R1's, of hi, whose markers \
             of hres and pplus would be hres, not pplus",
            "cell: R1 has 1 unit in the schematic but 0 in the cell",
            "cell: R2 has 1 unit in the schematic but 0 in the cell",
        ]
    );
    let diffusion = package(vec![of_cell(resistor("R3", "a", "b", 1000, 4000), "diff")]);
    assert_eq!(
        units(
            "cell",
            &recorded(strip(0, "a", "b", 0), &[(body(0), "R3")]),
            &[],
            &diffusion,
            &classes(),
        )
        .unwrap_err()
        .problems[0],
        "cell: resistor body at (0, 0)-(1, 4) um is recorded as R3's, of diff, which the PDK \
         draws on diffres and diff"
    );
}

/// A recorded plate whose turn its cell records is read across, in its own
/// device's frame, where the size of each of two capacitors on its nets
/// tells them apart; the turn of a plate recorded twice, of a plate that
/// isn't drawn, or of another device than the record names at the plate,
/// is refused.
#[test]
fn a_recorded_plates_turn_is_its_devices() {
    let circuit = package(vec![
        capacitor("C1", "top", "bot", 2000, 1000),
        capacitor("C2", "top", "bot", 1000, 2000),
    ]);
    let mut shapes = plate(0, "top", "bot");
    shapes.extend(plate(5000, "top", "bot"));
    let passives = [(top(0), "C1"), (top(5000), "C2")];
    let read = |turned: &[(Rect, &str)]| {
        let mut at = recorded(shapes.clone(), &passives);
        at[0].turned = (turned.iter())
            .map(|&(r, device)| (r, device.to_owned()))
            .collect();
        units("cell", &at, &[], &circuit, &rules())
            .map(|found| {
                (found.into_iter())
                    .map(|u| u.device)
                    .collect::<Vec<String>>()
            })
            .map_err(|error| error.problems)
    };
    assert_eq!(
        read(&[(top(0), "C1")]),
        Ok(vec!["C1".to_owned(), "C2".to_owned()])
    );
    assert_eq!(
        read(&[]),
        Err(vec![
            "cell: top plate at (0, 0)-(1, 2) um is 1000 x 2000 nm, recorded as C1's, of 2000 x \
             1000 nm, beside devices of other sizes on its nets"
                .to_owned(),
            "cell: C1 has 1 unit in the schematic but 0 in the cell".to_owned(),
        ])
    );
    assert_eq!(
        read(&[(top(0), "C2")]),
        Err(vec![
            "cell: top plate at (0, 0)-(1, 2) um is C2's, as the cell records its turn, but \
             C1's, as it records the plate"
                .to_owned(),
            "cell: C1 has 1 unit in the schematic but 0 in the cell".to_owned(),
        ])
    );
    assert_eq!(
        read(&[(top(0), "C1"), (top(0), "C1"), (top(20000), "C1")]),
        Err(vec![
            "cell: the cell records the turn of the plate at (0, 0)-(1, 2) um twice".to_owned(),
            "cell: the cell records the turn of C1's plate at (20, 0)-(21, 2) um, where it \
             draws no plate"
                .to_owned(),
        ])
    );
}

/// Each placed cell joins its own record: a module placed twice reads each
/// placement's record where it stands, the units of one placement no entry
/// of the other's, and a placement that records none reads its units by
/// their nets.
#[test]
fn each_placement_joins_its_own_record() {
    let circuit = package(vec![
        resistor("R1", "a", "b", 1000, 4000),
        resistor("R2", "a", "b", 1000, 4000),
    ]);
    let at = |path: &str, x: i64, passives: &[(Rect, &str)]| {
        let mut shapes = strip(x, "a", "b", 0);
        shapes.extend(strip(x + 5000, "a", "b", 0));
        Placed {
            path: path.to_owned(),
            name: "cell".to_owned(),
            passives: (passives.iter())
                .map(|&(r, device)| (r, device.to_owned()))
                .collect(),
            shapes,
            ..Default::default()
        }
    };
    let found = units(
        "top",
        &[
            at("X1", 0, &[(body(0), "R2"), (body(5000), "R1")]),
            at(
                "X2",
                100_000,
                &[(body(100_000), "R1"), (body(105_000), "R2")],
            ),
        ],
        &[],
        &circuit,
        &rules(),
    )
    .unwrap();
    let names: Vec<(&str, &str)> = (found.iter())
        .map(|u| (u.path.as_str(), u.device.as_str()))
        .collect();
    assert_eq!(
        names,
        [("X1", "R2"), ("X1", "R1"), ("X2", "R1"), ("X2", "R2")]
    );
    let problems = units(
        "top",
        &[
            at("X1", 0, &[(body(0), "R2"), (body(105_000), "R1")]),
            at("X2", 100_000, &[]),
        ],
        &[],
        &circuit,
        &rules(),
    )
    .unwrap_err()
    .problems;
    assert_eq!(
        problems,
        [
            "X1 (cell): resistor body at (5, 0)-(6, 4) um is no strip that the cell records",
            "X1 (cell): the cell records a strip of R1 at (105, 0)-(106, 4) um, where it draws no \
             strip",
            "X1 (cell): R1 has 1 unit in the schematic but 0 in the cell",
            "X2 (cell): resistor body at (100, 0)-(101, 4) um (between a and b) is R1 or R2, \
             which are on the same nets: the units of parallel resistors can't be told apart",
            "X2 (cell): resistor body at (105, 0)-(106, 4) um (between a and b) is R1 or R2, \
             which are on the same nets: the units of parallel resistors can't be told apart",
            "X2 (cell): R1 has 1 unit in the schematic but 0 in the cell",
            "X2 (cell): R2 has 1 unit in the schematic but 0 in the cell",
        ]
    );
}

/// A thousand resistors in parallel on one pair of nets, a strip each, each
/// recorded: each unit takes its own entry and looks up once what the
/// devices on its nets are made as, not each of the devices in parallel
/// with it, where the nets alone would refuse every unit.
#[test]
fn each_recorded_unit_reads_its_own_entry() {
    let n = 1000;
    let devices: Vec<Device> = (0..n)
        .map(|i| resistor(&format!("R{i}"), "a", "b", 1000, 4000))
        .collect();
    let shapes: Vec<Shape> = (0..n).flat_map(|i| strip(i * 2000, "a", "b", 0)).collect();
    let names: Vec<String> = (0..n).map(|i| format!("R{i}")).collect();
    let passives: Vec<(Rect, &str)> = (0..n)
        .map(|i| (body(i * 2000), names[i as usize].as_str()))
        .collect();
    LOOKED.with(|c| c.set(0));
    let found = units(
        "cell",
        &recorded(shapes, &passives),
        &[],
        &package(devices),
        &rules(),
    )
    .unwrap();
    assert_eq!(found.len(), n as usize);
    assert_eq!(found[7].device, "R7");
    assert_eq!(LOOKED.with(std::cell::Cell::get), n as usize);
}
