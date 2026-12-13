// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The loop gain at a break of a real block's fixture, end to end through
//! the ngspice simulator's two programs (`ngspice_compile` and `kernel`, on
//! the pinned ngspice and each PDK's models) and the runner's decoder
//! (`spec_decode::stages`): the OTA's `in_use` follower
//! (blocks/ota/ota.bench), whose `VIN` drives `inp` at 1 V AC, broken at
//! M2's gate on `inn` (proposals/done/loops_inside_blocks.md, "Before layout").
//! Only the probe excites the circuit, so its T is the same, to the bit, as
//! that of the follower with `VIN`'s AC zeroed by hand; and so is the T of
//! the follower whose `VIN`, at 1 V AC and 30°, is inside a module of the
//! testbench's, as that of the same with its AC zeroed by hand, each module
//! named by its content, and as the follower's own, to the solver's last
//! bits.
//!
//! Its arguments: `--pdk=<name>` with each PDK's files as
//! `--<file>=<name>=<path>`, and `--first=<name>=<path>`, the OTA's pool's
//! first round's requests and compile inputs on it (`pool_first_requests`),
//! each a runfiles path (`spec_solved_testing`).

mod broken_testing;

use buffa::EnumValue;
use buffa::MessageField;
use circuit::canonical;
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Netlist, Package, Port, device, module,
};
use compile_rust_proto::ledare::sim::{Analysis, Fixture, Simulation, analysis};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};

use broken_testing::{hertz, in_use, loop_gain};
use spec_solved_testing::{arguments, compiled_and_solved, directory};

/// `fixture` with `VIN`'s AC magnitude `ac`; panics where it hasn't the
/// source, or its AC magnitude isn't `was`.
fn with_vin_ac(fixture: &Fixture, was: f64, ac: f64) -> Fixture {
    let mut found = fixture.clone();
    let package = found.testbench.as_option_mut().expect("a testbench");
    let top = package.top.clone();
    let module = package
        .modules
        .iter_mut()
        .find(|module| module.name == top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("a testbench of a netlist");
    };
    let vin = netlist
        .devices
        .iter_mut()
        .find(|device| device.name == "VIN")
        .expect("VIN");
    let Some(device::Kind::VoltageSource(source)) = &mut vin.kind else {
        panic!("VIN, a voltage source");
    };
    let value = source.value.get_or_insert_default();
    assert_eq!(value.ac_magnitude, was, "VIN's AC magnitude");
    value.ac_magnitude = ac;
    found
}

