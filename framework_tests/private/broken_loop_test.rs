// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The loop gain at a break of a real block's fixture, end to end through
//! the ngspice simulator's two programs (`ngspice_compile` and `kernel`, on
//! the pinned ngspice and each PDK's models) and the runner's decoder
//! (`spec_decode::stages`): the OTA's `in_use` follower
//! (blocks/ota/ota.bench), whose `VIN` drives `inp` at 1 V AC, broken at
//! M2's gate on `inn` (proposals/loops_inside_blocks.md, "Before layout").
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
//! each a runfiles path.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::EnumValue;
use buffa::{Inline, Message, MessageField};
use circuit::canonical;
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Netlist, Package, Port, device, module,
};
use compile_rust_proto::ledare::sim::{Analysis, Fixture, Simulation, analysis};
use index_rust_proto::ledare::sim::Compiled;
use protocol_rust_proto::ledare::measurements::CompileInputs;
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{SessionRequest, output};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_decode::lookup::Lookup;
use spec_decode::stages::{Stages, decoded};

/// The arguments, each `--<key>=<value>`, by their keys, in their order;
/// an argument of no key, as `$(rlocationpaths)` gives a filegroup's files
/// after its first, is another value of the key before it, of its PDK.
fn arguments() -> BTreeMap<String, Vec<String>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut last: Option<(String, String)> = None;
    for argument in std::env::args().skip(1) {
        match argument
            .strip_prefix("--")
            .and_then(|rest| rest.split_once('='))
        {
            Some((key, value)) => {
                let pdk = value.split_once('=').map_or("", |(pdk, _)| pdk);
                last = Some((key.to_string(), pdk.to_string()));
                found
                    .entry(key.to_string())
                    .or_default()
                    .push(value.to_string());
            }
            None => {
                let (key, pdk) = last.clone().expect("a key before a value");
                found
                    .entry(key)
                    .or_default()
                    .push(format!("{pdk}={argument}"));
            }
        }
    }
    found
}

fn runfile(path: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    runfiles::rlocation!(runfiles, path).unwrap_or_else(|| panic!("no runfile {path}"))
}

/// The file of `key` of `pdk` among the arguments, `--<key>=<pdk>=<path>`.
fn of(arguments: &BTreeMap<String, Vec<String>>, key: &str, pdk: &str) -> PathBuf {
    let value = arguments
        .get(key)
        .into_iter()
        .flatten()
        .find_map(|value| value.strip_prefix(&format!("{pdk}=")))
        .unwrap_or_else(|| panic!("no --{key} of {pdk}"));
    runfile(value)
}

fn hertz(value: f64) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some("Hz".to_string()),
        ..Default::default()
    })
}

/// The OTA's `in_use` fixture of `pdk`'s pool, which its `loop`, a
/// LoopGain, measures on alone, and a nominal condition of a call on it, of
/// its pool's first round's compile inputs of that type.
fn in_use(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) -> (Fixture, StageSimulation) {
    for path in arguments.get("first").into_iter().flatten() {
        let Some(path) = path.strip_prefix(&format!("{pdk}=")) else {
            continue;
        };
        if !path.ends_with("/loop_gain_compile_inputs.binpb") {
            continue;
        }
        let bytes = fs::read(runfile(path)).expect("compile inputs");
        let inputs = build_decode::decode::<CompileInputs>(&bytes).expect("compile inputs");
        assert_eq!(inputs.fixtures.len(), 1, "{pdk}: the loop's fixtures");
        for call in &inputs.calls {
            let condition = call.condition.as_option().expect("a condition");
            if condition.sample != 0 {
                continue;
            }
            let fixture = inputs.fixtures[&call.fixture].clone();
            let planned = StageSimulation {
                invocation: String::new(),
                position: 0,
                fixture: 0,
                condition: MessageField::some(condition.clone()),
                ..Default::default()
            };
            return (fixture, planned);
        }
    }
    panic!("no call on the in_use fixture of {pdk}");
}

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

