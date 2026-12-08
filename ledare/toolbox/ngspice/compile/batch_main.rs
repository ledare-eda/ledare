// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Standalone ngspice batch compile binary (`//ledare/toolbox/ngspice/compile:ngspice_compile`,
//! `proposals/done/pdk_packages.md`, "The compile program's batch interface").
//!
//! Usage:
//!
//!     ngspice_compile \
//!         --descriptor=<pdk.binpb> \
//!         --simulation=<simulation.binpb> \
//!         --spice-card-format=<spice_card_format.binpb> \
//!         --cell-devices=<cell_devices.binpb> \
//!         [--facts=<simulator_facts.binpb>] \
//!         [--estimate=<estimate_part.binpb> ...] \
//!         --simulations=<stage_simulations.binpb> \
//!         --stage=<n> \
//!         [--state=<prev_compile_state.binpb>] \
//!         --compiled=<compiled.binpb> \
//!         --next-state=<next_compile_state.binpb> \
//!         --requests=ordinary=<dir> \
//!         --requests=mismatch=<dir> \
//!         --plots=<dir>
//!
//! Exit codes:
//! - `0`: success
//! - `1`: simulation compilation / data error (prints every failing simulation)
//! - `2`: invalid CLI, unknown/missing set, bad protobuf or interface mismatch
//! - `4`: filesystem I/O error reading inputs or writing outputs

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use batch_compile::{
    BatchError, PdkConfig, SETS, compile_stage, is_valid_set_name, write_stage_output,
};
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use lexopt::Arg;
use pdk_rust_proto::ledare::Pdk;
use sim_compile::deck;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulatorConfig;
use simulations_rust_proto::ledare::sim::StageSimulations;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use state_rust_proto::ledare::toolbox::ngspice::CompileState;

const USAGE: &str = "\
usage: ngspice_compile --descriptor=<path> --simulation=<path> \
--spice-card-format=<path> --cell-devices=<path> [--facts=<path>] [--estimate=<path> ...] \
--simulations=<path> --stage=<n> [--state=<path>] \
--compiled=<path> --next-state=<path> \
--requests=ordinary=<dir> --requests=mismatch=<dir> --plots=<dir>";

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    descriptor: PathBuf,
    simulation: PathBuf,
    spice_card_format: PathBuf,
    cell_devices: PathBuf,
    facts: Option<PathBuf>,
    estimates: Vec<PathBuf>,
    simulations: PathBuf,
    stage: u32,
    state: Option<PathBuf>,
    compiled: PathBuf,
    next_state: PathBuf,
    requests: BTreeMap<String, PathBuf>,
    plots: PathBuf,
}

