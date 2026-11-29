// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap distance's runs and their least class, a device's worst run,
//! the ranking, the classes of the cells' devices and dummies, the errors
//! in the Python's order, and a deep hierarchy on a small stack, on fingers
//! and measures made up for them. tap_distance_fixtures_test holds the
//! rest, on cells that the layout draws.

use std::convert::Infallible;

use circuit_rust_proto::ledare::{Device, Module, Mosfet, Netlist};

use super::*;

fn mosfet(name: &str, class: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            device_class: class.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(modules: Vec<(&str, Vec<Device>)>) -> Package {
    Package {
        top: modules[0].0.to_owned(),
        modules: modules
            .into_iter()
            .map(|(name, devices)| Module {
                name: name.to_owned(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices,
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn finger(path: &str, device: &str, run: (i64, i64)) -> Finger {
    Finger {
        path: path.to_owned(),
        device: device.to_owned(),
        diffusion: Rect {
            x0: run.0,
            y0: 0,
            x1: run.1,
            y1: 1000,
        },
    }
}

fn measured(distance: f64, limit: i64) -> Measured {
    Measured {
        distance,
        x: 1500.0,
        y: 250.0,
        limit,
        well_space: None,
        within: None,
    }
}

/// A block whose M1 and M2 share a run, M2's fingers in a second run too,
/// and which places a cell of a thick-oxide device and a dummy.
fn block() -> (Vec<Cell>, Package) {
    let cells = vec![
        Cell {
            name: "top".to_owned(),
            instances: vec![("XC".to_owned(), 1)],
            ..Default::default()
        },
        Cell {
            name: "inner".to_owned(),
            dummies: vec![("dummy1".to_owned(), "core".to_owned())],
            ..Default::default()
        },
    ];
    let circuit = package(vec![
        ("top", vec![mosfet("M1", "core"), mosfet("M2", "core")]),
        ("inner", vec![mosfet("M3", "thick")]),
    ]);
    (cells, circuit)
}

#[test]
fn the_classes_of_the_cells_devices_and_dummies() {
    let (cells, circuit) = block();
    let found = classes(&cells, &circuit).unwrap();
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort();
    let key = |path: &str, name: &str, class: &str| {
        ((path.to_owned(), name.to_owned()), class.to_owned())
    };
    assert_eq!(
        found,
        [
            key("", "M1", "core"),
            key("", "M2", "core"),
            key("XC", "M3", "thick"),
            key("XC", "dummy1", "core"),
        ]
    );
}

/// Each device's worst run, ranked by ratio, then name; those beyond 1, or
/// else the nearest.
#[test]
fn each_devices_worst_run_ranked() {
    let (cells, circuit) = block();
    let fingers = [
        finger("", "M1", (0, 1000)),
        finger("", "M2", (0, 1000)),
        finger("", "M2", (2000, 3000)),
        finger("XC", "M3", (5000, 6000)),
    ];
    // By the run's x0: the shared run 1.2, M2's other 1.6, M3's 0.5.
    let measure = |run: &Rect, _: &str| -> Result<Measured, Infallible> {
        Ok(match run.x0 {
            0 => measured(12000.0, 10000),
            2000 => measured(16000.0, 10000),
            _ => measured(5000.0, 10000),
        })
    };
    let found = findings(
        &fingers,
        &classes(&cells, &circuit).unwrap(),
        measure,
        "manual",
        true,
    )
    .unwrap();
    let ranked: Vec<(&str, f64)> = found.iter().map(|f| (f.item.as_str(), f.ratio)).collect();
    assert_eq!(ranked, [("M2", 1.6), ("M1", 1.2)]);
    let first = &found[0];
    assert_eq!((first.x_um, first.y_um), (Some(1.5), Some(0.25)));
    assert_eq!(
        (first.value, first.limit, first.unit.as_str()),
        (16.0, 10.0, "um")
    );
    assert_eq!((first.source.as_str(), first.guideline), ("manual", true));
    // None beyond 1: the nearest alone.
    let near = |_: &Rect, _: &str| -> Result<Measured, Infallible> { Ok(measured(5000.0, 10000)) };
    let found = findings(
        &fingers,
        &classes(&cells, &circuit).unwrap(),
        near,
        "",
        false,
    )
    .unwrap();
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["M1"]);
    assert_eq!(
        findings(&[], &classes(&cells, &circuit).unwrap(), near, "", false),
        Ok(vec![])
    );
}

/// The dummies that the cells report and the circuit doesn't have, by
/// their items' names; a finding is of its device, but of such a dummy,
/// whose finding has its point alone.
#[test]
fn a_finding_is_of_its_device_but_a_cells_dummy() {
    let (cells, circuit) = block();
    let found = devices(&cells, &circuit).unwrap();
    assert_eq!(found.classes, classes(&cells, &circuit).unwrap());
    assert_eq!(found.drawn, HashSet::from(["XC:dummy1".to_owned()]));
    let fingers = [
        finger("", "M1", (0, 1000)),
        finger("XC", "M3", (2000, 3000)),
        finger("XC", "dummy1", (5000, 6000)),
    ];
    let far = |_: &Rect, _: &str| -> Result<Measured, Infallible> { Ok(measured(16000.0, 10000)) };
    let found = findings_of(&fingers, &found.classes, &found.drawn, far, "manual", true).unwrap();
    let named: Vec<(&str, &[String])> = found
        .iter()
        .map(|f| (f.item.as_str(), f.devices.as_slice()))
        .collect();
    assert_eq!(
        named,
        [
            ("M1", &["M1".to_owned()][..]),
            ("XC:M3", &["XC:M3".to_owned()][..]),
            ("XC:dummy1", &[][..]),
        ]
    );
    assert!(found.iter().all(|f| f.nets.is_empty() && f.x_um.is_some()));
}

/// Of a run's classes that allow as little, the first by name, its words
/// and its space to an n-well; each class measured, in their names' order.
#[test]
fn of_classes_that_allow_as_little_the_first_by_name() {
    let cells = vec![Cell {
        name: "tied".to_owned(),
        ..Default::default()
    }];
    let circuit = package(vec![(
        "tied",
        vec![mosfet("MA", "thick_oxide"), mosfet("MB", "core")],
    )]);
    let fingers = [finger("", "MA", (0, 1000)), finger("", "MB", (0, 1000))];
    let mut asked = Vec::new();
    let measure = |_: &Rect, class: &str| -> Result<Measured, Infallible> {
        asked.push(class.to_owned());
        Ok(if class == "core" {
            Measured {
                well_space: Some(500.0),
                within: Some(50000),
                ..measured(5000.0, 15000)
            }
        } else {
            measured(5000.0, 15000)
        })
    };
    let found = findings(
        &fingers,
        &classes(&cells, &circuit).unwrap(),
        measure,
        "",
        false,
    )
    .unwrap();
    assert_eq!(asked, ["core", "thick_oxide"]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].context, taps::describe_space(500.0, 50000));
    assert_eq!(found[0].well_space_um, Some(0.5));
}

#[test]
fn errors_as_the_python_raised_them() {
    let (cells, circuit) = block();
    let unnamed = [finger("", "M9", (0, 1000))];
    let measure = |_: &Rect, _: &str| -> Result<Measured, &str> { Ok(measured(1.0, 0)) };
    assert_eq!(
        findings(
            &unnamed,
            &classes(&cells, &circuit).unwrap(),
            measure,
            "",
            false
        ),
        Err(Error::Missing(String::new(), "M9".to_owned()))
    );
    let fingers = [finger("", "M1", (0, 1000))];
    assert_eq!(
        findings(
            &fingers,
            &classes(&cells, &circuit).unwrap(),
            measure,
            "",
            false
        ),
        Err(Error::ZeroDivision)
    );
    let refusing = |_: &Rect, _: &str| -> Result<Measured, &str> { Err("no rule") };
    assert_eq!(
        findings(
            &fingers,
            &classes(&cells, &circuit).unwrap(),
            refusing,
            "",
            false
        ),
        Err(Error::Measure("no rule"))
    );
}

/// A cell placed within itself: a cycle, which the Python's recursion met
/// until it raised a `RecursionError`.
#[test]
fn a_cell_placed_within_itself() {
    let cells = vec![Cell {
        name: "top".to_owned(),
        instances: vec![("X1".to_owned(), 0)],
        ..Default::default()
    }];
    assert_eq!(classes(&cells, &Package::default()), Err(Cycle));
}

/// Under a placement of an empty name, a cell placed by X1 is at "/X1", as
/// `Cell.flat` names its path, where the Python's walk named it "X1".
#[test]
fn a_path_under_an_empty_name() {
    let cells = vec![
        Cell {
            name: "top".to_owned(),
            instances: vec![(String::new(), 1)],
            ..Default::default()
        },
        Cell {
            name: "middle".to_owned(),
            instances: vec![("X1".to_owned(), 2)],
            ..Default::default()
        },
        Cell {
            name: "leaf".to_owned(),
            dummies: vec![("M4".to_owned(), "core".to_owned())],
            ..Default::default()
        },
    ];
    let found = classes(&cells, &Package::default()).unwrap();
    assert_eq!(
        found.get(&("/X1".to_owned(), "M4".to_owned())),
        Some(&"core".to_owned())
    );
}

/// A chain of 100,000 cells, the last a dummy's, on a thread with a
/// 128 KiB stack.
#[test]
fn a_deep_hierarchy_on_a_small_stack() {
    let depth = 100_000;
    let cells: Vec<Cell> = (0..depth)
        .map(|i| Cell {
            name: format!("c{i}"),
            dummies: if i + 1 == depth {
                vec![("dummy1".to_owned(), "core".to_owned())]
            } else {
                vec![]
            },
            instances: if i + 1 < depth {
                vec![("X".to_owned(), i + 1)]
            } else {
                vec![]
            },
        })
        .collect();
    let found = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || classes(&cells, &Package::default()).map(|c| c.len()))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found, Ok(1));
}
