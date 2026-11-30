// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Standalone Rust deck compiler CLI (`//ledare/spec/measurements/framework:compile_rust`,
//! proposals/measurement_api.md Step 4f-2).
//!
//! Implements `compile.py`'s Bazel action CLI flags (full flag names, each at
//! most once, exiting 1 on any CLI error; unlike Python `argparse`, rejects
//! `--help`, prefix abbreviations, and repeated options):
//!
//!     compile_rust --inputs=<path> --plans=<path> --responses=<path> \
//!                  --read-back=<name> --cell-devices=<path> [--subset]
//!
//! Validates CLI arguments, `--read-back`, `--cell-devices`, `--inputs`,
//! `--plans`, and strict call-id pairing upfront (exiting 1 on CLI, framing,
//! pairing, or I/O errors). Compiles each planned call with `sim_compile`,
//! isolates per-call compilation errors in `Response.error` (clean Rust words,
//! no Python tracebacks), passes `done` and `error` outcomes through unchanged,
//! and streams each compiled `Response` directly to `--responses` as a
//! deterministic length-delimited field-1 record of `ledare.measurements.Responses`
//! so peak RSS stays bounded even on >1 GiB response files.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::{Message, MessageField};
use lexopt::Arg;
use preparation_rust_proto::ledare::spec::{PreparedSession, StressedModule, StressedSession};
use protocol_rust_proto::ledare::measurements::{
    CompileCall, CompileInputs, Planned, PlannedSimulation, Response, Responses, response,
};
use python_format::repr;
use sim_compile::adapt::{self, ExtractedFixture};
use sim_compile::deck;
use sim_compile::readback;
use sim_compile::spice_writer::SpiceCache;

/// Wire tag for `Responses.responses` (field 1, wire type 2 = length-delimited).
const RESPONSES_FIELD_TAG: u8 = (1 << 3) | 2;

const USAGE: &str = "\
usage: compile_rust --inputs=<path> --plans=<path> --responses=<path> \
--read-back=<name> --cell-devices=<path> [--subset]";

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    inputs: PathBuf,
    plans: PathBuf,
    responses: PathBuf,
    read_back: String,
    cell_devices: PathBuf,
    subset: bool,
}

fn parse_args(argv: &[OsString]) -> Result<CliArgs, String> {
    let mut parser = lexopt::Parser::from_args(argv);
    let mut inputs: Option<PathBuf> = None;
    let mut plans: Option<PathBuf> = None;
    let mut responses: Option<PathBuf> = None;
    let mut read_back: Option<String> = None;
    let mut cell_devices: Option<PathBuf> = None;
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
        subset,
    })
}

/// Pairs each response in `plans` with its matching `CompileCall` in
/// `compile_inputs`, in `plans`'s order (`compile.py`'s `_paired`).
///
/// Refuses duplicate call ids in either file and any response id (including
/// `done` or `error`) absent from `compile_inputs`. When `subset` is false
/// (round 0), also refuses any unmatched surplus call in `compile_inputs`.
fn pair_calls<'a>(
    compile_inputs: &'a CompileInputs,
    plans: &'a Responses,
    subset: bool,
) -> Result<Vec<(&'a Response, &'a CompileCall)>, String> {
    let mut by_id: HashMap<&'a str, &'a CompileCall> =
        HashMap::with_capacity(compile_inputs.calls.len());
    for call in &compile_inputs.calls {
        if by_id.insert(call.id.as_str(), call).is_some() {
            return Err(format!(
                "duplicate compile input call id {}",
                repr(&call.id)
            ));
        }
    }
    let mut seen_responses: HashSet<&'a str> = HashSet::with_capacity(plans.responses.len());
    let mut pairs: Vec<(&'a Response, &'a CompileCall)> = Vec::with_capacity(plans.responses.len());
    for resp in &plans.responses {
        if !seen_responses.insert(resp.id.as_str()) {
            return Err(format!("duplicate response id {}", repr(&resp.id)));
        }
        let Some(&call) = by_id.get(resp.id.as_str()) else {
            return Err(format!(
                "no compile input for response id {}",
                repr(&resp.id)
            ));
        };
        pairs.push((resp, call));
    }
    if !subset {
        let unmatched: Vec<String> = compile_inputs
            .calls
            .iter()
            .filter(|call| !seen_responses.contains(call.id.as_str()))
            .map(|call| repr(&call.id))
            .collect();
        if !unmatched.is_empty() {
            return Err(format!(
                "compile inputs have unmatched call id(s): {}",
                unmatched.join(", ")
            ));
        }
    }
    Ok(pairs)
}

