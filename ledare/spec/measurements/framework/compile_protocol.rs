// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Protocol-level deck compilation shared by the standalone CLI
//! (`//ledare/spec/measurements/framework:compile_rust`, `compile_main.rs`) and
//! the in-process PyO3 extension (`:compile_extension`, `compile_extension.rs`,
//! module `_compile`).
//!
//! Performs strict call-id pairing (`pair_calls`, matching `compile.py`'s
//! `_paired`), inspects planned simulations for `Noise` analyses
//! (`needs_cell_devices`), compiles each planned call through
//! `//ledare/sim/compile` (`sim_compile`), isolates per-call compilation errors
//! in `Response.error` (clean Rust messages, no Python tracebacks), passes
//! `done` and `error` outcomes through unchanged, and writes deterministic
//! length-delimited field-1 `Responses` records so callers can stream directly
//! to disk (`compile_rust`) or accumulate exact chunked bytes (`_compile`).

use std::collections::{HashMap, HashSet};
use std::io::Write;

use buffa::{Message, MessageField};
use compile_rust_proto::ledare::sim::analysis;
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
pub const RESPONSES_FIELD_TAG: u8 = (1 << 3) | 2;

/// Error returned by [`compile_each`]: either a protocol/validation error or an
/// error produced by the caller's response sink.
#[derive(Debug)]
pub enum CompileEachError<E> {
    Protocol(String),
    Sink(E),
}

/// Returns whether any planned simulation in `plans` contains a `Noise`
/// analysis and therefore requires the PDK's compiled `CellDevices` table
/// (`simulator.py`'s `has_noise`).
pub fn needs_cell_devices(plans: &Responses) -> bool {
    plans.responses.iter().any(|resp| {
        let Some(response::Outcome::Planned(stage)) = &resp.outcome else {
            return false;
        };
        stage.plans.iter().any(|sim| {
            sim.analyses
                .iter()
                .any(|a| matches!(a.kind, Some(analysis::Kind::Noise(_))))
        })
    })
}

/// Returns the PDK name from `compile_inputs`, or `None` if `pdk` is unset or
/// unnamed.
pub fn pdk_name(compile_inputs: &CompileInputs) -> Option<&str> {
    compile_inputs
        .pdk
        .as_option()
        .map(|p| p.name.as_str())
        .filter(|name| !name.is_empty())
}

