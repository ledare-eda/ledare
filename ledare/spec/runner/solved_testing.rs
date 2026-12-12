// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pool's stage compiled and solved in a test as the pool runs it, by a
//! PDK's simulator's two programs, the ngspice simulator's `ngspice_compile`
//! and its kernel, and its results read as the runner reads them: what the
//! tests that simulate a real fixture end to end share, a break's and a
//! reading's (framework_tests/private's broken_testing.rs and
//! readings_test.rs, and ledare/tests/passives_fixture's readings_test.rs).
//!
//! The arguments: `--pdk=<name>` with each PDK's files as
//! `--<file>=<name>=<path>`, `--compile` and `--kernel`, the programs, and
//! others of each test's own, each a runfiles path (solved_testing.bzl's
//! `solved_arguments`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::Message;
use index_rust_proto::ledare::sim::Compiled;
use protocol_rust_proto::ledare::measurements::CompileInputs;
use request_rust_proto::ledare::toolbox::ngspice::{SessionRequest, output};
use simulations_rust_proto::ledare::sim::StageSimulations;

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