/// Compiles and solves `simulations` on `pdk` in `root`, as a pool's stage
/// does, and returns its stages, read as the runner reads them, and its
/// sessions' requests.
fn compiled_and_solved(
    arguments: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    simulations: &StageSimulations,
    root: &Path,
) -> (Stages, Compiled, Vec<SessionRequest>) {
    let file = |key: &str| of(arguments, key, pdk);
    let simulations_path = root.join("simulations_0.binpb");
    let compiled_path = root.join("compiled_0.binpb");
    fs::write(&simulations_path, simulations.encode_to_vec()).expect("simulations");
    let mut compile = Command::new(runfile(&arguments["compile"][0]));
    compile
        .arg(format!("--descriptor={}", file("descriptor").display()))
        .arg(format!("--simulation={}", file("simulation").display()))
        .arg(format!(
            "--spice-card-format={}",
            file("spice-card-format").display()
        ))
        .arg(format!("--cell-devices={}", file("cell-devices").display()))
        .arg(format!("--facts={}", file("facts").display()));
    for value in arguments.get("estimate").into_iter().flatten() {
        if let Some(path) = value.strip_prefix(&format!("{pdk}=")) {
            compile.arg(format!("--estimate={}", runfile(path).display()));
        }
    }
    let requests = root.join("ordinary_requests_0");
    compile
        .arg(format!("--simulations={}", simulations_path.display()))
        .arg("--stage=0")
        .arg(format!("--compiled={}", compiled_path.display()))
        .arg(format!(
            "--next-state={}",
            root.join("state_0.binpb").display()
        ))
        .arg(format!("--requests=ordinary={}", requests.display()))
        .arg(format!(
            "--requests=mismatch={}",
            root.join("mismatch_requests_0").display()
        ))
        .arg(format!("--plots={}", root.join("plots_0").display()));
    let compiled = compile.output().expect("ngspice_compile runs");
    assert!(
        compiled.status.success(),
        "{pdk}: ngspice_compile: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let results = root.join("ordinary_results_0");
    fs::create_dir_all(&results).expect("results");
    fs::create_dir_all(root.join("mismatch_results_0")).expect("results");
    let mut sessions = Vec::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(&requests)
        .expect("requests")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let session = path
            .file_stem()
            .expect("a name")
            .to_string_lossy()
            .to_string();
        let request = build_decode::decode::<SessionRequest>(&fs::read(&path).expect("a request"))
            .expect("a request");
        let directory = results.join(&session);
        fs::create_dir_all(&directory).expect("a session's directory");
        let plots: Vec<String> = request
            .outputs
            .iter()
            .filter(|found| found.kind.as_known() == Some(output::Kind::PLOT))
            .map(|found| format!("--plot={}", directory.join(&found.result).display()))
            .collect();
        let solved = Command::new(runfile(&arguments["kernel"][0]))
            .arg(format!("--request={}", path.display()))
            .arg(format!(
                "--output={}",
                directory.join(spec_decode::results::SESSION).display()
            ))
            .args(&plots)
            .arg(format!("--model-root={}", file("models").display()))
            .arg("--timeout-s=120")
            .output()
            .expect("the kernel runs");
        assert!(
            solved.status.success(),
            "{pdk}: kernel: {}",
            String::from_utf8_lossy(&solved.stderr)
        );
        sessions.push(request);
    }
    let index = build_decode::decode::<Compiled>(&fs::read(&compiled_path).expect("the index"))
        .expect("the index");
    // SAFETY: the test's own directories, which nothing modifies while it
    // reads them.
    let stages = unsafe {
        Stages::read(
            &[compiled_path],
            &[simulations_path],
            vec![
                ("ordinary".to_string(), results),
                ("mismatch".to_string(), root.join("mismatch_results_0")),
            ],
        )
    }
    .expect("the stages");
    (stages, index, sessions)
}

/// The loop gain at the break of simulation `position`, its real and
/// imaginary parts, as the runner decodes it.
fn loop_gain(stages: &Stages, position: u32) -> (Vec<f64>, Vec<f64>) {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    let lookup =
        Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes).expect("a lookup");
    let result = decoded(&simulated, &session, &lookup).expect("decoded");
    let [analysis] = result.analyses.as_slice() else {
        panic!("one analysis");
    };
    assert!(analysis.voltages.is_empty() && analysis.currents.is_empty());
    let broken = analysis.broken.as_option().expect("T");
    assert_eq!(
        broken.real.len() as u64,
        analysis.plot.as_option().expect("a plot").points
    );
    (broken.real.clone(), broken.imaginary.clone())
}

/// The follower broken at M2's gate reads as with VIN's AC zeroed by hand.
fn main() {
    let arguments = arguments();
    for pdk in &arguments["pdk"] {
        let (as_is, planned) = in_use(&arguments, pdk);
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
        let root = std::env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("broken_loop_{pdk}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a directory");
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
