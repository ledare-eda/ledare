// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests of a break end to end share (broken_loop_test.rs and
//! broken_after_layout_test.rs): their arguments, a fixture of a pool's
//! first round, the ngspice simulator's two programs run as a pool's stage
//! runs them, and the runner's decoding of what they wrote.
//!
//! The arguments: `--pdk=<name>` with each PDK's files as
//! `--<file>=<name>=<path>`, `--compile` and `--kernel`, the programs, and
//! others of each test's own, each a runfiles path.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::{Inline, Message, MessageField};
use compile_rust_proto::ledare::sim::Fixture;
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
pub fn arguments() -> BTreeMap<String, Vec<String>> {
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

pub fn runfile(path: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    runfiles::rlocation!(runfiles, path).unwrap_or_else(|| panic!("no runfile {path}"))
}

/// The file of `key` of `pdk` among the arguments, `--<key>=<pdk>=<path>`.
pub fn of(arguments: &BTreeMap<String, Vec<String>>, key: &str, pdk: &str) -> PathBuf {
    let value = arguments
        .get(key)
        .into_iter()
        .flatten()
        .find_map(|value| value.strip_prefix(&format!("{pdk}=")))
        .unwrap_or_else(|| panic!("no --{key} of {pdk}"));
    runfile(value)
}

pub fn hertz(value: f64) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some("Hz".to_string()),
        ..Default::default()
    })
}

/// The compile inputs of `pdk`'s files of `key` among the arguments,
/// `--<key>=<pdk>=<path>`, whose path ends in `file`.
pub fn compile_inputs(
    arguments: &BTreeMap<String, Vec<String>>,
    key: &str,
    pdk: &str,
    file: &str,
) -> CompileInputs {
    for path in arguments.get(key).into_iter().flatten() {
        let Some(path) = path.strip_prefix(&format!("{pdk}=")) else {
            continue;
        };
        if !path.ends_with(&format!("/{file}")) {
            continue;
        }
        let bytes = fs::read(runfile(path)).expect("compile inputs");
        return build_decode::decode::<CompileInputs>(&bytes).expect("compile inputs");
    }
    panic!("no --{key} of {pdk} whose path ends in {file}");
}

/// The OTA's `in_use` fixture of `pdk`'s pool whose first round's files
/// `key` names, which its `loop`, a LoopGain, measures on alone, and a
/// nominal condition of a call on it, of its first round's compile inputs
/// of that type.
pub fn in_use(
    arguments: &BTreeMap<String, Vec<String>>,
    key: &str,
    pdk: &str,
) -> (Fixture, StageSimulation) {
    let inputs = compile_inputs(arguments, key, pdk, "loop_gain_compile_inputs.binpb");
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
    panic!("no call on the in_use fixture of {pdk}");
}

/// Compiles and solves `simulations` on `pdk` in `root`, as a pool's stage
/// does, and returns its stages, read as the runner reads them, and its
/// sessions' requests. Its results are in `root`'s `ordinary_results_0`.
pub fn compiled_and_solved(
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

/// The result of simulation `position`, as the runner decodes it.
pub fn result(
    stages: &Stages,
    position: u32,
) -> protocol_rust_proto::ledare::measurements::SimulationResult {
    let simulated = stages.simulated(0, position).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    let lookup =
        Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes).expect("a lookup");
    decoded(&simulated, &session, &lookup).expect("decoded")
}

/// The loop gain at the break of simulation `position`, its real and
/// imaginary parts, as the runner decodes it.
pub fn loop_gain(stages: &Stages, position: u32) -> (Vec<f64>, Vec<f64>) {
    let found = result(stages, position);
    let [analysis] = found.analyses.as_slice() else {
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

/// The test's directory for `name`, empty.
pub fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("a directory");
    root
}
