// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! transform.rs's tests: each testbench whole, written out from the
//! fixture's devices apart from the transforms, and each refusal by its
//! words. They replace operating_point_test.py's transformation cases,
//! whose simulations the planners' own tests and the Python-baseline
//! tests (framework_tests/private/python_baselines.py) hold.

use buffa::{EnumValue, MessageField};
use circuit::canonical;
use circuit_rust_proto::ledare::{
    Device, Instance, Module, Package, PdkCapacitor, PdkResistor, Polarity, Port, SourceValue,
    device, module, port,
};
use quantity_rust_proto::ledare::Quantity;
use signoff_readings::{Class, Raised};
use spec_fixtures::compile;

use super::{
    MeteredPath, MeteredVector, Metering, current_probes, flat_devices, held_devices, metered,
    metered_paths, metered_paths_with_mode, metered_with_mode, passive_analyses, passive_bench,
    unit_bench,
};
use crate::extract::read_currents;
use crate::testing::{
    analysis, bench, dc, fed, ground, instance, isource, mirror, module as built_module, nested,
    nmos, package, pulsed, stack, unit, vsource, wrapped,
};

/// The testbench that `Netlist.build` builds of `ports`, `nets`,
/// `instances` and `devices`, beside `modules`, named `base` and its
/// content's hash, canonical.
fn built(
    base: &str,
    ports: Vec<Port>,
    nets: &[&str],
    instances: Vec<Instance>,
    devices: Vec<Device>,
    modules: Vec<Module>,
) -> Package {
    let mut found = package("", modules);
    found.modules.push(built_module(
        "",
        module::Kind::TESTBENCH,
        ports,
        nets,
        instances,
        devices,
    ));
    let digest = canonical::module_hash(&found, "").expect("a hash");
    let name = format!("{base}_{}", &digest[..12]);
    for each in &mut found.modules {
        if each.name.is_empty() {
            each.name.clone_from(&name);
        }
    }
    found.top = name;
    canonical::canonicalize(&found).expect("a canonical package")
}

/// A `ValueError` of `words`.
fn refused(words: &str) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// The NMOS M1 of the mirror held at `nets`' voltages, as `D<k>`.
fn held(k: usize, [d, g, s, b]: [f64; 4], multiplier: i32) -> Vec<Device> {
    let net = |terminal: &str| format!("n{k}_{terminal}");
    vec![
        vsource(&format!("V{k}_d"), &net("d"), "gnd", dc(d)),
        vsource(&format!("V{k}_g"), &net("g"), "gnd", dc(g)),
        vsource(&format!("V{k}_s"), &net("s"), "gnd", dc(s)),
        vsource(&format!("V{k}_b"), &net("b"), "gnd", dc(b)),
        nmos(
            &format!("D{k}"),
            [&net("d"), &net("g"), &net("s"), &net("b")],
            multiplier,
        ),
    ]
}

/// Replaces operating_point_test.py's
/// `DeviceCurrentsTest.test_a_mirrors_currents`, of its transformations:
/// inside an instance, the devices are named as in the flat netlist; the
/// operating point probes nothing inside the block, whose every net is a
/// port's; and each device is held at its terminals' voltages there, a
/// testbench of the devices alone, the same of the mirror and of the
/// mirror inside a block of its own.
#[test]
fn a_mirrors_devices_are_held_at_its_operating_point() {
    let point = analysis(
        "Operating Point",
        &[
            ("v(iin)", &[0.75]),
            ("v(iout)", &[1.65]),
            ("v(vdd)", &[3.3]),
        ],
    );
    let mut devices = held(0, [0.75, 0.75, 0.0, 0.0], 1);
    devices.extend(held(1, [1.65, 0.75, 0.0, 0.0], 2));
    let expected = built(
        "currents",
        vec![ground("gnd")],
        &[
            "gnd", "n0_b", "n0_d", "n0_g", "n0_s", "n1_b", "n1_d", "n1_g", "n1_s",
        ],
        vec![],
        devices,
        vec![],
    );
    for (dut, prefix) in [(mirror(), ""), (wrapped(), "XX1.")] {
        let names: Vec<String> = flat_devices(&dut)
            .expect("the block's devices")
            .into_iter()
            .map(|placed| placed.flat)
            .collect();
        assert_eq!(names, [format!("{prefix}M1"), format!("{prefix}M2")]);
        assert_eq!(current_probes(&fed(&dut), &dut), Ok(vec![]));
        assert_eq!(held_devices(&fed(&dut), &dut, &point), Ok(expected.clone()));
    }
}

