// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `meters.rs` (`metered`): the pins that a terminal is, the
//! copies on their paths, the meters in the testbench, the nodes that they
//! carry up, and the refusals.

use buffa::EnumValue;
use circuit_rust_proto::ledare::{
    Device, Package, PdkCapacitor, PdkResistor, Polarity, SourceValue, device, module,
};
use compile_rust_proto::ledare::sim as compile;

use super::{Lifted, metered};
use crate::adapt::extract_fixture;
use crate::adapt_tests::{
    amplifier_bench, card_nets, connection, device_of, extracted_bench, instance_in, instance_of,
    module_of, netlist_of, place_proto, qty,
};
use crate::gradient::{Gradient, Parameter, Polarity as GradientPolarity};

/// `path`'s terminals metered of `fixture`, a fixture as built.
fn metering(
    fixture: &compile::Fixture,
    paths: &[&str],
) -> Result<(crate::adapt::ExtractedFixture, super::Meters), String> {
    let found = extract_fixture(fixture).expect("the fixture");
    let paths: Vec<String> = paths.iter().map(|path| (*path).to_string()).collect();
    metered(&found, &paths)
}

/// The meter `name` of `package`'s testbench: its positive and its negative
/// side, and its value.
fn meter(package: &Package, name: &str) -> (String, String, SourceValue) {
    let top = module_of(package, &package.top);
    let Some(device::Kind::VoltageSource(source)) = &device_of(top, name).kind else {
        panic!("{name} is a voltage source");
    };
    (
        source.p.clone(),
        source.n.clone(),
        source.value.as_option().cloned().unwrap_or_default(),
    )
}

#[test]
fn a_meter_of_a_drain_on_a_net_of_the_blocks_own_carries_the_net_up() {
    let (found, meters) = metering(&amplifier_bench(), &["DUT/M1.d"]).expect("metered");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    assert!(package.top.starts_with("bench_") && package.top != "bench_0123456789ab");
    // M1's drain on a node of its own, which the block's copy carries up
    // beside `mid`, a net of its own, which wasn't a port.
    let dut = instance_in(top, "DUT");
    assert!(dut.module.starts_with("amp_") && dut.module != "amp_0123456789ab");
    let amp = module_of(package, &dut.module);
    let Some(device::Kind::Mosfet(m1)) = &device_of(amp, "M1").kind else {
        panic!("a MOSFET");
    };
    assert_eq!((m1.d.as_str(), m1.g.as_str()), ("M1_d", "inp"));
    let ports: Vec<&str> = amp.ports.iter().map(|port| port.name.as_str()).collect();
    assert_eq!(ports, ["inp", "out", "vdd", "vss", "M1_d", "mid"]);
    // The children of `mid`, X1 and X2, keep their module, which a meter of
    // M1 doesn't edit.
    assert_eq!(instance_in(amp, "X1").module, "stage_0123456789ab");
    // The testbench joins them by the meter, its positive side on the node
    // that the pin was on, 0 V and no AC.
    assert_eq!(connection(dut, "M1_d"), "M1_d");
    assert_eq!(connection(dut, "mid"), "mid");
    let (p, n, value) = meter(package, "meter_M1_d");
    assert_eq!((p.as_str(), n.as_str()), ("mid", "M1_d"));
    assert_eq!(value, SourceValue::default());
    assert_eq!(
        meters.terms,
        [("DUT/M1.d".to_string(), vec!["meter_M1_d".to_string()])]
    );
    assert_eq!(meters.added, ["M1_d", "mid"]);
    assert_eq!(
        meters.lifted,
        [Lifted {
            inside: vec!["DUT".to_string()],
            node: "mid".to_string(),
            net: "mid".to_string(),
        }]
    );
    assert_eq!(meters.lifted(&["DUT"], "mid"), Some("mid"));
    assert_eq!(meters.lifted_vector("v(xDUT.mid)"), Some("mid"));
    assert_eq!(meters.lifted_vector("v(xDUT.out)"), None);
    // The fixture as written is the one that the probes walk.
    assert_eq!(
        meters.written,
        extract_fixture(&amplifier_bench()).unwrap().testbench
    );
    // The original block goes, its places moving to its copy; every device
    // and instance keeps its name.
    assert!(!package.modules.iter().any(|m| m.name == "amp_0123456789ab"));
    assert_eq!(
        found
            .places
            .iter()
            .map(|(m, _)| m.as_str())
            .collect::<Vec<_>>(),
        [dut.module.as_str()]
    );
    let names: Vec<&str> = netlist_of(amp)
        .devices
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(names, ["M1"]);
}

