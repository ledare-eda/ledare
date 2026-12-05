// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Standalone Rust deck compiler CLI
//! (`//ledare/toolbox/ngspice/compile:compile_rust`,
//! proposals/done/measurement_api.md Step 4f-2).
//!
//! Implements the `LedareMeasurementCompile` CLI flags (full flag names, each at
//! most once, exiting 1 on any CLI error; unlike Python `argparse`, rejects
//! `--help`, prefix abbreviations, and repeated options):
//!
//!     compile_rust --inputs=<path> --plans=<path> --responses=<path> \
//!                  --read-back=<name> --cell-devices=<path> \
//!                  --simulation=<path> [--subset]
//!
//! `--simulation` is the PDK's simulator's configuration, a binary
//! `ledare.Simulation` (`PdkInfo.simulator.config`), which the compiler takes
//! as an input of its own, beside the descriptor that `--inputs` names.
//! Validates CLI arguments, `--read-back`, `--cell-devices`, `--simulation`,
//! `--inputs`, `--plans`, and strict call-id pairing upfront (exiting 1 on CLI, framing,
//! pairing, or I/O errors), delegates protocol compilation to
//! `compile_protocol`, and streams each compiled `Response` directly to
//! `--responses` so peak RSS stays bounded even on >1 GiB response files.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use compile_protocol::{CompileEachError, compile_each, write_response_record};
use lexopt::Arg;
use protocol_rust_proto::ledare::measurements::{CompileInputs, Responses};
use sim_compile::deck;
use sim_compile::readback;
use simulation_rust_proto::ledare::Simulation;

const USAGE: &str = "\
usage: compile_rust --inputs=<path> --plans=<path> --responses=<path> \
--read-back=<name> --cell-devices=<path> --simulation=<path> [--subset]";

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    inputs: PathBuf,
    plans: PathBuf,
    responses: PathBuf,
    read_back: String,
    cell_devices: PathBuf,
    simulation: PathBuf,
    subset: bool,
}