/// Replaces operating_point_test.py's
/// `DeviceCurrentsTest.test_the_bench_places_the_block_once`: a testbench
/// that doesn't place the block, or places it twice, is refused by each
/// transform and reader that finds the block's devices in it.
#[test]
fn the_bench_places_the_block_once() {
    let dut = mirror();
    let none = bench(
        "testbench",
        &dut,
        &["gnd", "vdd"],
        vec![],
        vec![vsource("VDD", "vdd", "gnd", dc(1.0))],
    );
    let placing = |name: &str| {
        instance(
            name,
            "mirror",
            &[("iin", "iin"), ("iout", "iout"), ("vss", "gnd")],
        )
    };
    let twice = bench(
        "testbench",
        &dut,
        &["gnd", "iin", "iout"],
        vec![placing("DUT"), placing("DUT2")],
        vec![],
    );
    let point = analysis("Operating Point", &[("v(iin)", &[0.0])]);
    for (bench, times) in [(none, 0), (twice, 2)] {
        let words = refused(&format!(
            "the operating point's testbench testbench places mirror {times} times; it is to \
             place it once"
        ));
        assert_eq!(current_probes(&bench, &dut), Err(words.clone()));
        assert_eq!(held_devices(&bench, &dut, &point), Err(words.clone()));
        assert_eq!(metered(&bench, &dut), Err(words.clone()));
        assert_eq!(read_currents(&bench, &dut, &point), Err(words));
    }
}

/// The 0 V source and the copy of the stack's devices of the metered
/// testbench: `VMETERED<k>_<terminal>` from each terminal's net in the
/// bench to `metered<k>_<terminal>`, and `METERED<k>` on those.
fn metered_devices() -> Vec<Device> {
    let source = |k: usize, terminal: &str, net: &str| {
        vsource(
            &format!("VMETERED{k}_{terminal}"),
            net,
            &format!("metered{k}_{terminal}"),
            dc(0.0),
        )
    };
    vec![
        source(0, "d", "iin"),
        source(0, "g", "iin"),
        source(0, "s", "DUT.X1.mid"),
        source(0, "b", "gnd"),
        nmos(
            "METERED0",
            ["metered0_d", "metered0_g", "metered0_s", "metered0_b"],
            1,
        ),
        source(1, "d", "DUT.X1.mid"),
        source(1, "g", "DUT.X1.mid"),
        source(1, "s", "gnd"),
        source(1, "b", "gnd"),
        nmos(
            "METERED1",
            ["metered1_d", "metered1_g", "metered1_s", "metered1_b"],
            1,
        ),
    ]
}

/// Replaces operating_point_test.py's
/// `MeteredTest.test_a_transient_of_the_devices_placed_in_the_bench`, of
/// its transformation: the block's devices, at every level of its
/// hierarchy, placed in a copy of the bench, each terminal through a 0 V
/// source, its nets inside instances the bench's by their paths; the
/// bench's other parts kept, a block that it places too, whose module the
/// copy keeps; and the operating point probes the net inside the block.
#[test]
fn a_transient_of_the_devices_placed_in_the_bench() {
    let dut = nested();
    let bench = pulsed(false);
    assert_eq!(
        current_probes(&bench, &dut),
        Ok(vec!["DUT/X1/mid".to_string()])
    );
    let found = metered(&bench, &dut).expect("the metered copy");
    let original = |name: &str| -> Device {
        let netlist = match &bench.modules.last().expect("the bench").body {
            Some(module::Body::Netlist(netlist)) => netlist,
            _ => unreachable!("the bench's netlist"),
        };
        netlist
            .devices
            .iter()
            .find(|d| d.name == name)
            .cloned()
            .expect("the bench's device")
    };
    let mut devices: Vec<Device> = ["VDD", "IIN", "CIN", "IOTHER"]
        .into_iter()
        .map(original)
        .collect();
    devices.extend(metered_devices());
    let expected = built(
        "metered",
        vec![ground("gnd")],
        &[
            "DUT.X1.mid",
            "gnd",
            "iin",
            "metered0_b",
            "metered0_d",
            "metered0_g",
            "metered0_s",
            "metered1_b",
            "metered1_d",
            "metered1_g",
            "metered1_s",
            "other",
            "vdd",
        ],
        vec![instance(
            "LOAD",
            "stack",
            &[("iin", "other"), ("vss", "gnd")],
        )],
        devices,
        stack().modules,
    );
    assert_eq!(found, expected);
}