/// `fixture` with its `VIN` inside a module of the testbench's own,
/// `drive_<module_hash[:12]>`, named by its content as a generated module
/// is, between its ports `p` and `n`, which an instance `XDRIVE` joins to
/// VIN's nets; VIN's AC magnitude `ac` and phase `phase`.
fn nested(fixture: &Fixture, ac: f64, phase: f64) -> Fixture {
    let mut found = with_vin_ac(fixture, 1.0, ac);
    let package = found.testbench.as_option_mut().expect("a testbench");
    let top = package.top.clone();
    let module = package
        .modules
        .iter_mut()
        .find(|module| module.name == top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("a testbench of a netlist");
    };
    let at = netlist
        .devices
        .iter()
        .position(|device| device.name == "VIN")
        .expect("VIN");
    let mut vin = netlist.devices.remove(at);
    let Some(device::Kind::VoltageSource(source)) = &mut vin.kind else {
        panic!("VIN, a voltage source");
    };
    let (p, n) = (source.p.clone(), source.n.clone());
    source.p = "p".to_string();
    source.n = "n".to_string();
    source.value.get_or_insert_default().ac_phase_degrees = phase;
    let port = |name: &str| Port {
        name: name.to_string(),
        ..Default::default()
    };
    let mut drive = Module {
        name: "drive".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![port("p"), port("n")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["n".to_string(), "p".to_string()],
            devices: vec![vin],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let alone = Package {
        modules: vec![drive.clone()],
        top: "drive".to_string(),
        ..Default::default()
    };
    let hash = canonical::module_hash(&alone, "drive").expect("its hash");
    drive.name = format!("drive_{}", &hash[..12]);
    let joined = |port: &str, net: &str| Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    netlist.instances.push(Instance {
        name: "XDRIVE".to_string(),
        module: drive.name.clone(),
        connections: vec![joined("n", &n), joined("p", &p)],
        ..Default::default()
    });
    netlist.instances.sort_by(|a, b| a.name.cmp(&b.name));
    package.modules.push(drive);
    package.modules.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The follower broken at M2's gate reads as with VIN's AC zeroed by hand.
fn main() {
    let arguments = arguments();
    for pdk in &arguments["pdk"] {
        let (as_is, planned) = in_use(&arguments, "first", pdk);
        let zeroed = with_vin_ac(&as_is, 1.0, 0.0);
        let driven = nested(&as_is, 1.0, 30.0);
        let driven_zeroed = nested(&as_is, 0.0, 0.0);
        let simulation = Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Ac(Box::new(
                    compile_rust_proto::ledare::sim::Ac {
                        start: hertz(1.0),
                        stop: hertz(10e9),
                        points_per_decade: 20,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            broken: vec!["DUT/M2.g".to_string()],
            ..Default::default()
        };
        let simulations = StageSimulations {
            fixtures: vec![as_is, zeroed, driven, driven_zeroed],
            simulations: [
                ("as_is", 0u32),
                ("zeroed", 1),
                ("nested", 2),
                ("nested_zeroed", 3),
            ]
            .map(|(invocation, fixture)| StageSimulation {
                invocation: invocation.to_string(),
                fixture,
                simulation: MessageField::some(simulation.clone()),
                ..planned.clone()
            })
            .to_vec(),
            ..Default::default()
        };
        let root = directory(&format!("broken_loop_{pdk}"));
        let (stages, index, sessions) = compiled_and_solved(&arguments, pdk, &simulations, &root);

        // One deck runs both injections, VIN's AC zeroed in it, of each
        // follower, its VIN in the testbench's own module or below it, and
        // the index names both runs' plots and the break's node and source.
        let [own, below] = sessions.as_slice() else {
            panic!(
                "{pdk}: {} sessions, where each two fixtures break alike",
                sessions.len()
            );
        };
        for session in [own, below] {
            let vin: Vec<&str> = session
                .deck
                .lines()
                .filter(|line| line.starts_with("VVIN "))
                .collect();
            assert!(vin.len() == 1 && !vin[0].contains(" AC "), "{pdk}: {vin:?}");
        }
        for located in &index.simulations {
            let outputs = located.outputs.as_option().expect("outputs");
            assert!(
                outputs.shunt.ends_with("_shunt.arrow"),
                "{pdk}: {outputs:?}"
            );
            let bindings = &index.bindings[located.bindings as usize];
            let probe = bindings.broken.as_option().expect("a break");
            let node = &probe.node.as_option().expect("its node").name;
            assert!(
                !bindings.nets.iter().any(|net| &net.name == node),
                "{pdk}: {node:?} bound as the fixture's"
            );
        }

        let (real, imaginary) = loop_gain(&stages, 0);
        assert_eq!(
            loop_gain(&stages, 1),
            (real.clone(), imaginary.clone()),
            "{pdk}"
        );
        let (nested_real, nested_imaginary) = loop_gain(&stages, 2);
        assert_eq!(
            loop_gain(&stages, 3),
            (nested_real.clone(), nested_imaginary.clone()),
            "{pdk}"
        );
        // The same circuit, its source a level down: the same T, but for
        // the order in which the solver meets its nodes.
        let worst = (0..real.len())
            .map(|at| {
                let difference =
                    (real[at] - nested_real[at]).hypot(imaginary[at] - nested_imaginary[at]);
                difference / real[at].hypot(imaginary[at])
            })
            .fold(0.0f64, f64::max);
        assert!(worst < 1e-9, "{pdk}: largest relative difference {worst:e}");
        // A loop gain: large and real at 1 Hz, and through 1 above it.
        assert!(
            real[0] > 100.0 && imaginary[0].abs() < 1e-2 * real[0],
            "{pdk}: {}",
            real[0]
        );
        let magnitude = |at: usize| real[at].hypot(imaginary[at]);
        assert!(
            (1..real.len()).any(|at| magnitude(at - 1) >= 1.0 && magnitude(at) < 1.0),
            "{pdk}: no crossover"
        );
        println!(
            "{pdk}: T at 1 Hz {:.6e}{:+.3e}j; nested VIN's T within {worst:.1e}",
            real[0], imaginary[0]
        );
    }
}