fn parse_args(argv: &[OsString]) -> Result<CliArgs, String> {
    let mut parser = lexopt::Parser::from_args(argv);
    let mut inputs: Option<PathBuf> = None;
    let mut plans: Option<PathBuf> = None;
    let mut responses: Option<PathBuf> = None;
    let mut read_back: Option<String> = None;
    let mut cell_devices: Option<PathBuf> = None;
    let mut simulation: Option<PathBuf> = None;
    let mut subset = false;

    loop {
        if parser
            .try_raw_args()
            .and_then(|raw| raw.peek().map(|arg| arg == "--"))
            .unwrap_or(false)
        {
            return Err(format!("unexpected argument \"--\"\n{USAGE}"));
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Long(name))) => match name {
                "inputs" => {
                    if inputs.is_some() {
                        return Err(format!("duplicate option --inputs\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    inputs = Some(PathBuf::from(val));
                }
                "plans" => {
                    if plans.is_some() {
                        return Err(format!("duplicate option --plans\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    plans = Some(PathBuf::from(val));
                }
                "responses" => {
                    if responses.is_some() {
                        return Err(format!("duplicate option --responses\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    responses = Some(PathBuf::from(val));
                }
                "read-back" => {
                    if read_back.is_some() {
                        return Err(format!("duplicate option --read-back\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    let s = val.into_string().map_err(|raw| {
                        format!(
                            "--read-back value is not UTF-8: {:?}",
                            raw.to_string_lossy()
                        )
                    })?;
                    read_back = Some(s);
                }
                "cell-devices" => {
                    if cell_devices.is_some() {
                        return Err(format!("duplicate option --cell-devices\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    cell_devices = Some(PathBuf::from(val));
                }
                "simulation" => {
                    if simulation.is_some() {
                        return Err(format!("duplicate option --simulation\n{USAGE}"));
                    }
                    let val = parser.value().map_err(|e| format!("{e}\n{USAGE}"))?;
                    simulation = Some(PathBuf::from(val));
                }
                "subset" => {
                    if parser.optional_value().is_some() {
                        return Err(format!("--subset takes no value\n{USAGE}"));
                    }
                    subset = true;
                }
                other => {
                    return Err(format!("unexpected option --{other}\n{USAGE}"));
                }
            },
            Ok(Some(Arg::Short(ch))) => {
                return Err(format!("unexpected option -{ch}\n{USAGE}"));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(format!(
                    "unexpected argument {:?}\n{USAGE}",
                    raw.to_string_lossy()
                ));
            }
            Err(err) => return Err(format!("{err}\n{USAGE}")),
        }
    }

    let mut missing = Vec::new();
    if inputs.is_none() {
        missing.push("--inputs");
    }
    if plans.is_none() {
        missing.push("--plans");
    }
    if responses.is_none() {
        missing.push("--responses");
    }
    if read_back.is_none() {
        missing.push("--read-back");
    }
    if cell_devices.is_none() {
        missing.push("--cell-devices");
    }
    if simulation.is_none() {
        missing.push("--simulation");
    }
    if !missing.is_empty() {
        return Err(format!(
            "the following arguments are required: {}\n{USAGE}",
            missing.join(", ")
        ));
    }

    Ok(CliArgs {
        inputs: inputs.expect("checked"),
        plans: plans.expect("checked"),
        responses: responses.expect("checked"),
        read_back: read_back.expect("checked"),
        cell_devices: cell_devices.expect("checked"),
        simulation: simulation.expect("checked"),
        subset,
    })
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let args = parse_args(argv)?;
    let read_back = readback::named(&args.read_back)?;

    let cell_devices_bytes = fs::read(&args.cell_devices)
        .map_err(|e| format!("read --cell-devices {:?}: {e}", args.cell_devices))?;
    let cell_devices = deck::load_cell_devices(&cell_devices_bytes)?;
    let simulation_bytes = fs::read(&args.simulation)
        .map_err(|e| format!("read --simulation {:?}: {e}", args.simulation))?;
    let simulation = build_decode::decode::<Simulation>(&simulation_bytes)
        .map_err(|e| format!("decode --simulation {:?}: {e}", args.simulation))?;

    let inputs_bytes =
        fs::read(&args.inputs).map_err(|e| format!("read --inputs {:?}: {e}", args.inputs))?;
    let compile_inputs = build_decode::decode::<CompileInputs>(&inputs_bytes)
        .map_err(|e| format!("decode --inputs {:?}: {e}", args.inputs))?;
    drop(inputs_bytes);

    let plans_bytes =
        fs::read(&args.plans).map_err(|e| format!("read --plans {:?}: {e}", args.plans))?;
    let plans = build_decode::decode::<Responses>(&plans_bytes)
        .map_err(|e| format!("decode --plans {:?}: {e}", args.plans))?;
    drop(plans_bytes);

    // Pair upfront before creating `--responses`, so a pairing refusal leaves
    // no partial output file behind.
    compile_protocol::pair_calls(&compile_inputs, &plans, args.subset)?;

    let out_file = File::create(&args.responses)
        .map_err(|e| format!("create --responses {:?}: {e}", args.responses))?;
    let mut writer = BufWriter::with_capacity(1 << 20, out_file);
    let result = compile_each(
        &compile_inputs,
        Some(&simulation),
        &plans,
        read_back,
        Some(&cell_devices),
        args.subset,
        |compiled| write_response_record(&mut writer, compiled),
    );
    match result {
        Ok(()) => {}
        Err(CompileEachError::Protocol(err)) => {
            drop(writer);
            let _ = fs::remove_file(&args.responses);
            return Err(err);
        }
        Err(CompileEachError::Sink(err)) => {
            drop(writer);
            let _ = fs::remove_file(&args.responses);
            return Err(format!("write --responses {:?}: {err}", args.responses));
        }
    }
    if let Err(err) = writer.flush() {
        drop(writer);
        let _ = fs::remove_file(&args.responses);
        return Err(format!("flush --responses {:?}: {err}", args.responses));
    }
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("compile_rust: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffa::Message;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn cli_parses_exact_flags_and_rejects_invalid_invocations() {
        let parsed = parse_args(&os(&[
            "--inputs=in.binpb",
            "--plans=pl.binpb",
            "--responses=out.binpb",
            "--read-back=show",
            "--cell-devices=cd.binpb",
            "--simulation=sim.binpb",
        ]))
        .expect("valid flags");
        assert_eq!(
            parsed,
            CliArgs {
                inputs: PathBuf::from("in.binpb"),
                plans: PathBuf::from("pl.binpb"),
                responses: PathBuf::from("out.binpb"),
                read_back: "show".to_string(),
                cell_devices: PathBuf::from("cd.binpb"),
                simulation: PathBuf::from("sim.binpb"),
                subset: false,
            }
        );

        let with_subset = parse_args(&os(&[
            "--inputs",
            "in.binpb",
            "--plans",
            "pl.binpb",
            "--responses",
            "out.binpb",
            "--read-back",
            "show",
            "--cell-devices",
            "cd.binpb",
            "--simulation",
            "sim.binpb",
            "--subset",
        ]))
        .expect("space-separated + --subset");
        assert!(with_subset.subset);

        assert!(parse_args(&os(&[])).is_err());
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
                "--subset=true",
            ]))
            .is_err()
        );
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
                "--bogus=1",
            ]))
            .is_err()
        );
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
                "-x",
            ]))
            .is_err()
        );
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
                "extra_positional",
            ]))
            .is_err()
        );
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--inputs=a2",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
            ]))
            .is_err()
        );
        assert!(
            parse_args(&os(&[
                "--inputs=a",
                "--plans=b",
                "--responses=c",
                "--read-back=show",
                "--cell-devices=d",
                "--simulation=s",
                "--",
            ]))
            .is_err()
        );
    }

    /// Ensures `compile_rust` leaves no partial `--responses` file on disk
    /// when pairing fails upfront (holding `compile_main.rs`'s pre-create
    /// pairing guard and `compile_test.py::test_call_id_pairing_refusals`).
    #[test]
    fn run_pairing_failure_leaves_no_partial_responses_file() {
        use protocol_rust_proto::ledare::measurements::{CompileCall, Response, response};

        let base = std::env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("compile_main_no_partial_{}", std::process::id()));
        fs::create_dir_all(&base).expect("create temp dir");
        let cell_devices = base.join("cell_devices.binpb");
        fs::write(&cell_devices, b"").expect("write empty cell_devices");
        let simulation = base.join("simulation.binpb");
        fs::write(&simulation, b"").expect("write empty simulation");

        for (case, inputs, plans, expected_err) in [
            (
                "surplus_input",
                CompileInputs {
                    calls: vec![
                        CompileCall {
                            id: "a".to_string(),
                            ..Default::default()
                        },
                        CompileCall {
                            id: "b".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Responses {
                    responses: vec![Response {
                        id: "a".to_string(),
                        outcome: Some(response::Outcome::Error("e".to_string())),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                "compile inputs have unmatched call id(s): 'b'",
            ),
            (
                "missing_input",
                CompileInputs::default(),
                Responses {
                    responses: vec![Response {
                        id: "ghost".to_string(),
                        outcome: Some(response::Outcome::Error("e".to_string())),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                "no compile input for response id 'ghost'",
            ),
        ] {
            let inputs_path = base.join(format!("{case}_inputs.binpb"));
            let plans_path = base.join(format!("{case}_plans.binpb"));
            let out_path = base.join(format!("{case}_responses.binpb"));
            fs::write(&inputs_path, inputs.encode_to_vec()).expect("write inputs");
            fs::write(&plans_path, plans.encode_to_vec()).expect("write plans");
            let _ = fs::remove_file(&out_path);

            let err = run(&[
                OsString::from(format!("--inputs={}", inputs_path.display())),
                OsString::from(format!("--plans={}", plans_path.display())),
                OsString::from(format!("--responses={}", out_path.display())),
                OsString::from("--read-back=show"),
                OsString::from(format!("--cell-devices={}", cell_devices.display())),
                OsString::from(format!("--simulation={}", simulation.display())),
            ])
            .expect_err(case);
            assert_eq!(err, expected_err, "{case}");
            assert!(
                !out_path.exists(),
                "{case}: --responses file must not be created on pairing failure"
            );
        }
        let _ = fs::remove_dir_all(&base);
    }
}
