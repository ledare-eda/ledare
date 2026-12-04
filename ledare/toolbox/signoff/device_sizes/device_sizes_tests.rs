// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The device sizes' words of what a class doesn't allow, a transistor held
//! to its cell's bins, the errors in the Python's order, the bins read once
//! a cell, and a deep hierarchy on a small stack. device_sizes_fixtures_test
//! holds the rest, on circuits that the schematic API builds and the PDKs'
//! answers.

use circuit_rust_proto::ledare::{Instance, Netlist, PdkResistor};
use signoff_rust_proto::ledare::{DeviceSizeLimits, SizeLimits};

use super::*;

fn mosfet(name: &str, cell: &str, class: &str, width: i64, length: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            cell: cell.to_owned(),
            device_class: class.to_owned(),
            finger_width_nm: width,
            length_nm: length,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, class: &str, width: i64, length: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            device_class: class.to_owned(),
            width_nm: width,
            length_nm: length,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn placed(name: &str, module: &str) -> Instance {
    Instance {
        name: name.to_owned(),
        module: module.to_owned(),
        ..Default::default()
    }
}

fn netlist(
    name: &str,
    devices: Vec<Device>,
    instances: Vec<Instance>,
) -> circuit_rust_proto::ledare::Module {
    circuit_rust_proto::ledare::Module {
        name: name.to_owned(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(top: &str, modules: Vec<circuit_rust_proto::ledare::Module>) -> Package {
    Package {
        top: top.to_owned(),
        modules,
        ..Default::default()
    }
}

fn binned(class: &str) -> ClassSizes {
    ClassSizes {
        device_class: class.to_owned(),
        allowed: Some(Allowed::ModelBins(true)),
        source: "models".to_owned(),
        ..Default::default()
    }
}

fn sized(class: &str, sizes: SizeLimits) -> ClassSizes {
    ClassSizes {
        device_class: class.to_owned(),
        allowed: Some(Allowed::Sizes(Box::new(sizes))),
        source: "manual".to_owned(),
        ..Default::default()
    }
}

fn answer(mosfets: Vec<ClassSizes>, resistors: Vec<ClassSizes>) -> DeviceSizes {
    DeviceSizes {
        answer: Some(Answer::Limits(Box::new(DeviceSizeLimits {
            mosfets,
            resistors,
            ..Default::default()
        }))),
        guideline: true,
        ..Default::default()
    }
}

fn bin(w0: i64, w1: i64, l0: i64, l1: i64) -> ModelBin {
    ModelBin {
        min_width_nm: w0,
        max_width_nm: w1,
        min_length_nm: l0,
        max_length_nm: l1,
        ..Default::default()
    }
}

fn cell_bins(cell: &str, bins: Vec<ModelBin>) -> CellBins {
    CellBins {
        cell: cell.to_owned(),
        bins,
        ..Default::default()
    }
}

fn of(cells: Vec<CellBins>) -> ModelBins {
    ModelBins {
        cells,
        ..Default::default()
    }
}

fn contexts(found: &[SignoffFinding]) -> Vec<(&str, &str)> {
    found
        .iter()
        .map(|f| (f.item.as_str(), f.context.as_str()))
        .collect()
}

#[test]
fn a_resistors_sizes_that_its_class_doesnt_allow() {
    let class = sized(
        "rpoly",
        SizeLimits {
            widths_nm: vec![350, 690],
            min_length_nm: 1000,
            max_area_nm2: 600_000,
            ..Default::default()
        },
    );
    let top = netlist(
        "top",
        vec![
            resistor("R2", "rpoly", 350, 1500),
            resistor("R1", "rpoly", 400, 800),
            resistor("R3", "rpoly", 690, 1000),
        ],
        vec![],
    );
    let found = findings(
        &package("top", vec![top]),
        &answer(vec![], vec![class]),
        &of(vec![]),
    )
    .unwrap();
    assert_eq!(
        contexts(&found),
        [
            (
                "R1",
                "its width, 0.4 um, isn't one that rpoly allows, 0.35 um, 0.69 um; its length, \
                 0.8 um, is below the least that rpoly allows, 1 um"
            ),
            (
                "R3",
                "its area, 0.69 um^2, is above the most that rpoly allows, 0.6 um^2"
            ),
        ]
    );
    assert_eq!(found[0].source, "manual");
    assert!(found[0].guideline);
}

/// A transistor in no bin: of bins whose union is a rectangle, that, and
/// of others, the nearest; and one that a bin holds, or an unbinned
/// model's, none.
#[test]
fn a_transistor_held_to_its_cells_bins() {
    let bins = of(vec![
        cell_bins("whole", vec![bin(100, 199, 50, 99), bin(200, 300, 50, 99)]),
        cell_bins(
            "holed",
            vec![bin(100, 199, 50, 99), bin(200, 300, 100, 150)],
        ),
        CellBins {
            cell: "unbinned".to_owned(),
            unbinned: true,
            ..Default::default()
        },
    ]);
    let top = netlist(
        "top",
        vec![
            mosfet("M1", "whole", "core", 400, 60),
            mosfet("M2", "holed", "core", 150, 120),
            mosfet("M3", "whole", "core", 250, 60),
            mosfet("M4", "unbinned", "core", 1, 1),
        ],
        vec![],
    );
    let found = findings(
        &package("top", vec![top]),
        &answer(vec![binned("core")], vec![]),
        &bins,
    )
    .unwrap();
    assert_eq!(
        contexts(&found),
        [
            (
                "M1",
                "its fingers, 0.4 um wide and 0.06 um long, are in no bin of whole's models, \
                 whose 2 bins hold fingers from 0.1 um to 0.3 um wide and from 0.05 um to 0.099 \
                 um long"
            ),
            (
                "M2",
                "its fingers, 0.15 um wide and 0.12 um long, are in no bin of holed's models, of \
                 which the nearest holds fingers from 0.1 um to 0.199 um wide and from 0.05 um \
                 to 0.099 um long"
            ),
        ]
    );
}

#[test]
fn errors_as_the_python_raised_them() {
    let sizes = answer(vec![binned("core")], vec![]);
    let one = |device: Device| package("top", vec![netlist("top", vec![device], vec![])]);
    assert_eq!(
        findings(
            &one(mosfet("M1", "nfet", "thick", 1, 1)),
            &sizes,
            &of(vec![])
        ),
        Err(Error::Sizes(
            "M1 is of class 'thick', which the PDK's answer doesn't name".to_owned()
        ))
    );
    assert_eq!(
        findings(
            &one(mosfet("M1", "nfet", "core", 1, 1)),
            &sizes,
            &of(vec![])
        ),
        Err(Error::Sizes(
            "M1's cell, nfet, has no bins in the PDK's models".to_owned()
        ))
    );
    assert_eq!(
        findings(
            &one(mosfet("M1", "nfet", "core", 1, 1)),
            &sizes,
            &of(vec![cell_bins("nfet", vec![])])
        ),
        Err(Error::NoBins)
    );
    let kindless = Device {
        name: "Q1".to_owned(),
        ..Default::default()
    };
    assert_eq!(
        findings(&one(kindless), &sizes, &of(vec![])),
        Err(Error::Sizes(
            "Q1 is a device of kind None, whose sizes the check doesn't know".to_owned()
        ))
    );
    let twice = netlist(
        "top",
        vec![
            mosfet("M1", "a", "core", 1, 1),
            mosfet("M1", "b", "core", 1, 1),
        ],
        vec![],
    );
    assert_eq!(
        findings(&package("top", vec![twice]), &sizes, &of(vec![])),
        Err(Error::Unorderable)
    );
    let missing = netlist("top", vec![], vec![placed("X1", "gone")]);
    assert_eq!(
        findings(&package("top", vec![missing]), &sizes, &of(vec![])),
        Err(Error::Missing("gone".to_owned()))
    );
    // None where the PDK doesn't answer by the classes' sizes.
    assert_eq!(
        findings(
            &one(mosfet("M1", "nfet", "thick", 1, 1)),
            &DeviceSizes::default(),
            &of(vec![])
        ),
        Ok(vec![])
    );
}

/// Two devices of one item that are equal, as protobuf compares them, by
/// their bytes, a NaN among their values, which the Python's `sorted` kept
/// and the check skips, being ideal; and a module placed within itself.
#[test]
fn equal_devices_of_one_item_and_a_cycle() {
    let ideal = Device {
        name: "R1".to_owned(),
        kind: Some(device::Kind::IdealResistor(Box::new(
            circuit_rust_proto::ledare::IdealResistor {
                ohms: f64::NAN,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let twice = netlist("top", vec![ideal.clone(), ideal], vec![]);
    let sizes = answer(vec![binned("core")], vec![]);
    assert_eq!(
        findings(&package("top", vec![twice]), &sizes, &of(vec![])),
        Ok(vec![])
    );
    let selfish = netlist("top", vec![], vec![placed("X1", "top")]);
    assert_eq!(
        findings(&package("top", vec![selfish]), &sizes, &of(vec![])),
        Err(Error::Recursion)
    );
}

/// A cell's bins, of a hundred, whose union isn't a rectangle, held to a
/// thousand transistors outside them: the rectangle's search, which reads
/// each bin at each of its stretches, runs once for the cell, where the
/// Python ran it for each transistor.
#[test]
fn a_cells_bins_are_read_once_for_its_transistors() {
    let n = 100;
    let bins: Vec<ModelBin> = (0..n).map(|i| bin(i * 10, i * 10 + 5, 0, 10)).collect();
    let rectangle_cost = {
        COUNT.with(|c| c.set(0));
        rectangle(&bins);
        COUNT.with(std::cell::Cell::get)
    };
    let devices: Vec<Device> = (0..1000)
        .map(|i| mosfet(&format!("M{i}"), "cell", "core", 7, 100))
        .collect();
    let top = netlist("top", devices, vec![]);
    COUNT.with(|c| c.set(0));
    let found = findings(
        &package("top", vec![top]),
        &answer(vec![binned("core")], vec![]),
        &of(vec![cell_bins("cell", bins)]),
    )
    .unwrap();
    assert_eq!(found.len(), 1000);
    let read = COUNT.with(std::cell::Cell::get);
    // Each transistor held to each bin, and the rectangle once.
    assert!(read <= 1000 * n as usize + rectangle_cost, "read {read}");
    assert!(rectangle_cost > 0);
}

/// A chain of 100,000 modules, the last a transistor outside its class's
/// sizes, on a thread with a 128 KiB stack.
#[test]
fn a_deep_hierarchy_on_a_small_stack() {
    let depth = 100_000;
    let modules: Vec<_> = (0..depth)
        .map(|i| {
            if i + 1 < depth {
                netlist(
                    &format!("m{i}"),
                    vec![],
                    vec![placed("X", &format!("m{}", i + 1))],
                )
            } else {
                netlist(&format!("m{i}"), vec![resistor("R1", "r", 1, 1)], vec![])
            }
        })
        .collect();
    let circuit = package("m0", modules);
    let class = sized(
        "r",
        SizeLimits {
            min_width_nm: 2,
            ..Default::default()
        },
    );
    let found = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            findings(&circuit, &answer(vec![], vec![class]), &of(vec![])).map(|f| f.len())
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found, Ok(1));
}

#[test]
fn sizes_as_python_writes_them() {
    let written: Vec<String> = [
        150,
        1000,
        1_234_567,
        1_000_000_000_000,
        -5,
        i128::from(i64::MAX),
    ]
    .into_iter()
    .map(um)
    .collect();
    assert_eq!(
        written,
        [
            "0.15 um",
            "1 um",
            "1234.57 um",
            "1e+09 um",
            "-0.005 um",
            "9.22337e+15 um"
        ]
    );
    assert_eq!(um2(22_500), "0.0225 um^2");
    assert_eq!(um2(1_000_000_000_000), "1e+06 um^2");
    assert_eq!(um2(1 << 80), "1.20893e+18 um^2");
}