fn to_u32(value: usize, field: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("{field} value {value} exceeds u32 range"))
}

fn get_or_extract_fixture<'a>(
    compile_inputs: &CompileInputs,
    name: &str,
    cache: &'a mut HashMap<String, Result<ExtractedFixture, String>>,
) -> Result<&'a ExtractedFixture, String> {
    if !cache.contains_key(name) {
        let extracted = match compile_inputs.fixtures.get(name) {
            Some(fixture_proto) => adapt::extract_fixture(fixture_proto),
            None => Err(format!("the compile inputs have no fixture {}", repr(name))),
        };
        cache.insert(name.to_string(), extracted);
    }
    match cache.get(name).expect("just inserted") {
        Ok(fixture) => Ok(fixture),
        Err(err) => Err(err.clone()),
    }
}

fn compile_planned_simulations(
    stage: &Planned,
    call: &CompileCall,
    compile_inputs: &CompileInputs,
    fixture_cache: &mut HashMap<String, Result<ExtractedFixture, String>>,
    read_back: readback::Source,
    cell_devices: &HashMap<String, Vec<String>>,
    spice_cache: &mut SpiceCache,
) -> Result<Planned, String> {
    let Some(cond_proto) = call.condition.as_option() else {
        return Err(format!("call {} has no condition", repr(&call.id)));
    };
    if !stage.simulations.is_empty() {
        return Err("planned response already holds compiled simulations".to_string());
    }
    if stage.plans.is_empty() {
        return Err("a stage must plan simulations".to_string());
    }
    let Some(pdk) = compile_inputs.pdk.as_option() else {
        return Err("compile inputs name no PDK".to_string());
    };
    let condition = adapt::condition_of(cond_proto)?;
    let fixture = get_or_extract_fixture(compile_inputs, &call.fixture, fixture_cache)?;

    let mut simulations = Vec::with_capacity(stage.plans.len());
    for plan in &stage.plans {
        let sim = adapt::simulation_of(plan)?;
        let compiled = deck::compile_simulation(
            fixture,
            &condition,
            &sim,
            pdk,
            Some(read_back),
            Some(cell_devices),
            spice_cache,
        )?;
        let shared = to_u32(compiled.shared, "PreparedSession.shared")?;
        let mut seams = Vec::with_capacity(compiled.seams.len());
        for seam in compiled.seams {
            seams.push(to_u32(seam, "PreparedSession.seams")?);
        }
        let mosfets = to_u32(compiled.mosfets, "PreparedSession.mosfets")?;
        let fingers = to_u32(compiled.fingers, "PreparedSession.fingers")?;

        let stressed = if compiled.stressed.is_empty() {
            MessageField::none()
        } else {
            let mut modules = Vec::with_capacity(compiled.stressed.len());
            for found in compiled.stressed {
                modules.push(StressedModule {
                    module: found.module,
                    instances: to_u32(found.instances, "StressedModule.instances")?,
                    scaled: to_u32(found.scaled, "StressedModule.scaled")?,
                    scales: found.scales,
                    ..Default::default()
                });
            }
            MessageField::some(StressedSession {
                digest: compiled.digest.clone(),
                mismatch_models: compiled.mismatch_models,
                modules,
                read_back: compiled.read_back.clone(),
                mosfets,
                fingers,
                ..Default::default()
            })
        };

        let session = PreparedSession {
            digest: compiled.digest,
            seed: compiled.seed,
            commands: compiled.commands,
            plot_prefixes: compiled.plot_prefixes,
            mismatch_models: compiled.mismatch_models,
            shared,
            seams,
            estimates: compiled.estimates,
            added: compiled.added,
            read_back: compiled.read_back,
            mosfets,
            fingers,
            ..Default::default()
        };

        simulations.push(PlannedSimulation {
            request: MessageField::some(compiled.request),
            session: MessageField::some(session),
            stressed,
            probes: compiled.probes,
            ..Default::default()
        });
    }

    Ok(Planned {
        simulations,
        state: stage.state.clone(),
        plans: Vec::new(),
        ..Default::default()
    })
}