#[test]
fn a_meter_of_a_terminal_on_a_port_joins_the_testbenchs_net() {
    let (found, meters) = metering(&amplifier_bench(), &["DUT/M1.g"]).expect("metered");
    let package = &found.testbench;
    let (p, n, _) = meter(package, "meter_M1_g");
    // `inp` is a port of the block, whose instance's connection serves: no
    // node is carried up but the pin's own.
    assert_eq!((p.as_str(), n.as_str()), ("inp", "M1_g"));
    assert_eq!(meters.added, ["M1_g"]);
    assert!(meters.lifted.is_empty());
    // Every other source of the testbench keeps its AC value, as a meter
    // quiets nothing.
    let top = module_of(package, &package.top);
    let Some(device::Kind::VoltageSource(vin)) = &device_of(top, "VIN").kind else {
        panic!("a voltage source");
    };
    assert_eq!(vin.value.as_option().unwrap().ac_magnitude, 1.0);
}

#[test]
fn meters_of_one_module_share_its_copy_and_identical_edits_share_one_copy() {
    // M1's drain and gate in one copy of the block; M3's gate in each of
    // X1 and X2, the same edit of one module, in one copy of it.
    let (found, meters) = metering(
        &amplifier_bench(),
        &["DUT/M1.d", "DUT/M1.g", "DUT/X1/M3.g", "DUT/X2/M3.g"],
    )
    .expect("metered");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    let (x1, x2) = (instance_in(amp, "X1"), instance_in(amp, "X2"));
    assert!(x1.module.starts_with("stage_") && x1.module != "stage_0123456789ab");
    assert_eq!(x1.module, x2.module);
    let stage = module_of(package, &x1.module);
    let Some(device::Kind::Mosfet(m3)) = &device_of(stage, "M3").kind else {
        panic!("a MOSFET");
    };
    assert_eq!(m3.g, "M3_g");
    // `a` is a port of the child already; its net in the block, `mid`, is
    // carried up once, which both M3s' gates and M1's drain were on.
    assert_eq!(connection(x1, "M3_g"), "M3_g");
    assert_eq!(connection(x2, "M3_g"), "M3_g_1");
    assert_eq!(connection(x1, "a"), "mid");
    let ports: Vec<&str> = amp.ports.iter().map(|port| port.name.as_str()).collect();
    assert_eq!(
        ports,
        [
            "inp", "out", "vdd", "vss", "M1_d", "mid", "M1_g", "M3_g", "M3_g_1"
        ]
    );
    let sources: Vec<(&str, Vec<&str>)> = meters
        .terms
        .iter()
        .map(|(path, sources)| (path.as_str(), sources.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        sources,
        [
            ("DUT/M1.d", vec!["meter_M1_d"]),
            ("DUT/M1.g", vec!["meter_M1_g"]),
            ("DUT/X1/M3.g", vec!["meter_M3_g"]),
            ("DUT/X2/M3.g", vec!["meter_M3_g_1"]),
        ]
    );
    for (name, p) in [
        ("meter_M1_d", "mid"),
        ("meter_M1_g", "inp"),
        ("meter_M3_g", "mid"),
        ("meter_M3_g_1", "mid"),
    ] {
        assert_eq!(meter(package, name).0, p, "{name}");
    }
    // The stage's original goes, as no instance reaches it any more.
    assert!(
        !package
            .modules
            .iter()
            .any(|m| m.name == "stage_0123456789ab")
    );
}

#[test]
fn a_pdk_resistors_and_capacitors_terminals_are_metered_before_layout() {
    let mut bench = amplifier_bench();
    let package = bench.testbench.as_option_mut().unwrap();
    let amp = package
        .modules
        .iter_mut()
        .find(|m| m.name == "amp_0123456789ab")
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut amp.body else {
        unreachable!("a netlist");
    };
    netlist.devices.push(Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "mid".to_string(),
            b: "vdd".to_string(),
            body: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    netlist.devices.push(Device {
        name: "C1".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: "out".to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let (found, _) = metering(&bench, &["DUT/C1.a", "DUT/R1.a", "DUT/R1.body"]).expect("metered");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    let Some(device::Kind::PdkResistor(r1)) = &device_of(amp, "R1").kind else {
        panic!("a PDK resistor");
    };
    assert_eq!(
        (r1.a.as_str(), r1.b.as_str(), r1.body.as_str()),
        ("R1_a", "vdd", "R1_body")
    );
    let Some(device::Kind::PdkCapacitor(c1)) = &device_of(amp, "C1").kind else {
        panic!("a PDK capacitor");
    };
    assert_eq!((c1.a.as_str(), c1.b.as_str()), ("C1_a", "vss"));
    assert_eq!(meter(package, "meter_R1_body").0, "vss");
    assert_eq!(meter(package, "meter_C1_a").0, "out");
}

#[test]
fn a_meter_after_layout_meters_each_finger_by_the_net_of_its_channel_pin() {
    // M1's fingers X1 and X2, X2's drain and source swapped by the
    // extraction: each finger's drain is a pin of its own, X1's at its
    // card's drain, X2's at its card's source, each carried up beside the
    // piece of `mid` that it was on.
    let (found, meters) = metering(&extracted_bench(true), &["DUT/M1.d"]).expect("metered");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let dut = instance_in(top, "DUT");
    let amp = module_of(package, &dut.module);
    assert_eq!(card_nets(amp, "X1"), ["M1_d", "inp.t1", "vss", "vss"]);
    assert_eq!(card_nets(amp, "X2"), ["vss", "inp.t2", "M1_d_1", "vss"]);
    // Every other card as the extraction wrote it.
    assert_eq!(card_nets(amp, "R4"), ["mid.t1", "mid"]);
    let ports: Vec<&str> = amp.ports.iter().map(|port| port.name.as_str()).collect();
    assert_eq!(
        ports,
        [
            "inp", "out", "vdd", "vss", "M1_d", "mid.t1", "M1_d_1", "mid.t2"
        ]
    );
    assert_eq!(connection(dut, "mid.t1"), "mid_t1");
    assert_eq!(
        meters.terms,
        [(
            "DUT/M1.d".to_string(),
            vec!["meter_M1_d".to_string(), "meter_M1_d_1".to_string()]
        )]
    );
    assert_eq!(meter(package, "meter_M1_d").0, "mid_t1");
    assert_eq!(meter(package, "meter_M1_d_1").0, "mid_t2");
    assert_eq!(meters.lifted(&["DUT"], "mid.t2"), Some("mid_t2"));
    assert_eq!(meters.lifted_vector("v(xDUT.mid.t1)"), Some("mid_t1"));
    // The block's places and schematic move to its copy.
    assert!(found.schematics.contains_key(&dut.module));

    // A gate and a body by their position, each on the device's net.
    let (found, meters) =
        metering(&extracted_bench(true), &["DUT/M1.g", "DUT/M1.b"]).expect("metered");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    assert_eq!(card_nets(amp, "X1"), ["mid.t1", "M1_g", "vss", "M1_b"]);
    assert_eq!(card_nets(amp, "X2"), ["vss", "M1_g_1", "mid.t2", "M1_b_1"]);
    assert_eq!(meters.terms[1].1, ["meter_M1_b", "meter_M1_b_1"]);
    assert_eq!(meter(package, "meter_M1_b").0, "vss");
}

#[test]
fn a_meter_after_layout_refuses_what_it_cant_attribute() {
    // A device whose drain and source share a net: every finger's channel
    // pins are on it.
    let mut shared = extracted_bench(true);
    let schematic = shared.annotated[0].schematic.as_option_mut().unwrap();
    let amp = schematic
        .modules
        .iter_mut()
        .find(|m| m.name == "amp_0123456789ab")
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut amp.body else {
        unreachable!("a netlist");
    };
    let Some(device::Kind::Mosfet(m1)) = &mut netlist.devices[0].kind else {
        unreachable!("M1");
    };
    m1.s = m1.d.clone();
    let refused = metering(&shared, &["DUT/M1.d"]).expect_err("shared");
    assert_eq!(
        refused,
        "terminal 'DUT/M1.d': M1's drain and source are both on mid, so that a finger's channel \
         pin on it may be either, which the extraction doesn't say"
    );
    // Without places.
    let refused = metering(&extracted_bench(false), &["DUT/M1.g"]).expect_err("no places");
    assert!(
        refused.contains("carries no places of its fingers (`Annotated.places`), by which a meter after layout finds the cards that are M1's fingers"),
        "{refused}"
    );
    // A card that two places name.
    let mut twice = extracted_bench(true);
    twice.annotated[0]
        .places
        .as_option_mut()
        .unwrap()
        .places
        .push(compile::Place {
            instance: "X1".to_string(),
            ..place_proto("X1/M3", "nmos", qty(0.0, "m"), qty(0.0, "m"))
        });
    let refused = metering(&twice, &["DUT/M1.g"]).expect_err("twice");
    assert!(
        refused.contains("2 places of amp_0123456789ab name X1"),
        "{refused}"
    );
    // A place of a card that the block lacks.
    let mut missing = extracted_bench(true);
    missing.annotated[0].places.as_option_mut().unwrap().places[1].instance = "X9".to_string();
    let refused = metering(&missing, &["DUT/M1.g"]).expect_err("missing");
    assert!(
        refused.contains("names a card that amp_0123456789ab lacks"),
        "{refused}"
    );
    // A finger whose gate is on another net.
    let mut mismatched = extracted_bench(true);
    mismatched.annotated[0]
        .places
        .as_option_mut()
        .unwrap()
        .places[2]
        .device = "M1".to_string();
    let refused = metering(&mismatched, &["DUT/M1.g"]).expect_err("mismatched");
    assert!(
        refused.contains(
            "names a card whose gate is on mid.t3, a node of mid, where M1's gate is on inp"
        ),
        "{refused}"
    );
}

#[test]
fn a_meter_after_layout_refuses_a_passive() {
    let mut bench = extracted_bench(true);
    let schematic = bench.annotated[0].schematic.as_option_mut().unwrap();
    let amp = schematic
        .modules
        .iter_mut()
        .find(|m| m.name == "amp_0123456789ab")
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut amp.body else {
        unreachable!("a netlist");
    };
    netlist.devices.push(Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "mid".to_string(),
            b: "vdd".to_string(),
            body: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert_eq!(
        metering(&bench, &["DUT/R1.a"]).expect_err("a passive"),
        "terminal 'DUT/R1.a': 'R1', a PDK resistor, is inside a block extracted from its layout, \
         whose passives' cards no place names, by which a meter would find them: a look meters \
         a passive's terminal before layout alone"
    );
}

#[test]
fn a_meter_refuses_what_its_walk_refuses() {
    for (path, refusal) in [
        ("DUT/M9.d", "amp_0123456789ab has no device 'M9'"),
        (
            "DUT/M1.q",
            "isn't a terminal of 'M1', a MOSFET, that a look meters",
        ),
        ("VIN.p", "isn't inside an instance of the testbench"),
    ] {
        let refused = metering(&amplifier_bench(), &[path]).expect_err(path);
        assert!(refused.contains(refusal), "{path}: {refused}");
    }
    // The value of a meter is 0 at DC with no AC: none of the testbench's
    // sources' values change.
    let (found, _) = metering(&amplifier_bench(), &["DUT/M1.s"]).expect("metered");
    let (_, _, value) = meter(&found.testbench, "meter_M1_s");
    assert_eq!(value, SourceValue::default());
}

/// A simulation's meters as the compile contract takes them
/// (`simulation_of`): a simulation that breaks a loop meters none, each
/// terminal once, and a metered simulation's transients solve on SPARSE
/// while its other analyses, and an unmetered transient, keep their solver.
#[test]
fn a_simulations_meters_are_held_to_the_contract() {
    use crate::adapt::{Analysis, MatrixSolver, simulation_of};
    use compile::analysis::Kind;
    let quantity = |value: f64, unit: &str| {
        buffa::MessageField::some(quantity_rust_proto::ledare::Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
    };
    let ac = compile::Analysis {
        kind: Some(Kind::Ac(Box::new(compile::Ac {
            start: quantity(1.0, "Hz"),
            stop: quantity(1e6, "Hz"),
            points_per_decade: 10,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tran = compile::Analysis {
        kind: Some(Kind::Tran(Box::new(compile::Tran {
            step: quantity(1e-9, "s"),
            stop: quantity(1e-6, "s"),
            method: buffa::EnumValue::Known(compile::tran::Method::TRAPEZOIDAL),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let broken = compile::Simulation {
        analyses: vec![ac.clone()],
        broken: vec!["DUT/M1.g".to_string()],
        meters: vec!["DUT/M1.d".to_string()],
        ..Default::default()
    };
    assert_eq!(
        simulation_of(&broken).expect_err("a break's meter"),
        "a simulation that breaks a loop at 'DUT/M1.g' meters no terminal of a look's, as its \
         two runs quiet every other source and its result is the loop gain at the break alone"
    );
    let twice = compile::Simulation {
        analyses: vec![tran.clone()],
        meters: vec!["DUT/M1.d".to_string(), "DUT/M1.d".to_string()],
        ..Default::default()
    };
    assert_eq!(
        simulation_of(&twice).expect_err("twice"),
        "a simulation meters 'DUT/M1.d' of a look's twice"
    );
    let solvers = |meters: Vec<String>| -> Vec<Option<MatrixSolver>> {
        simulation_of(&compile::Simulation {
            analyses: vec![ac.clone(), tran.clone()],
            meters,
            ..Default::default()
        })
        .expect("a simulation")
        .analyses
        .iter()
        .map(|analysis| match analysis {
            Analysis::Tran { solver, .. } => Some(*solver),
            _ => None,
        })
        .collect()
    };
    assert_eq!(
        solvers(vec!["DUT/M1.d".to_string()]),
        [None, Some(MatrixSolver::Sparse)]
    );
    assert_eq!(solvers(Vec::new()), [None, Some(MatrixSolver::Klu)]);
}

/// `package`'s MOSFET `name` of the module `module` made an NMOS.
fn nmos(package: &mut Package, module: &str, name: &str) {
    let found = (package.modules.iter_mut())
        .find(|found| found.name == module)
        .expect("the module");
    let Some(module::Body::Netlist(netlist)) = &mut found.body else {
        panic!("a netlist");
    };
    let device = (netlist.devices.iter_mut())
        .find(|device| device.name == name)
        .expect("the device");
    let Some(device::Kind::Mosfet(mosfet)) = &mut device.kind else {
        panic!("a MOSFET");
    };
    mosfet.polarity = EnumValue::Known(Polarity::NMOS);
}

/// A meter of an NMOS's gate under a gradient of the NMOS threshold is
/// refused, before layout and after, where its module places its fingers:
/// the deck would write each finger's gate through a source of the shift,
/// between the meter's node and the finger's pin. A gradient of the PMOS
/// threshold or of the current factor, none, a meter of the NMOS's drain,
/// and a meter of the gate of a bench's helper's NMOS, whose module places
/// none, which the writer writes unshifted, are no reason to refuse.
#[test]
fn a_meter_of_a_gate_that_a_threshold_gradient_shifts_is_refused() {
    let gradient =
        |parameter, polarity| Gradient::new(parameter, polarity, 1.0, 0.0, 10.0).unwrap();
    let mut before = amplifier_bench();
    nmos(
        before.testbench.as_option_mut().unwrap(),
        "amp_0123456789ab",
        "M1",
    );
    let mut after = extracted_bench(true);
    nmos(
        after.annotated[0].schematic.as_option_mut().unwrap(),
        "amp_0123456789ab",
        "M1",
    );
    for mut bench in [before, after] {
        helped(bench.testbench.as_option_mut().unwrap());
        let found = extract_fixture(&bench).expect("the fixture");
        let gate = ["DUT/M1.g".to_string()];
        let refused = super::gradient_refused(
            &found,
            &gate,
            Some(&gradient(Parameter::Threshold, GradientPolarity::Nmos)),
        )
        .expect_err("a shifted gate");
        assert!(
            refused.starts_with("terminal 'DUT/M1.g': a look meters the gate of 'M1'")
                && refused.contains("gradient of the NMOS threshold"),
            "{refused}"
        );
        for other in [
            Some(gradient(Parameter::Threshold, GradientPolarity::Pmos)),
            Some(gradient(Parameter::CurrentFactor, GradientPolarity::Nmos)),
            None,
        ] {
            assert_eq!(
                super::gradient_refused(&found, &gate, other.as_ref()),
                Ok(())
            );
        }
        for path in ["DUT/M1.d", "HELP/M3.g"] {
            assert_eq!(
                super::gradient_refused(
                    &found,
                    &[path.to_string()],
                    Some(&gradient(Parameter::Threshold, GradientPolarity::Nmos)),
                ),
                Ok(()),
                "{path}"
            );
        }
    }
}

/// `package`, a testbench, with a helper beside its block under test: an
/// instance `HELP` of a module of its own, a copy of the stage's, of an NMOS
/// `M3`, which no annotation places.
fn helped(package: &mut Package) {
    let mut helper = (package.modules.iter())
        .find(|found| found.name == "stage_0123456789ab")
        .expect("the stage")
        .clone();
    helper.name = "help_0123456789ab".to_string();
    package.modules.push(helper);
    nmos(package, "help_0123456789ab", "M3");
    let bench = (package.modules.iter_mut())
        .find(|found| found.name == "bench_0123456789ab")
        .expect("the bench");
    let Some(module::Body::Netlist(netlist)) = &mut bench.body else {
        panic!("a netlist");
    };
    netlist.instances.push(instance_of(
        "HELP",
        "help_0123456789ab",
        &[("a", "inp"), ("vss", "vss")],
    ));
}