/// Pairs each response in `plans` with its matching `CompileCall` in
/// `compile_inputs`, in `plans`'s order (`compile.py`'s `_paired`).
///
/// Refuses duplicate call ids in either file and any response id (including
/// `done` or `error`) absent from `compile_inputs`. When `subset` is false
/// (round 0), also refuses any unmatched surplus call in `compile_inputs`.
pub fn pair_calls<'a>(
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
    cell_devices: Option<&HashMap<String, Vec<String>>>,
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
        let has_noise = plan
            .analyses
            .iter()
            .any(|a| matches!(a.kind, Some(analysis::Kind::Noise(_))));
        if has_noise && cell_devices.is_none() {
            return Err(format!(
                "{} has no cell_devices for Noise analysis; pass cell_devices or depend on //ledare/pdk:cell_devices",
                pdk.name
            ));
        }
        let sim = adapt::simulation_of(plan)?;
        let compiled = deck::compile_simulation(
            fixture,
            &condition,
            &sim,
            pdk,
            Some(read_back),
            cell_devices,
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

/// Compiles a single response, passing `done` and `error` through unchanged
/// and isolating per-call compilation errors in `Response.error`.
pub fn compile_one_response(
    resp: &Response,
    call: &CompileCall,
    compile_inputs: &CompileInputs,
    fixture_cache: &mut HashMap<String, Result<ExtractedFixture, String>>,
    read_back: readback::Source,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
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

/// Pairs calls, validates upfront requirements, compiles each response in
/// order, and passes it to `on_response`.
///
/// Refuses upfront (before calling `on_response`) if pairing fails or if any
/// planned simulation contains a `Noise` analysis while `compile_inputs` names
/// a PDK and `cell_devices` is `None`.
pub fn compile_each<E>(
    compile_inputs: &CompileInputs,
    plans: &Responses,
    read_back: readback::Source,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    subset: bool,
    mut on_response: impl FnMut(&Response) -> Result<(), E>,
) -> Result<(), CompileEachError<E>> {
    let pairs = pair_calls(compile_inputs, plans, subset).map_err(CompileEachError::Protocol)?;
    if cell_devices.is_none()
        && let Some(pdk) = compile_inputs.pdk.as_option()
        && needs_cell_devices(plans)
    {
        return Err(CompileEachError::Protocol(format!(
            "{} has no cell_devices for Noise analysis; pass cell_devices or depend on //ledare/pdk:cell_devices",
            pdk.name
        )));
    }

    let mut fixture_cache: HashMap<String, Result<ExtractedFixture, String>> = HashMap::new();
    let mut spice_cache = SpiceCache::new();
    for (resp, call) in pairs {
        let compiled = compile_one_response(
            resp,
            call,
            compile_inputs,
            &mut fixture_cache,
            read_back,
            cell_devices,
            &mut spice_cache,
        );
        on_response(&compiled).map_err(CompileEachError::Sink)?;
    }
    Ok(())
}

fn encode_varint(mut value: u64, out: &mut [u8; 10]) -> usize {
    let mut idx = 0usize;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out[idx] = byte;
        idx += 1;
        if value == 0 {
            break;
        }
    }
    idx
}

/// Writes `resp` as a length-delimited field-1 record of
/// `ledare.measurements.Responses` directly to `writer`.
pub fn write_response_record(writer: &mut impl Write, resp: &Response) -> std::io::Result<()> {
    let encoded = resp.encode_to_vec();
    let mut varint = [0u8; 10];
    let varint_len = encode_varint(encoded.len() as u64, &mut varint);
    writer.write_all(&[RESPONSES_FIELD_TAG])?;
    writer.write_all(&varint[..varint_len])?;
    writer.write_all(&encoded)
}

/// Encodes `resp` as a length-delimited field-1 record of
/// `ledare.measurements.Responses` into a freshly sized `Vec<u8>`.
pub fn encode_response_record(resp: &Response) -> Vec<u8> {
    let encoded = resp.encode_to_vec();
    let mut varint = [0u8; 10];
    let varint_len = encode_varint(encoded.len() as u64, &mut varint);
    let mut out = Vec::with_capacity(1 + varint_len + encoded.len());
    out.push(RESPONSES_FIELD_TAG);
    out.extend_from_slice(&varint[..varint_len]);
    out.extend_from_slice(&encoded);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use compile_rust_proto::ledare::sim::{Analysis, Simulation};
    use preparation_rust_proto::ledare::spec::WorkflowState;

    #[test]
    fn streamed_and_encoded_response_records_match_buffa_encode_to_vec() {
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
            let mut chunked = Vec::new();
            for item in &list {
                write_response_record(&mut streamed, item).expect("write");
                chunked.extend_from_slice(&encode_response_record(item));
            }
            assert_eq!(streamed, expected);
            assert_eq!(chunked, expected);
        }
    }

    #[test]
    fn needs_cell_devices_detects_only_noise_analyses() {
        let empty = Responses::default();
        assert!(!needs_cell_devices(&empty));

        let op_only = Responses {
            responses: vec![Response {
                id: "op".to_string(),
                outcome: Some(response::Outcome::Planned(Box::new(Planned {
                    plans: vec![Simulation {
                        analyses: vec![Analysis {
                            kind: Some(analysis::Kind::Op(Box::default())),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(!needs_cell_devices(&op_only));

        let with_noise = Responses {
            responses: vec![
                op_only.responses[0].clone(),
                Response {
                    id: "n".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![Simulation {
                            analyses: vec![Analysis {
                                kind: Some(analysis::Kind::Noise(Box::default())),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(needs_cell_devices(&with_noise));
    }
}