/// `metered_paths`' paths and their vectors, `(path, net)` each of a net,
/// `(path, source)` each of a terminal's current and `(path, net)` each of a
/// terminal's or a port's voltage.
fn paths_of(
    nets: &[(&str, &str)],
    currents: &[(&str, &str)],
    readings: &[(&str, &str)],
) -> Vec<MeteredPath> {
    let net = |(path, net): &(&str, &str)| MeteredPath {
        path: path.to_string(),
        vector: MeteredVector::Net(net.to_string()),
    };
    let current = |(path, source): &(&str, &str)| MeteredPath {
        path: path.to_string(),
        vector: MeteredVector::Source(source.to_string()),
    };
    let reading = |(path, net): &(&str, &str)| MeteredPath {
        path: path.to_string(),
        vector: MeteredVector::Reading(net.to_string()),
    };
    nets.iter()
        .map(net)
        .chain(currents.iter().map(current))
        .chain(readings.iter().map(reading))
        .collect()
}

/// Each path into the block that a simulation of the metered testbench
/// keeps names its vector there: a net inside the block, "DUT/X1/mid", is
/// the testbench's net of its path, which the metered copy places; a port of
/// the block, "DUT/iin", the net that it is on, the ground's among them; a
/// port of an instance inside the block, X1's iin, is the net of the module
/// that holds it, and no path of its own; and each device's terminal,
/// "DUT/X1/M1.d", the current through its 0 V source, by the device's
/// number in the metered copy; and the voltage at each terminal but a body
/// and at each pin of an instance inside the block, "DUT/X1.iin", the net
/// that it is on (proposals/done/names_and_terminals.md, step 5), the ground's
/// by its name. Each net and each source is the metered copy's own.
#[test]
fn each_path_names_its_vector_in_the_metered_testbench() {
    let terminals = |k: usize, path: &str| -> Vec<(String, String)> {
        ["d", "g", "s", "b"]
            .iter()
            .map(|terminal| {
                (
                    format!("{path}.{terminal}"),
                    format!("VMETERED{k}_{terminal}"),
                )
            })
            .collect()
    };
    let cases = [
        (
            nested(),
            pulsed(false),
            vec![
                ("DUT/X1/mid", "DUT.X1.mid"),
                ("DUT/iin", "iin"),
                ("DUT/vss", "gnd"),
            ],
            [terminals(0, "DUT/X1/M1"), terminals(1, "DUT/X1/M2")].concat(),
            vec![
                ("DUT/X1/M1.d", "iin"),
                ("DUT/X1/M1.g", "iin"),
                ("DUT/X1/M1.s", "DUT.X1.mid"),
                ("DUT/X1/M2.d", "DUT.X1.mid"),
                ("DUT/X1/M2.g", "DUT.X1.mid"),
                ("DUT/X1/M2.s", "gnd"),
                ("DUT/X1.iin", "iin"),
                ("DUT/X1.vss", "gnd"),
            ],
        ),
        (
            mirror(),
            fed(&mirror()),
            vec![("DUT/iin", "iin"), ("DUT/iout", "iout"), ("DUT/vss", "gnd")],
            [terminals(0, "DUT/M1"), terminals(1, "DUT/M2")].concat(),
            vec![
                ("DUT/M1.d", "iin"),
                ("DUT/M1.g", "iin"),
                ("DUT/M1.s", "gnd"),
                ("DUT/M2.d", "iout"),
                ("DUT/M2.g", "iin"),
                ("DUT/M2.s", "gnd"),
            ],
        ),
    ];
    for (dut, bench, nets, currents, readings) in cases {
        let currents: Vec<(&str, &str)> = currents
            .iter()
            .map(|(path, source)| (path.as_str(), source.as_str()))
            .collect();
        let found = metered_paths(&bench, &dut).expect("the paths");
        assert_eq!(found, paths_of(&nets, &currents, &readings));
        let copy = metered(&bench, &dut).expect("the metered copy");
        let Some(module::Body::Netlist(netlist)) = &copy
            .modules
            .iter()
            .find(|found| found.name == copy.top)
            .expect("the copy's testbench")
            .body
        else {
            unreachable!("the copy's netlist")
        };
        for found in &found {
            match &found.vector {
                MeteredVector::Net(net) | MeteredVector::Reading(net) => {
                    assert!(netlist.nets.contains(net), "{net}");
                }
                MeteredVector::Source(source) => assert!(
                    netlist.devices.iter().any(|device| &device.name == source),
                    "{source}"
                ),
            }
        }
    }
    assert_eq!(
        metered_paths(&pulsed(false), &mirror()),
        Err(refused(
            "the operating point's testbench pulsed places mirror 0 times; it is to place it once"
        ))
    );
}

