// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MOS capacitors' walk on circuits made up for it, a gate area as
//! Python's ints and floats give it, Python's sum, the finding's words, its
//! errors in the Python's order, and a deep hierarchy on a small stack.
//! mos_capacitors_fixtures_test holds the rest, on circuits that the
//! schematic API builds.

use circuit_rust_proto::ledare::{Connection, Instance, Netlist};
use quantity_rust_proto::ledare::Quantity;
use signoff_rust_proto::ledare::MosCapacitorAreaLimit;

use super::*;

fn mosfet(name: &str, d: &str, g: &str, s: &str, width: i64, length: i64) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_owned(),
            g: g.to_owned(),
            s: s.to_owned(),
            b: "vss".to_owned(),
            finger_width_nm: width,
            length_nm: length,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn placed(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_owned(),
        module: module.to_owned(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: (*port).to_owned(),
                net: (*net).to_owned(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn netlist(name: &str, devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_owned(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn spice(name: &str) -> Module {
    Module {
        name: name.to_owned(),
        body: Some(module::Body::Cards(Box::default())),
        ..Default::default()
    }
}

fn package(top: &str, modules: Vec<Module>) -> Package {
    Package {
        top: top.to_owned(),
        modules,
        ..Default::default()
    }
}

fn limit(value: f64, unit: &str) -> MosCapacitorArea {
    MosCapacitorArea {
        answer: Some(Answer::Limits(Box::new(MosCapacitorAreaLimit {
            at_most: buffa::MessageField::some(Quantity {
                value: Some(value),
                unit: Some(unit.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        source: "src".to_owned(),
        ..Default::default()
    }
}

/// A block whose own M1 is a capacitor between a and b, whose M2's gate is
/// on its drain and source's net, and which places a cell twice: once with
/// its d and s ports on one net, its M1 a capacitor, and once on two.
fn block() -> Package {
    let cell = netlist(
        "cell",
        vec![mosfet("M1", "d", "g", "s", 2000, 1000)],
        vec![],
    );
    let top = netlist(
        "top",
        vec![
            mosfet("M1", "a", "b", "a", 3000, 2000),
            mosfet("M2", "a", "a", "a", 3000, 2000),
        ],
        vec![
            placed("X1", "cell", &[("d", "n"), ("s", "n"), ("g", "m")]),
            placed("X2", "cell", &[("d", "n"), ("s", "o"), ("g", "m")]),
        ],
    );
    package("top", vec![cell, top])
}

#[test]
fn the_capacitors_as_the_block_connects_their_nets() {
    let found = capacitors(&block(), &Dummies::new()).unwrap();
    assert_eq!(
        found,
        [
            Capacitor {
                device: "M1".to_owned(),
                area_um2: 6.0,
                dummy: false,
            },
            Capacitor {
                device: "X1:M1".to_owned(),
                area_um2: 2.0,
                dummy: false,
            },
        ]
    );
    assert_eq!(held(&block(), &Dummies::new()), Ok(2));
}

/// A dummy of the cell's, its source and drain on one net and its gate on
/// its bulk, on a net other than its bulk.
#[test]
fn a_dummy_on_another_net_is_a_capacitor() {
    let dummies = Dummies::from([(
        "cell".to_owned(),
        vec![mosfet("dummy1", "d", "g", "d", 1000, 1000)],
    )]);
    let found = capacitors(&block(), &dummies).unwrap();
    let devices: Vec<(&str, bool)> = found.iter().map(|c| (c.device.as_str(), c.dummy)).collect();
    assert_eq!(
        devices,
        [
            ("M1", false),
            ("X1:M1", false),
            ("X1:dummy1", true),
            ("X2:dummy1", true)
        ]
    );
    // Its finding counts the dummies, and names the circuit's devices
    // alone, as no view of the circuit's devices has a cell's dummy.
    let finding = &findings(&block(), &limit(4.0, "um^2"), &dummies).unwrap()[0];
    assert!(
        finding.context.starts_with("4 MOSFETs"),
        "{}",
        finding.context
    );
    assert_eq!(finding.devices, ["M1", "X1:M1"]);
}

#[test]
fn the_finding_against_the_figure() {
    let (finding,) = <[SignoffFinding; 1]>::try_from(
        findings(&block(), &limit(4.0, "um^2"), &Dummies::new()).unwrap(),
    )
    .map(|[f]| (f,))
    .unwrap();
    assert_eq!(
        (finding.value, finding.limit, finding.ratio),
        (8.0, 4.0, 2.0)
    );
    assert_eq!(
        finding.context,
        "2 MOSFETs wired as capacitors, the largest M1, 6 um^2"
    );
    assert_eq!(
        (finding.item.as_str(), finding.unit.as_str()),
        (ITEM, "um^2")
    );
    // Of every capacitor, by its name, a placed block's by its path.
    assert_eq!(finding.devices, ["M1", "X1:M1"]);
    assert!(finding.nets.is_empty() && finding.x_um.is_none());
    // In another unit of area, converted.
    let converted = findings(&block(), &limit(4e-12, "m^2"), &Dummies::new()).unwrap();
    assert!((converted[0].limit - 4.0).abs() < 1e-9);
    let one = package(
        "top",
        vec![netlist(
            "top",
            vec![mosfet("M7", "a", "b", "a", 1000, 140)],
            vec![],
        )],
    );
    let found = findings(&one, &limit(1.0, "um^2"), &Dummies::new()).unwrap();
    assert_eq!(
        found[0].context,
        "1 MOSFET wired as a capacitor, M7, 0.14 um^2"
    );
}

#[test]
fn no_finding_without_a_capacitor_or_a_figure() {
    let none = package("top", vec![netlist("top", vec![], vec![])]);
    assert_eq!(
        findings(&none, &limit(0.0, "um^2"), &Dummies::new()),
        Ok(vec![])
    );
    assert_eq!(
        findings(&block(), &MosCapacitorArea::default(), &Dummies::new()),
        Ok(vec![])
    );
}

/// The figure's errors, its unit's before a figure of 0's, as the Python
/// read the figure before it divided.
#[test]
fn the_figures_errors() {
    assert_eq!(
        findings(&block(), &limit(0.0, "um^2"), &Dummies::new()),
        Err(Error::ZeroDivision)
    );
    assert!(matches!(
        findings(&block(), &limit(0.0, "V"), &Dummies::new()),
        Err(Error::Quantity(_))
    ));
    let mut unset = limit(1.0, "um^2");
    if let Some(Answer::Limits(limits)) = &mut unset.answer {
        limits.at_most = buffa::MessageField::none();
    }
    assert_eq!(
        findings(&block(), &unset, &Dummies::new()),
        Err(Error::Quantity("a quantity without its value".to_owned()))
    );
}

/// The largest by area, and of those as large, the first by name.
#[test]
fn the_largest_and_of_those_as_large_the_first_by_name() {
    let top = netlist(
        "top",
        vec![
            mosfet("M9", "a", "b", "a", 1000, 1000),
            mosfet("M3", "a", "b", "a", 1000, 1000),
            mosfet("M1", "a", "b", "a", 500, 1000),
        ],
        vec![],
    );
    let found = findings(
        &package("top", vec![top]),
        &limit(1.0, "um^2"),
        &Dummies::new(),
    )
    .unwrap();
    assert_eq!(
        found[0].context,
        "3 MOSFETs wired as capacitors, the largest M3, 1 um^2"
    );
}

#[test]
fn an_area_as_python_writes_it() {
    let written: Vec<String> = [0.14, 36.0, 5501.2, 1e6, 1.5e7, 999.95]
        .into_iter()
        .map(area)
        .collect();
    assert_eq!(
        written,
        ["0.14", "36", "5501", "1000000", "15000000", "1000"]
    );
}

fn gate(width: i64, length: i64, fingers: i32, multiplier: i32) -> f64 {
    area_nm2(&Mosfet {
        finger_width_nm: width,
        length_nm: length,
        fingers,
        multiplier,
        ..Default::default()
    }) / 1e6
}

/// As Python's ints multiply and its `int / float` rounds, the values
/// written as Python 3 gives them: past 128 bits, at a tie to the even, just
/// past one, and of negative and absent counts.
#[test]
fn a_gate_area_as_pythons_ints_give_it() {
    assert_eq!(gate(123_457, 98_765, 7, 3), 256_057.842_705);
    assert_eq!(
        gate(i64::MAX, i64::MAX, i32::MAX, i32::MAX),
        3.923188580962922e+50
    );
    assert_eq!(
        gate((1 << 53) + 1, 1 << 40, 1 << 30, 1 << 30),
        1.1417981541647679e+40
    );
    assert_eq!(
        gate((1 << 53) + 3, 1 << 40, 1 << 30, 1 << 30),
        1.1417981541647683e+40
    );
    assert_eq!(
        gate((1 << 53) + 1, (1 << 40) + 1, 1 << 30, 1 << 30),
        1.1417981541658066e+40
    );
    assert_eq!(gate(-2000, 1000, 0, -5), -2.0);
    // Of a size of 0, 0, as Python's int is, not -0.0.
    assert!(gate(-1, 0, 1, 1).is_sign_positive());
    assert_eq!(area(gate(-1, 0, 1, 1)), "0");
    assert_eq!(gate(i64::MIN, 1, 1, 1), i64::MIN as f64 / 1e6);
}

/// Python 3.12's `sum`, compensated: of ten tenths, 1.0, where adding them
/// in turn gives 0.9999999999999999, and of 1e100, 1 and -1e100, 1.0.
#[test]
fn pythons_sum() {
    assert_eq!(builtin_sum(&[0.1; 10]), 1.0);
    assert_eq!(builtin_sum(&[1e100, 1.0, -1e100]), 1.0);
    assert_eq!(builtin_sum(&[-0.0]), 0.0);
    assert!(builtin_sum(&[-0.0]).is_sign_positive());
    assert_eq!(builtin_sum(&[]), 0.0);
}

/// The first error in the Python's walk: a module that isn't there, of the
/// top, then a placed module's SPICE text before a later instance's missing
/// module.
#[test]
fn errors_in_the_walks_order() {
    assert_eq!(
        capacitors(&package("nowhere", vec![]), &Dummies::new()),
        Err(Error::Missing("nowhere".to_owned()))
    );
    let top = netlist(
        "top",
        vec![],
        vec![placed("X1", "ext", &[]), placed("X2", "gone", &[])],
    );
    assert_eq!(
        capacitors(&package("top", vec![top, spice("ext")]), &Dummies::new()),
        Err(Error::Spice(
            "X1, a module of SPICE text (ext), whose devices the check can't see".to_owned()
        ))
    );
    let top = netlist("top", vec![], vec![placed("X1", "gone", &[])]);
    assert_eq!(
        capacitors(&package("top", vec![top]), &Dummies::new()),
        Err(Error::Missing("gone".to_owned()))
    );
}

/// A module placing itself, at the top and through a child, after an
/// earlier sibling's error: cycles, which the Python's recursion met until
/// it raised a `RecursionError`.
#[test]
fn cycles_as_the_pythons_recursion_raised_them() {
    let selfish = netlist("top", vec![], vec![placed("X1", "top", &[])]);
    assert_eq!(
        capacitors(&package("top", vec![selfish]), &Dummies::new()),
        Err(Error::Recursion)
    );
    let child = netlist("child", vec![], vec![placed("X2", "top", &[])]);
    let top = netlist("top", vec![], vec![placed("X1", "child", &[])]);
    assert_eq!(
        capacitors(&package("top", vec![top, child]), &Dummies::new()),
        Err(Error::Recursion)
    );
    let top = netlist(
        "top",
        vec![],
        vec![placed("X0", "gone", &[]), placed("X1", "top", &[])],
    );
    assert_eq!(
        capacitors(&package("top", vec![top]), &Dummies::new()),
        Err(Error::Missing("gone".to_owned()))
    );
}

/// A valid circuit of 21 levels, each module placing its child twice, two
/// million placements in all: the walk holds those of its branch and their
/// pending siblings alone.
#[test]
fn the_walk_holds_its_branch_alone() {
    let depth = 21;
    let modules: Vec<Module> = (0..depth)
        .map(|i| {
            let instances = if i + 1 < depth {
                let child = format!("m{}", i + 1);
                vec![placed("XA", &child, &[]), placed("XB", &child, &[])]
            } else {
                vec![]
            };
            netlist(&format!("m{i}"), vec![], instances)
        })
        .collect();
    assert_eq!(
        capacitors(&package("m0", modules), &Dummies::new()),
        Ok(vec![])
    );
    let held = PEAK.with(std::cell::Cell::get);
    assert!(held <= 2 * depth + 1, "held {held}");
}

/// A chain of 100,000 modules, each placing the next with its ports on its
/// own nets, the last a capacitor on the top's nets, on a thread with a
/// 128 KiB stack.
#[test]
fn a_deep_hierarchy_on_a_small_stack() {
    let depth = 100_000;
    let modules: Vec<Module> = (0..depth)
        .map(|i| {
            if i + 1 < depth {
                netlist(
                    &format!("m{i}"),
                    vec![],
                    vec![placed(
                        &format!("X{i}"),
                        &format!("m{}", i + 1),
                        &[("a", "a"), ("b", "b")],
                    )],
                )
            } else {
                netlist(
                    &format!("m{i}"),
                    vec![mosfet("M1", "a", "b", "a", 1000, 1000)],
                    vec![],
                )
            }
        })
        .collect();
    let circuit = package("m0", modules);
    let found = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || capacitors(&circuit, &Dummies::new()).map(|found| found.len()))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(found, Ok(1));
}

/// MOS capacitor area provenance: attributes to a direct child only when every
/// contributing capacitor and dummy lies in that single level-1 instance, and
/// clears the holder when two children or parent shapes mix.
#[test]
fn provenance_part_single_direct_child_vs_mixed() {
    let lim = limit(100.0, "um^2");

    // Single direct child XC holds all capacitors and dummies.
    let child = netlist(
        "child",
        vec![
            mosfet("M2", "a", "g", "a", 20_000, 10_000),
            mosfet("M1", "a", "g", "a", 10_000, 10_000),
        ],
        vec![],
    );
    let top_single = netlist(
        "top",
        vec![],
        vec![placed("XC", "child", &[("a", "vss"), ("g", "vdd")])],
    );
    let mut dummies = Dummies::new();
    dummies.insert(
        "child".to_owned(),
        vec![mosfet("MD1", "a", "g", "a", 10_000, 10_000)],
    );
    let single = findings(
        &package("top", vec![top_single, child.clone()]),
        &lim,
        &dummies,
    )
    .unwrap();
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].parts.len(), 1);
    let p = &single[0].parts[0];
    assert_eq!((p.instance.as_str(), p.local_item.as_str()), ("XC", ITEM));
    let Some(finding_part::Detail::MosCapacitor(mc)) = &p.detail else {
        panic!("expected MosCapacitor detail");
    };
    assert_eq!(mc.devices, ["M1", "M2"]);
    assert_eq!(mc.dummies, ["MD1"]);
    assert_eq!(mc.total_area_nm2, "400000000");

    // Two direct children X1 and X2 -> mixed -> instance is empty, full flat paths kept.
    let top_two = netlist(
        "top",
        vec![],
        vec![
            placed("X1", "child", &[("a", "vss"), ("g", "vdd")]),
            placed("X2", "child", &[("a", "vss"), ("g", "vdd")]),
        ],
    );
    let mixed = findings(
        &package("top", vec![top_two, child.clone()]),
        &lim,
        &dummies,
    )
    .unwrap();
    assert_eq!(mixed.len(), 1);
    let pm = &mixed[0].parts[0];
    assert_eq!((pm.instance.as_str(), pm.local_item.as_str()), ("", ITEM));
    let Some(finding_part::Detail::MosCapacitor(mcm)) = &pm.detail else {
        panic!("expected MosCapacitor detail");
    };
    assert_eq!(mcm.devices, ["X1:M1", "X1:M2", "X2:M1", "X2:M2"]);
    assert_eq!(mcm.dummies, ["X1:MD1", "X2:MD1"]);
    assert_eq!(mcm.total_area_nm2, "800000000");

    // Child XC capacitor + parent-level dummy -> mixed -> instance is empty!
    let top_with_dummy = netlist(
        "top",
        vec![],
        vec![placed("XC", "child", &[("a", "vss"), ("g", "vdd")])],
    );
    let mut dummies_parent = dummies.clone();
    dummies_parent.insert(
        "top".to_owned(),
        vec![mosfet("MDP", "vss", "vdd", "vss", 10_000, 10_000)],
    );
    let mixed_dummy = findings(
        &package("top", vec![top_with_dummy, child]),
        &lim,
        &dummies_parent,
    )
    .unwrap();
    assert_eq!(mixed_dummy[0].parts[0].instance, "");
}
