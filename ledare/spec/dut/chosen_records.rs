// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes, for the runner's tests (`ledare/spec/runner/report_tests.rs`),
//! what the runner records gf180mcuD's mismatches of Ledare's choosing from:
//! of each of three cases, the block under test's PDK and the records that
//! `dut_records::block::chosen_mismatches` writes of its estimates, and the
//! plan as the runner's ids name its tests, with the stage's index of its
//! simulations, whose estimates and added cells the compile program finds.
//!
//! ```text
//! chosen_records --descriptor=<path> --facts=<path> [--estimate=<path>...] <directory>
//! ```
//!
//! writes `block_<case>.binpb`, `plan_<case>.binpb` and `compiled_<case>.binpb`
//! there, of each case, 0 to 2.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{Message, MessageField};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use estimate_part_rust_proto::ledare::EstimatePart;
use index_rust_proto::ledare::sim::{Compiled, Located};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use simulator_facts_rust_proto::ledare::SimulatorFacts;

// The cell whose mismatch gf180mcuD's copy of the models adds.
const ADDED: &str = "cap_mim_2f0fF";

fn read_proto<M: Message + Default>(path: &Path, label: &str) -> Result<M, String> {
    let bytes = read_bytes(path, label).map_err(|e| e.0)?;
    build_decode::decode(&bytes).map_err(|e| format!("{}: invalid {label}: {e}", path.display()))
}

fn build_plan(sessions: &[(&str, Vec<String>, Vec<String>)]) -> (Preparation, Compiled) {
    let mut plan = Preparation::default();
    let mut compiled = Compiled::default();
    for (position, (test, estimates, added)) in sessions.iter().enumerate() {
        plan.invocations.push(PreparedInvocation {
            id: format!("{test}/0/samples/0"),
            history: vec![Simulated {
                stage: 0,
                simulations: vec![u32::try_from(position).expect("position fits in u32")],
                ..Default::default()
            }],
            ..Default::default()
        });
        compiled.simulations.push(Located {
            estimates: estimates.clone(),
            added: added.clone(),
            ..Default::default()
        });
    }
    (plan, compiled)
}

fn run<I: IntoIterator<Item = String>>(argv: I) -> Result<(), String> {
    let mut descriptor: Option<PathBuf> = None;
    let mut facts: Option<PathBuf> = None;
    let mut estimate_paths: Vec<PathBuf> = Vec::new();
    let mut directory: Option<PathBuf> = None;

    let mut iter = argv.into_iter();
    while let Some(arg) = iter.next() {
        if let Some((flag, inline)) = arg.split_once('=') {
            match flag {
                "--descriptor" => descriptor = Some(PathBuf::from(inline)),
                "--facts" => facts = Some(PathBuf::from(inline)),
                "--estimate" => estimate_paths.push(PathBuf::from(inline)),
                other => return Err(format!("unknown argument: {other}")),
            }
        } else if arg.starts_with("--") {
            match arg.as_str() {
                "--descriptor" => {
                    descriptor = Some(PathBuf::from(
                        next_flag_value("--descriptor", None, &mut iter).map_err(|e| e.0)?,
                    ));
                }
                "--facts" => {
                    facts = Some(PathBuf::from(
                        next_flag_value("--facts", None, &mut iter).map_err(|e| e.0)?,
                    ));
                }
                "--estimate" => {
                    estimate_paths.push(PathBuf::from(
                        next_flag_value("--estimate", None, &mut iter).map_err(|e| e.0)?,
                    ));
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        } else if directory.is_none() {
            directory = Some(PathBuf::from(arg));
        } else {
            return Err(format!("unexpected argument: {arg}"));
        }
    }

    let descriptor_path = descriptor.ok_or("--descriptor is required")?;
    let facts_path = facts.ok_or("--facts is required")?;
    let out = directory.ok_or("output directory is required")?;
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let pdk: Pdk = read_proto(&descriptor_path, "Pdk")?;
    let facts: SimulatorFacts = read_proto(&facts_path, "SimulatorFacts")?;
    let mut estimated: Vec<EstimatePart> = Vec::with_capacity(estimate_paths.len());
    for path in &estimate_paths {
        let bytes = read_bytes(path, "EstimatePart").map_err(|e| e.0)?;
        let part = estimates::parsed(&pdk.name, &bytes).map_err(|e| e.to_string())?;
        estimated.push(part);
    }

    let names: Vec<String> = estimated.iter().map(|e| e.name.clone()).collect();
    let dealt: Vec<(&str, Vec<String>, Vec<String>)> = vec![
        ("mismatch", names.clone(), vec![ADDED.to_string()]),
        ("matching", names.clone(), Vec::new()),
    ];
    let all_declined: BTreeSet<String> = names.iter().cloned().collect();
    let all_overridden: BTreeMap<String, f64> = names.iter().map(|n| (n.clone(), 2.5)).collect();

    struct Case {
        sessions: Vec<(&'static str, Vec<String>, Vec<String>)>,
        declined: BTreeSet<String>,
        overrides: BTreeMap<String, f64>,
    }

    let cases = [
        Case {
            sessions: dealt,
            declined: BTreeSet::new(),
            overrides: BTreeMap::new(),
        },
        Case {
            sessions: Vec::new(),
            declined: all_declined,
            overrides: BTreeMap::new(),
        },
        Case {
            sessions: Vec::new(),
            declined: BTreeSet::new(),
            overrides: all_overridden,
        },
    ];

    for (case, spec) in cases.into_iter().enumerate() {
        let mismatches =
            dut_records::block::chosen_mismatches(&estimated, &spec.declined, &spec.overrides)
                .map_err(|e| e.to_string())?;
        let block = BlockUnderTest {
            pdk: MessageField::some(pdk.clone()),
            facts: MessageField::some(facts.clone()),
            mismatches,
            ..Default::default()
        };
        write_atomic(
            &out.join(format!("block_{case}.binpb")),
            &block.encode_to_vec(),
        )
        .map_err(|e| e.0)?;
        let (plan, compiled) = build_plan(&spec.sessions);
        write_atomic(
            &out.join(format!("plan_{case}.binpb")),
            &plan.encode_to_vec(),
        )
        .map_err(|e| e.0)?;
        write_atomic(
            &out.join(format!("compiled_{case}.binpb")),
            &compiled.encode_to_vec(),
        )
        .map_err(|e| e.0)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