/// Replaces operating_point_test.py's
/// `MeteredTest.test_a_bench_with_a_net_named_as_one_inside`: a net of the
/// bench named as one inside the block, which the copy would join, is
/// refused, naming it.
#[test]
fn a_bench_with_a_net_named_as_one_inside() {
    assert_eq!(
        metered(&pulsed(true), &nested()),
        Err(refused(
            "pulsed has nets named as nets inside DUT, DUT.X1.mid, which the metered copy \
             would join"
        ))
    );
}

/// The bench's parts are copied as `Netlist.place` places them, its
/// devices and then its instances, each refused in its order before the
/// copy's nets are held apart: a part of a name that isn't a part's, of the
/// bench with a net named as one inside the block too; an instance's port
/// that its module lacks; and one on no net.
#[test]
fn a_bench_part_that_place_refuses_is_refused_first() {
    let dut = nested();
    let edited = |change: &dyn Fn(&mut circuit_rust_proto::ledare::Netlist)| {
        let mut bench = pulsed(true);
        if let Some(module::Body::Netlist(netlist)) =
            &mut bench.modules.last_mut().expect("the bench").body
        {
            change(netlist);
        }
        metered(&bench, &dut)
    };
    assert_eq!(
        edited(&|netlist| netlist.devices[0].name = "bad-name".to_string()),
        Err(refused("invalid part name 'bad-name'"))
    );
    let load = |netlist: &mut circuit_rust_proto::ledare::Netlist| -> usize {
        netlist
            .instances
            .iter()
            .position(|i| i.name == "LOAD")
            .expect("LOAD")
    };
    assert_eq!(
        edited(&|netlist| {
            let at = load(netlist);
            netlist.instances[at]
                .connections
                .push(circuit_rust_proto::ledare::Connection {
                    port: "x".to_string(),
                    net: "other".to_string(),
                    ..Default::default()
                });
        }),
        Err(refused(
            "part LOAD has no connection x (its connections are iin, vss)"
        ))
    );
    assert_eq!(
        edited(&|netlist| {
            let at = load(netlist);
            netlist.instances[at]
                .connections
                .retain(|c| c.port != "vss");
        }),
        Err(refused("connection vss of part LOAD is not connected"))
    );
}