fn parse_args(argv: &[OsString]) -> Result<CliArgs, BatchError> {
    let usage = |msg: String| BatchError::Usage(format!("{msg}\n{USAGE}"));
    let mut parser = lexopt::Parser::from_args(argv);

    let mut descriptor: Option<PathBuf> = None;
    let mut simulation: Option<PathBuf> = None;
    let mut spice_card_format: Option<PathBuf> = None;
    let mut cell_devices: Option<PathBuf> = None;
    let mut facts: Option<PathBuf> = None;
    let mut estimates: Vec<PathBuf> = Vec::new();
    let mut simulations: Option<PathBuf> = None;
    let mut stage: Option<u32> = None;
    let mut state: Option<PathBuf> = None;
    let mut compiled: Option<PathBuf> = None;
    let mut next_state: Option<PathBuf> = None;
    let mut requests: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut plots: Option<PathBuf> = None;

    let set_once =
        |slot: &mut Option<PathBuf>, flag: &str, val: OsString| -> Result<(), BatchError> {
            if slot.is_some() {
                return Err(usage(format!("duplicate option --{flag}")));
            }
            *slot = Some(PathBuf::from(val));
            Ok(())
        };

    loop {
        if parser
            .try_raw_args()
            .and_then(|raw| raw.peek().map(|arg| arg == "--"))
            .unwrap_or(false)
        {
            return Err(usage("unexpected argument \"--\"".to_string()));
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Long(name))) => match name {
                "descriptor" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut descriptor, "descriptor", val)?;
                }
                "simulation" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut simulation, "simulation", val)?;
                }
                "spice-card-format" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut spice_card_format, "spice-card-format", val)?;
                }
                "cell-devices" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut cell_devices, "cell-devices", val)?;
                }
                "facts" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut facts, "facts", val)?;
                }
                "estimate" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    estimates.push(PathBuf::from(val));
                }
                "simulations" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut simulations, "simulations", val)?;
                }
                "stage" => {
                    if stage.is_some() {
                        return Err(usage("duplicate option --stage".to_string()));
                    }
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    let text = val.into_string().map_err(|raw| {
                        usage(format!(
                            "--stage value is not UTF-8: {:?}",
                            raw.to_string_lossy()
                        ))
                    })?;
                    let parsed: u32 = text.parse().map_err(|_| {
                        usage(format!(
                            "--stage must be a non-negative integer, got {text:?}"
                        ))
                    })?;
                    stage = Some(parsed);
                }
                "state" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut state, "state", val)?;
                }
                "compiled" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut compiled, "compiled", val)?;
                }
                "next-state" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut next_state, "next-state", val)?;
                }
                "requests" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    let text = val.into_string().map_err(|raw| {
                        usage(format!(
                            "--requests value is not UTF-8: {:?}",
                            raw.to_string_lossy()
                        ))
                    })?;
                    let Some((set_name, dir)) = text.split_once('=') else {
                        return Err(usage(format!(
                            "--requests must be <set>=<dir>, got {text:?}"
                        )));
                    };
                    if !is_valid_set_name(set_name) {
                        return Err(usage(format!(
                            "invalid model set name {set_name:?} in --requests"
                        )));
                    }
                    if dir.is_empty() {
                        return Err(usage(format!(
                            "empty directory for model set {set_name:?} in --requests"
                        )));
                    }
                    if !SETS.contains(&set_name) {
                        return Err(usage(format!(
                            "unknown model set {set_name:?}; expected one of: {}",
                            SETS.join(", ")
                        )));
                    }
                    if requests
                        .insert(set_name.to_string(), PathBuf::from(dir))
                        .is_some()
                    {
                        return Err(usage(format!(
                            "duplicate --requests for model set {set_name:?}"
                        )));
                    }
                }
                "plots" => {
                    let val = parser.value().map_err(|e| usage(e.to_string()))?;
                    set_once(&mut plots, "plots", val)?;
                }
                other => {
                    return Err(usage(format!("unexpected option --{other}")));
                }
            },
            Ok(Some(Arg::Short(ch))) => {
                return Err(usage(format!("unexpected option -{ch}")));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(usage(format!(
                    "unexpected argument {:?}",
                    raw.to_string_lossy()
                )));
            }
            Err(err) => return Err(usage(err.to_string())),
        }
    }

    let mut missing = Vec::new();
    if descriptor.is_none() {
        missing.push("--descriptor");
    }
    if simulation.is_none() {
        missing.push("--simulation");
    }
    if spice_card_format.is_none() {
        missing.push("--spice-card-format");
    }
    if cell_devices.is_none() {
        missing.push("--cell-devices");
    }
    if simulations.is_none() {
        missing.push("--simulations");
    }
    if stage.is_none() {
        missing.push("--stage");
    }
    if compiled.is_none() {
        missing.push("--compiled");
    }
    if next_state.is_none() {
        missing.push("--next-state");
    }
    if plots.is_none() {
        missing.push("--plots");
    }
    for required_set in SETS {
        if !requests.contains_key(required_set) {
            missing.push(match required_set {
                "ordinary" => "--requests=ordinary=<dir>",
                _ => "--requests=mismatch=<dir>",
            });
        }
    }
    if !missing.is_empty() {
        return Err(usage(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }

    Ok(CliArgs {
        descriptor: descriptor.expect("checked"),
        simulation: simulation.expect("checked"),
        spice_card_format: spice_card_format.expect("checked"),
        cell_devices: cell_devices.expect("checked"),
        facts,
        estimates,
        simulations: simulations.expect("checked"),
        stage: stage.expect("checked"),
        state,
        compiled: compiled.expect("checked"),
        next_state: next_state.expect("checked"),
        requests,
        plots: plots.expect("checked"),
    })
}

fn read_file(flag: &str, path: &Path) -> Result<Vec<u8>, BatchError> {
    fs::read(path).map_err(|err| BatchError::Io(format!("read {flag} {}: {err}", path.display())))
}

fn run(argv: &[OsString]) -> Result<(), BatchError> {
    let args = parse_args(argv)?;

    let pdk_bytes = read_file("--descriptor", &args.descriptor)?;
    let pdk = build_decode::decode::<Pdk>(&pdk_bytes).map_err(|err| {
        BatchError::Usage(format!(
            "decode --descriptor {}: {err}",
            args.descriptor.display()
        ))
    })?;

    let sim_bytes = read_file("--simulation", &args.simulation)?;
    let simulation = build_decode::decode::<SimulatorConfig>(&sim_bytes).map_err(|err| {
        BatchError::Usage(format!(
            "decode --simulation {}: {err}",
            args.simulation.display()
        ))
    })?;

    let cards_bytes = read_file("--spice-card-format", &args.spice_card_format)?;
    let cards = build_decode::decode::<CardFormat>(&cards_bytes).map_err(|err| {
        BatchError::Usage(format!(
            "decode --spice-card-format {}: {err}",
            args.spice_card_format.display()
        ))
    })?;

    let cell_devices_bytes = read_file("--cell-devices", &args.cell_devices)?;
    let cell_devices = deck::load_cell_devices(&cell_devices_bytes).map_err(|err| {
        BatchError::Usage(format!(
            "decode --cell-devices {}: {err}",
            args.cell_devices.display()
        ))
    })?;

    let facts = match &args.facts {
        Some(path) => {
            let bytes = read_file("--facts", path)?;
            let parsed = build_decode::decode::<SimulatorFacts>(&bytes).map_err(|err| {
                BatchError::Usage(format!("decode --facts {}: {err}", path.display()))
            })?;
            Some(parsed)
        }
        None => None,
    };

    let mut estimate_parts = Vec::with_capacity(args.estimates.len());
    for path in &args.estimates {
        let bytes = read_file("--estimate", path)?;
        let part = estimates::parsed(&pdk.name, &bytes).map_err(|err| {
            BatchError::Usage(format!("decode --estimate {}: {err}", path.display()))
        })?;
        estimate_parts.push(part);
    }

    let stage_sims_bytes = read_file("--simulations", &args.simulations)?;
    let stage_sims =
        build_decode::decode::<StageSimulations>(&stage_sims_bytes).map_err(|err| {
            BatchError::Usage(format!(
                "decode --simulations {}: {err}",
                args.simulations.display()
            ))
        })?;

    let prev_state = match &args.state {
        Some(path) => {
            let bytes = read_file("--state", path)?;
            let state = build_decode::decode::<CompileState>(&bytes).map_err(|err| {
                BatchError::Usage(format!("decode --state {}: {err}", path.display()))
            })?;
            Some(state)
        }
        None => None,
    };

    let config = PdkConfig {
        pdk,
        simulation,
        cards,
        cell_devices,
        facts,
        estimates: estimate_parts,
    };

    let output = compile_stage(&config, &stage_sims, args.stage, prev_state.as_ref())?;
    write_stage_output(
        &output,
        &args.compiled,
        &args.next_state,
        &args.requests,
        &args.plots,
    )
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            match &err {
                BatchError::Compile(lines) => {
                    for line in lines {
                        eprintln!("{line}");
                    }
                }
                BatchError::Usage(msg) | BatchError::Io(msg) => {
                    eprintln!("ngspice_compile: {msg}");
                }
            }
            ExitCode::from(err.exit_code())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn cli_parses_valid_flags_and_rejects_bad_usage_with_exit_2() {
        let parsed = parse_args(&os(&[
            "--descriptor=pdk.binpb",
            "--simulation=sim.binpb",
            "--spice-card-format=cards.binpb",
            "--cell-devices=cd.binpb",
            "--facts=facts.binpb",
            "--estimate=e1.binpb",
            "--estimate=e2.binpb",
            "--simulations=stage0.binpb",
            "--stage=0",
            "--compiled=compiled.binpb",
            "--next-state=state0.binpb",
            "--requests=ordinary=req_ord",
            "--requests=mismatch=req_mm",
            "--plots=plots0",
        ]))
        .expect("valid CLI");
        assert_eq!(parsed.spice_card_format, PathBuf::from("cards.binpb"));
        assert_eq!(parsed.stage, 0);
        assert_eq!(parsed.estimates.len(), 2);
        assert_eq!(parsed.requests.len(), 2);

        // Unknown model set -> exit 2.
        let err = parse_args(&os(&[
            "--descriptor=pdk.binpb",
            "--simulation=sim.binpb",
            "--cell-devices=cd.binpb",
            "--simulations=stage0.binpb",
            "--stage=0",
            "--compiled=compiled.binpb",
            "--next-state=state0.binpb",
            "--requests=ordinary=req_ord",
            "--requests=bogus=req_bogus",
            "--plots=plots0",
        ]))
        .expect_err("unknown set");
        assert_eq!(err.exit_code(), 2);

        // Missing mismatch set -> exit 2.
        let err = parse_args(&os(&[
            "--descriptor=pdk.binpb",
            "--simulation=sim.binpb",
            "--cell-devices=cd.binpb",
            "--simulations=stage0.binpb",
            "--stage=0",
            "--compiled=compiled.binpb",
            "--next-state=state0.binpb",
            "--requests=ordinary=req_ord",
            "--plots=plots0",
        ]))
        .expect_err("missing mismatch set");
        assert_eq!(err.exit_code(), 2);

        // Non-numeric stage -> exit 2.
        let err = parse_args(&os(&[
            "--descriptor=pdk.binpb",
            "--simulation=sim.binpb",
            "--cell-devices=cd.binpb",
            "--simulations=stage0.binpb",
            "--stage=-1",
            "--compiled=compiled.binpb",
            "--next-state=state0.binpb",
            "--requests=ordinary=req_ord",
            "--requests=mismatch=req_mm",
            "--plots=plots0",
        ]))
        .expect_err("negative stage");
        assert_eq!(err.exit_code(), 2);

        // Duplicate --stage, positional arg, short flag, `--` -> exit 2.
        for bad in [
            vec!["--stage=0", "--stage=1"],
            vec!["extra"],
            vec!["-h"],
            vec!["--"],
        ] {
            let err = parse_args(&os(&bad)).expect_err("invalid");
            assert_eq!(err.exit_code(), 2);
        }
    }
}