fn compile_one_response(
    resp: &Response,
    call: &CompileCall,
    compile_inputs: &CompileInputs,
    fixture_cache: &mut HashMap<String, Result<ExtractedFixture, String>>,
    read_back: readback::Source,
    cell_devices: &HashMap<String, Vec<String>>,
    spice_cache: &mut SpiceCache,
) -> Response {
    match &resp.outcome {
        Some(response::Outcome::Error(_)) | Some(response::Outcome::Done(_)) => resp.clone(),
        Some(response::Outcome::Planned(stage)) => {
            match compile_planned_simulations(
                stage,
                call,
                compile_inputs,
                fixture_cache,
                read_back,
                cell_devices,
                spice_cache,
            ) {
                Ok(planned) => Response {
                    id: resp.id.clone(),
                    outcome: Some(response::Outcome::Planned(Box::new(planned))),
                    ..Default::default()
                },
                Err(err) => Response {
                    id: resp.id.clone(),
                    outcome: Some(response::Outcome::Error(err)),
                    ..Default::default()
                },
            }
        }
        other => {
            let outcome_name = match other {
                Some(response::Outcome::Result(_)) => "result",
                Some(response::Outcome::Figure(_)) => "figure",
                None => "none",
                _ => unreachable!(),
            };
            Response {
                id: resp.id.clone(),
                outcome: Some(response::Outcome::Error(format!(
                    "response {} has outcome {}, expected planned, done or error",
                    repr(&resp.id),
                    repr(outcome_name),
                ))),
                ..Default::default()
            }
        }
    }
}

fn write_varint(writer: &mut impl Write, mut value: u64) -> std::io::Result<()> {
    let mut buf = [0u8; 10];
    let mut idx = 0usize;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf[idx] = byte;
        idx += 1;
        if value == 0 {
            break;
        }
    }
    writer.write_all(&buf[..idx])
}

fn write_response_record(writer: &mut impl Write, resp: &Response) -> std::io::Result<()> {
    let encoded = resp.encode_to_vec();
    writer.write_all(&[RESPONSES_FIELD_TAG])?;
    write_varint(writer, encoded.len() as u64)?;
    writer.write_all(&encoded)
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let args = parse_args(argv)?;
    let read_back = readback::named(&args.read_back)?;

    let cell_devices_bytes = fs::read(&args.cell_devices)
        .map_err(|e| format!("read --cell-devices {:?}: {e}", args.cell_devices))?;
    let cell_devices = deck::load_cell_devices(&cell_devices_bytes)?;

    let inputs_bytes =
        fs::read(&args.inputs).map_err(|e| format!("read --inputs {:?}: {e}", args.inputs))?;
    let compile_inputs = CompileInputs::decode_from_slice(&inputs_bytes)
        .map_err(|e| format!("decode --inputs {:?}: {e}", args.inputs))?;
    drop(inputs_bytes);

    let plans_bytes =
        fs::read(&args.plans).map_err(|e| format!("read --plans {:?}: {e}", args.plans))?;
    let plans = Responses::decode_from_slice(&plans_bytes)
        .map_err(|e| format!("decode --plans {:?}: {e}", args.plans))?;
    drop(plans_bytes);

    let pairs = pair_calls(&compile_inputs, &plans, args.subset)?;

    let out_file = File::create(&args.responses)
        .map_err(|e| format!("create --responses {:?}: {e}", args.responses))?;
    let mut writer = BufWriter::with_capacity(1 << 20, out_file);
    let mut fixture_cache: HashMap<String, Result<ExtractedFixture, String>> = HashMap::new();
    let mut spice_cache = SpiceCache::new();

    for (resp, call) in pairs {
        let compiled = compile_one_response(
            resp,
            call,
            &compile_inputs,
            &mut fixture_cache,
            read_back,
            &cell_devices,
            &mut spice_cache,
        );
        if let Err(err) = write_response_record(&mut writer, &compiled) {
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
    use preparation_rust_proto::ledare::spec::WorkflowState;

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
                "--",
            ]))
            .is_err()
        );
    }

    #[test]
    fn streamed_responses_bytes_match_buffa_encode_to_vec() {
        let cases = vec![
            vec![],
            vec![Response {
                id: "only".to_string(),
                outcome: Some(response::Outcome::Error("boom".to_string())),
                ..Default::default()
            }],
            vec![
                Response {
                    id: "first".to_string(),
                    outcome: Some(response::Outcome::Done(Box::new(WorkflowState {
                        type_name: "t".to_string(),
                        payload: vec![1, 2, 3, 4],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "second".to_string(),
                    outcome: Some(response::Outcome::Error("x".repeat(300))),
                    ..Default::default()
                },
                Response::default(),
            ],
        ];
        for list in cases {
            let expected = Responses {
                responses: list.clone(),
                ..Default::default()
            }
            .encode_to_vec();
            let mut streamed = Vec::new();
            for item in &list {
                write_response_record(&mut streamed, item).expect("write");
            }
            assert_eq!(streamed, expected);
        }
    }
}