/// A part of the bench named as the copy names one of the block's devices
/// is refused, as `Netlist.place` refuses a name given twice; its ports are
/// the bench's, by their names, directions and roles alone.
#[test]
fn the_metered_copy_names_each_part_once() {
    let dut = nested();
    let mut bench = pulsed(false);
    if let Some(module::Body::Netlist(netlist)) = &mut bench.modules.last_mut().expect("bench").body
    {
        netlist
            .devices
            .push(vsource("METERED1", "vdd", "gnd", dc(1.0)));
    }
    assert_eq!(
        metered(&bench, &dut),
        Err(refused("part METERED1 is placed more than once"))
    );
    let mut annotated = pulsed(false);
    let top = annotated.modules.last_mut().expect("bench");
    top.ports[0].complement = "x".to_string();
    top.ports[0].group = "g".to_string();
    let found = metered(&annotated, &dut).expect("the metered copy");
    assert_eq!(found, metered(&pulsed(false), &dut).expect("the copy"));
}

/// Of a held device's terminals, a net that the operating point doesn't
/// give is refused as `Result.v` refuses it, naming the vectors that it
/// has.
#[test]
fn a_held_net_that_the_point_lacks() {
    let point = analysis("Operating Point", &[("v(iin)", &[0.75])]);
    assert_eq!(
        held_devices(&fed(&mirror()), &mirror(), &point),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'v(iout)' in the results (they have: v(iin)); nets inside instances \
             must be named in the simulation's probes"
        ))
    );
}

/// The units' testbench: two fingers of the unit's cell, finger width and
/// length, each diode-connected, its source and bulk on ground, fed into
/// an NMOS's drain and out of a PMOS's.
#[test]
fn a_units_bench_feeds_each_finger_its_current() {
    for (polarity, feeds) in [
        (Polarity::NMOS, [("gnd", "g1"), ("gnd", "g2")]),
        (Polarity::PMOS, [("g1", "gnd"), ("g2", "gnd")]),
    ] {
        let mut given = unit(polarity);
        // What a unit carries beside its size the bench drops.
        given.fingers = 4;
        given.multiplier = 3;
        given.d = "x".to_string();
        let finger = |name: &str, net: &str| Device {
            name: name.to_string(),
            kind: Some(device::Kind::Mosfet(Box::new(
                circuit_rust_proto::ledare::Mosfet {
                    d: net.to_string(),
                    g: net.to_string(),
                    s: "gnd".to_string(),
                    b: "gnd".to_string(),
                    ..unit(polarity)
                },
            ))),
            ..Default::default()
        };
        let expected = built(
            "units",
            vec![ground("gnd")],
            &["g1", "g2", "gnd"],
            vec![],
            vec![
                finger("M1", "g1"),
                isource("I1", feeds[0].0, feeds[0].1, 5e-6),
                finger("M2", "g2"),
                isource("I2", feeds[1].0, feeds[1].1, 5e-6),
            ],
            vec![],
        );
        assert_eq!(unit_bench(&given, 5e-6), Ok(expected));
    }
}

/// A resistor of the PDK's, the unit of a matched group.
fn resistor() -> Device {
    Device {
        name: "unit".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 10000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A capacitor of the PDK's, the unit of a matched group.
fn capacitor() -> Device {
    Device {
        name: "unit".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The passive units' testbench: two units, each from its own net to
/// ground, its body on ground, driven by 1 V at DC of a resistor, of AC of
/// a capacitor; and its analysis, an operating point, or an AC analysis at
/// 1 MHz alone.
#[test]
fn a_passive_bench_drives_each_unit() {
    let source = |name: &str, net: &str, dc: f64, ac: f64| {
        vsource(
            name,
            net,
            "gnd",
            SourceValue {
                dc,
                ac_magnitude: ac,
                ..Default::default()
            },
        )
    };
    let placed = |unit: &Device, name: &str, net: &str| -> Device {
        let mut found = unit.clone();
        found.name = name.to_string();
        match &mut found.kind {
            Some(device::Kind::PdkResistor(r)) => {
                r.a = net.to_string();
                r.b = "gnd".to_string();
                r.body = "gnd".to_string();
            }
            Some(device::Kind::PdkCapacitor(c)) => {
                c.a = net.to_string();
                c.b = "gnd".to_string();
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
            | None => unreachable!("a passive unit"),
        }
        found
    };
    let hertz = || {
        MessageField::some(Quantity {
            value: Some(1e6),
            unit: Some("Hz".to_string()),
            ..Default::default()
        })
    };
    for (unit, (dc, ac), analysis) in [
        (
            resistor(),
            (1.0, 0.0),
            compile::analysis::Kind::Op(Box::default()),
        ),
        (
            capacitor(),
            (0.0, 1.0),
            compile::analysis::Kind::Ac(Box::new(compile::Ac {
                start: hertz(),
                stop: hertz(),
                points_per_decade: 1,
                ..Default::default()
            })),
        ),
    ] {
        let expected = built(
            "passive_units",
            vec![ground("gnd")],
            &["gnd", "n1", "n2"],
            vec![],
            vec![
                source("V1", "n1", dc, ac),
                placed(&unit, "U1", "n1"),
                source("V2", "n2", dc, ac),
                placed(&unit, "U2", "n2"),
            ],
            vec![],
        );
        assert_eq!(passive_bench(&unit), Ok(expected));
        assert_eq!(
            passive_analyses(&unit),
            Ok(vec![compile::Analysis {
                kind: Some(analysis),
                ..Default::default()
            }])
        );
    }
}

/// Of a device that is no resistor or capacitor of the PDK's, the units'
/// testbench is refused as the Python refuses it: a kind without two ends
/// by its assertion, another kind as having no units, and a device of no
/// kind; and so is its analysis, without the assertion.
#[test]
fn a_device_without_units_is_refused() {
    let diode = Device {
        name: "D1".to_string(),
        kind: Some(device::Kind::PdkDiode(Box::default())),
        ..Default::default()
    };
    let none = Device {
        name: "bare".to_string(),
        ..Default::default()
    };
    let mosfet = nmos("M1", ["d", "g", "s", "b"], 1);
    assert_eq!(
        passive_bench(&diode),
        Err(Raised::new(Class::AssertionError, "pdk_diode has two ends"))
    );
    assert_eq!(
        passive_analyses(&diode),
        Err(refused("pdk_diode has no units to compare"))
    );
    for found in [
        passive_bench(&mosfet),
        passive_analyses(&mosfet).map(|_| Package::default()),
    ] {
        assert_eq!(found, Err(refused("mosfet has no units to compare")));
    }
    for found in [
        passive_bench(&none),
        passive_analyses(&none).map(|_| Package::default()),
    ] {
        assert_eq!(found, Err(refused("device 'bare' has no kind")));
    }
}

/// Under `Metering::ResistorsOnly`, MOSFETs, capacitors and diodes are placed
/// flat as `METERED<k>` directly on their circuit nets with zero 0 V sources
/// and no synthetic `metered*` nets; only `PdkResistor`s receive 0 V meters,
/// keeping their `flat_devices` indices `k` intact.
#[test]
fn resistors_only_metering_meters_only_pdk_resistors() {
    // MOSFET-only nested block: zero meters, empty unsaved_nets, no Source paths.
    let dut = nested();
    let bench_pkg = pulsed(false);
    let unmetered =
        metered_with_mode(&bench_pkg, &dut, Metering::ResistorsOnly).expect("unmetered copy");
    assert!(!unmetered.has_meters);
    assert!(unmetered.unsaved_nets.is_empty());
    let Some(module::Body::Netlist(netlist)) = &unmetered
        .package
        .modules
        .iter()
        .find(|m| m.name == unmetered.package.top)
        .expect("top")
        .body
    else {
        panic!("netlist");
    };
    assert!(
        netlist
            .devices
            .iter()
            .all(|d| !d.name.starts_with("VMETERED"))
    );
    assert!(netlist.nets.iter().all(|n| !n.starts_with("metered")));
    // METERED0 and METERED1 are placed directly on their flat_net nets.
    let m0 = netlist
        .devices
        .iter()
        .find(|d| d.name == "METERED0")
        .expect("METERED0");
    let Some(device::Kind::Mosfet(m0)) = &m0.kind else {
        panic!("mosfet");
    };
    assert_eq!(
        (m0.d.as_str(), m0.g.as_str(), m0.s.as_str(), m0.b.as_str()),
        ("iin", "iin", "DUT.X1.mid", "gnd")
    );
    let paths = metered_paths_with_mode(&bench_pkg, &dut, Metering::ResistorsOnly)
        .expect("unmetered paths");
    assert!(
        paths
            .iter()
            .all(|p| !matches!(p.vector, MeteredVector::Source(_)))
    );
    assert!(paths.contains(&MeteredPath {
        path: "DUT/X1/mid".to_string(),
        vector: MeteredVector::Net("DUT.X1.mid".to_string()),
    }));
    assert!(paths.contains(&MeteredPath {
        path: "DUT/X1/M1.s".to_string(),
        vector: MeteredVector::Reading("DUT.X1.mid".to_string()),
    }));

    // Mixed block: M1 (k=0, MOSFET), R1 (k=1, PdkResistor), C1 (k=2, PdkCapacitor).
    // Only R1 gets VMETERED1_* sources and unsaved nets; M1 and C1 connect directly.
    let mixed = package(
        "mixed",
        vec![built_module(
            "mixed",
            module::Kind::MANUFACTURABLE,
            vec![
                Port {
                    name: "in".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    ..Default::default()
                },
                ground("vss"),
            ],
            &["in", "mid", "vss"],
            vec![],
            vec![
                nmos("M1", ["in", "in", "mid", "vss"], 1),
                Device {
                    name: "R1".to_string(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        a: "mid".to_string(),
                        b: "vss".to_string(),
                        body: "vss".to_string(),
                        cell: "ppolyf_u_1k".to_string(),
                        device_class: "poly_high".to_string(),
                        width_nm: 1000,
                        length_nm: 10000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "C1".to_string(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                        a: "mid".to_string(),
                        b: "vss".to_string(),
                        cell: "cap_mim".to_string(),
                        device_class: "mim_capacitor".to_string(),
                        width_nm: 5000,
                        length_nm: 5000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
        )],
    );
    let mixed_bench = bench(
        "mixed_bench",
        &mixed,
        &["in", "gnd"],
        vec![instance("DUT", "mixed", &[("in", "in"), ("vss", "gnd")])],
        vec![vsource("VIN", "in", "gnd", dc(1.8))],
    );
    let res_only =
        metered_with_mode(&mixed_bench, &mixed, Metering::ResistorsOnly).expect("res only");
    assert!(res_only.has_meters);
    assert_eq!(
        res_only.unsaved_nets,
        vec!["metered1_a", "metered1_b", "metered1_body"]
    );
    let Some(module::Body::Netlist(mixed_netlist)) = &res_only
        .package
        .modules
        .iter()
        .find(|m| m.name == res_only.package.top)
        .expect("top")
        .body
    else {
        panic!("netlist");
    };
    let sources: Vec<&str> = mixed_netlist
        .devices
        .iter()
        .filter(|d| d.name.starts_with("VMETERED"))
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(
        sources,
        vec!["VMETERED1_a", "VMETERED1_b", "VMETERED1_body"]
    );
    // METERED0 (M1) and METERED2 (C1) keep their flat indices and direct nets.
    let m2 = mixed_netlist
        .devices
        .iter()
        .find(|d| d.name == "METERED2")
        .expect("METERED2");
    let Some(device::Kind::PdkCapacitor(c1)) = &m2.kind else {
        panic!("pdk cap");
    };
    assert_eq!((c1.a.as_str(), c1.b.as_str()), ("DUT.mid", "gnd"));
    let mixed_paths =
        metered_paths_with_mode(&mixed_bench, &mixed, Metering::ResistorsOnly).expect("paths");
    let published_sources: Vec<(&str, &str)> = mixed_paths
        .iter()
        .filter_map(|p| match &p.vector {
            MeteredVector::Source(s) => Some((p.path.as_str(), s.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        published_sources,
        vec![
            ("DUT/R1.a", "VMETERED1_a"),
            ("DUT/R1.b", "VMETERED1_b"),
            ("DUT/R1.body", "VMETERED1_body"),
        ]
    );
}
