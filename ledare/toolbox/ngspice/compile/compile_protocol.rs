// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Protocol-level deck compilation shared by the standalone CLI
//! (`//ledare/toolbox/ngspice/compile:compile_rust`, `compile_main.rs`) and
//! the in-process PyO3 extension (`:compile_extension`, `compile_extension.rs`,
//! module `_compile`).
//!
//! Performs strict call-id pairing (`pair_calls`) across `CompileInputs` and
//! `Responses`, inspects planned simulations for `Noise` analyses
//! (`needs_cell_devices`), compiles each planned call through
//! `//ledare/toolbox/ngspice/compile` (`sim_compile`), isolates per-call
//! compilation errors in `Response.error` (clean Rust messages, no Python
//! tracebacks), passes
//! `done` and `error` outcomes through unchanged, and writes deterministic
//! length-delimited field-1 `Responses` records so callers can stream directly
//! to disk (`compile_rust`) or accumulate exact chunked bytes (`_compile`).

use std::collections::{HashMap, HashSet};
use std::io::Write;

use buffa::{Message, MessageField};
use compile_rust_proto::ledare::sim::analysis;
use ledare_literals::quoted;
use protocol_rust_proto::ledare::measurements::{
    CompileCall, CompileInputs, Planned, PlannedSimulation, Response, Responses, response,
};
use sim_compile::adapt::{self, ExtractedFixture};
use sim_compile::deck;
use sim_compile::process::Process;
use sim_compile::readback;
use sim_compile::spice_writer::SpiceCache;
use simulation_rust_proto::ledare::Simulation;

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
/// analysis and therefore requires the PDK's compiled `CellDevices`
/// table.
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
/// `compile_inputs`, in `plans`'s order.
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
                quoted(&call.id)
            ));
        }
    }
    let mut seen_responses: HashSet<&'a str> = HashSet::with_capacity(plans.responses.len());
    let mut pairs: Vec<(&'a Response, &'a CompileCall)> = Vec::with_capacity(plans.responses.len());
    for resp in &plans.responses {
        if !seen_responses.insert(resp.id.as_str()) {
            return Err(format!("duplicate response id {}", quoted(&resp.id)));
        }
        let Some(&call) = by_id.get(resp.id.as_str()) else {
            return Err(format!(
                "no compile input for response id {}",
                quoted(&resp.id)
            ));
        };
        pairs.push((resp, call));
    }
    if !subset {
        let unmatched: Vec<String> = compile_inputs
            .calls
            .iter()
            .filter(|call| !seen_responses.contains(call.id.as_str()))
            .map(|call| quoted(&call.id))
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

fn get_or_extract_fixture<'a>(
    compile_inputs: &CompileInputs,
    name: &str,
    cache: &'a mut HashMap<String, Result<ExtractedFixture, String>>,
) -> Result<&'a ExtractedFixture, String> {
    if !cache.contains_key(name) {
        let extracted = match compile_inputs.fixtures.get(name) {
            Some(fixture_proto) => adapt::extract_fixture(fixture_proto),
            None => Err(format!(
                "the compile inputs have no fixture {}",
                quoted(name)
            )),
        };
        cache.insert(name.to_string(), extracted);
    }
    match cache.get(name).expect("just inserted") {
        Ok(fixture) => Ok(fixture),
        Err(err) => Err(err.clone()),
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_planned_simulations(
    stage: &Planned,
    call: &CompileCall,
    compile_inputs: &CompileInputs,
    process: Option<&Process>,
    fixture_cache: &mut HashMap<String, Result<ExtractedFixture, String>>,
    read_back: readback::Source,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    spice_cache: &mut SpiceCache,
) -> Result<Planned, String> {
    let Some(cond_proto) = call.condition.as_option() else {
        return Err(format!("call {} has no condition", quoted(&call.id)));
    };
    if !stage.simulations.is_empty() {
        return Err("planned response already holds compiled simulations".to_string());
    }
    if stage.plans.is_empty() {
        return Err("a stage must plan simulations".to_string());
    }
    let Some(pdk) = process else {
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
        let found = prepared_session::prepared(compiled)?;
        simulations.push(PlannedSimulation {
            request: MessageField::some(found.request),
            session: MessageField::some(found.session),
            stressed: found
                .stressed
                .map_or_else(MessageField::none, MessageField::some),
            probes: found.probes,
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

/// Compiles a single response, on `process`, the PDK of `compile_inputs`
/// with its simulator's configuration, passing `done` and `error` through
/// unchanged and isolating per-call compilation errors in `Response.error`.
#[allow(clippy::too_many_arguments)]
pub fn compile_one_response(
    resp: &Response,
    call: &CompileCall,
    compile_inputs: &CompileInputs,
    process: Option<&Process>,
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
                process,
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
                    quoted(&resp.id),
                    quoted(outcome_name),
                ))),
                ..Default::default()
            }
        }
    }
}

/// The PDK that `compile_inputs` names, with `simulation`, its simulator's
/// configuration, which the deck compiler takes as an input of its own
/// (`--simulation`), not through the compile inputs; None where they name
/// no PDK. Refuses a PDK without its configuration.
pub fn process_of(
    compile_inputs: &CompileInputs,
    simulation: Option<&Simulation>,
) -> Result<Option<Process>, String> {
    let Some(pdk) = compile_inputs.pdk.as_option() else {
        return Ok(None);
    };
    let simulation = simulation.ok_or_else(|| {
        format!(
            "{} has no simulator's configuration; pass the PDK's `ledare.Simulation`",
            pdk.name
        )
    })?;
    Ok(Some(Process::new(pdk.clone(), simulation.clone())))
}

/// Pairs calls, validates upfront requirements, compiles each response in
/// order, on the PDK of `compile_inputs` with `simulation`, its simulator's
/// configuration, and passes it to `on_response`.
///
/// Refuses upfront (before calling `on_response`) if pairing fails, if
/// `compile_inputs` names a PDK and `simulation` is `None`, or if any
/// planned simulation contains a `Noise` analysis while `compile_inputs` names
/// a PDK and `cell_devices` is `None`.
pub fn compile_each<E>(
    compile_inputs: &CompileInputs,
    simulation: Option<&Simulation>,
    plans: &Responses,
    read_back: readback::Source,
    cell_devices: Option<&HashMap<String, Vec<String>>>,
    subset: bool,
    mut on_response: impl FnMut(&Response) -> Result<(), E>,
) -> Result<(), CompileEachError<E>> {
    let pairs = pair_calls(compile_inputs, plans, subset).map_err(CompileEachError::Protocol)?;
    let process = process_of(compile_inputs, simulation).map_err(CompileEachError::Protocol)?;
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
            process.as_ref(),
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
    use std::fs;
    use std::path::PathBuf;

    use circuit_rust_proto::ledare::{
        Device, IdealResistor, Module, Netlist, Package, Port, SourceValue, VoltageSource, device,
        module, port,
    };
    use compile_rust_proto::ledare::sim::{
        Analysis, Condition, Drive, Fixture, Simulation, analysis,
    };
    use pdk_rust_proto::ledare::Pdk;
    use preparation_rust_proto::ledare::spec::{PreparedSession, WorkflowState};
    use quantity_rust_proto::ledare::Quantity;
    use session_buffa_proto::ledare::sim::{Output, SessionRequest};
    use simulation_rust_proto::ledare::Simulation as SimulatorConfig;

    use super::*;

    /// Whole golden `PlannedSimulation` for `simple_fixture()` + `gf_pdk()` +
    /// `nominal_condition()` + `op_sim(vec![])`, recorded once from the Python
    /// deck compiler (`//ledare/spec/measurements/framework:compile`) at main
    /// commit 80b087723fe6608e6b5b79f70e36e302ab79fc0a.
    fn simple_fixture_op_golden() -> PlannedSimulation {
        let deck = concat!(
            "* ledare testbench bench_5ef480a7fa57\n",
            ".options klu klu_refine=apply klu_refine_kcl=on\n",
            ".include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/design.ngspice\"\n",
            ".include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/sm141064.ngspice.cap_mim.section\"\n",
            ".include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/sm141064.ngspice.typical.section\"\n",
            ".include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/sm141064.ngspice.res_typical.section\"\n",
            ".include \"@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/sm141064.ngspice.mimcap_typical.section\"\n",
            ".temp 27.0\n",
            "\n",
            "* testbench bench_5ef480a7fa57\n",
            "VVIN inp 0 DC 0.0\n",
            "RR1 inp out 1000.0\n",
            "\n",
            ".control\n",
            "set filetype=binary\n",
            "optran 1 1 1 0 0 0\n",
            "save v(inp) v(out) i(VVIN)\n",
            "alter VVIN dc = 1.0\n",
            "destroy all\n",
            "option reltol=1e-6\n",
            "op\n",
            "write @LEDARE_OUTPUT@/0_0.raw all\n",
            "destroy all\n",
            "set ledare_status = $sim_status\n",
            "set ledare_point = @LEDARE_OUTPUT@/0_op.raw\n",
            "set ledare_listed = @LEDARE_OUTPUT@/0_devices.show\n",
            "option reltol=1e-6\n",
            "op >& ledare_capture.log\n",
            "if $sim_status = 0\n",
            "write $ledare_point all\n",
            "set show_exact\n",
            "show m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i > $ledare_listed\n",
            "unset show_exact\n",
            "else\n",
            "let no_operating_point = 1\n",
            "setscale no_operating_point\n",
            "write $ledare_point no_operating_point\n",
            "echo no operating point > $ledare_listed\n",
            "end\n",
            "set sim_status = $ledare_status\n",
            "unset ledare_status ledare_point ledare_listed\n",
            "destroy all\n",
            "set show_exact\n",
            "show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_0.show\n",
            ".endc\n",
            ".end\n",
        );
        PlannedSimulation {
            request: MessageField::some(SessionRequest {
                deck: deck.to_string(),
                spiceinit: vec!["set ngbehavior=hsa".to_string()],
                outputs: vec![
                    Output {
                        name: "0_0.raw".to_string(),
                        plot_prefix: "operating point".to_string(),
                        ..Default::default()
                    },
                    Output {
                        name: "0_op.raw".to_string(),
                        plot_prefix: "operating point".to_string(),
                        ..Default::default()
                    },
                    Output {
                        name: "0_devices.show".to_string(),
                        text: true,
                        ..Default::default()
                    },
                    Output {
                        name: "stress_0.show".to_string(),
                        text: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            session: MessageField::some(PreparedSession {
                digest: "dc48aff7a2aeef710a96c6431f37c6346e34cf7a8a88a8eef75af2d9fd5f9839"
                    .to_string(),
                seed: 0,
                commands: vec!["option reltol=1e-6\nop".to_string()],
                plot_prefixes: vec!["operating point".to_string()],
                mismatch_models: false,
                shared: 675,
                seams: Vec::new(),
                estimates: Vec::new(),
                added: Vec::new(),
                read_back: "show".to_string(),
                mosfets: 0,
                fingers: 0,
                ..Default::default()
            }),
            stressed: MessageField::none(),
            probes: Vec::new(),
            ..Default::default()
        }
    }

    fn gf_pdk() -> Pdk {
        let r = runfiles::Runfiles::create().expect("runfiles");
        let rlocation = std::env::var("GF180MCUD_PDK").expect("GF180MCUD_PDK env var");
        let path: PathBuf = runfiles::rlocation!(r, rlocation).expect("rlocation");
        let bytes = fs::read(&path).expect("read PDK binpb");
        build_decode::decode::<Pdk>(&bytes).expect("decode Pdk")
    }

    /// gf180mcuD's ngspice simulator's configuration.
    fn gf_simulation() -> SimulatorConfig {
        let r = runfiles::Runfiles::create().expect("runfiles");
        let rlocation =
            std::env::var("GF180MCUD_SIMULATION").expect("GF180MCUD_SIMULATION env var");
        let path: PathBuf = runfiles::rlocation!(r, rlocation).expect("rlocation");
        let bytes = fs::read(&path).expect("read the simulator's configuration");
        SimulatorConfig::decode_from_slice(&bytes).expect("decode Simulation")
    }

    fn nominal_condition() -> Condition {
        Condition {
            corner: "tt".to_string(),
            passive_corner: "tt".to_string(),
            temperature: MessageField::some(Quantity {
                value: Some(27.0),
                unit: Some("degC".to_string()),
                ..Default::default()
            }),
            supply_scale: MessageField::some(Quantity {
                value: Some(1.0),
                unit: Some("1".to_string()),
                ..Default::default()
            }),
            supply_class: "core".to_string(),
            ..Default::default()
        }
    }

    fn simple_fixture() -> Fixture {
        let module = Module {
            name: "bench_000000000000".to_string(),
            kind: buffa::EnumValue::Known(module::Kind::TESTBENCH),
            ports: vec![Port {
                name: "gnd".to_string(),
                direction: buffa::EnumValue::Known(port::Direction::INOUT),
                role: buffa::EnumValue::Known(port::Role::GROUND),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["gnd".to_string(), "inp".to_string(), "out".to_string()],
                devices: vec![
                    Device {
                        name: "VIN".to_string(),
                        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                            p: "inp".to_string(),
                            n: "gnd".to_string(),
                            value: MessageField::some(SourceValue {
                                dc: 1.0,
                                ..Default::default()
                            }),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Device {
                        name: "R1".to_string(),
                        kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
                            a: "inp".to_string(),
                            b: "out".to_string(),
                            ohms: 1e3,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        Fixture {
            testbench: MessageField::some(Package {
                top: "bench_000000000000".to_string(),
                modules: vec![module],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn op_sim(drives: Vec<Drive>) -> Simulation {
        Simulation {
            analyses: vec![Analysis {
                kind: Some(analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            drives,
            ..Default::default()
        }
    }

    fn compile_collect(
        inputs: &CompileInputs,
        plans: &Responses,
        subset: bool,
    ) -> Result<Vec<Response>, String> {
        let mut out = Vec::new();
        compile_each(
            inputs,
            Some(&gf_simulation()),
            plans,
            readback::Source::Shown,
            Some(&HashMap::new()),
            subset,
            |resp| -> Result<(), std::convert::Infallible> {
                out.push(resp.clone());
                Ok(())
            },
        )
        .map_err(|err| match err {
            CompileEachError::Protocol(msg) => msg,
            CompileEachError::Sink(never) => match never {},
        })?;
        Ok(out)
    }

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

    /// Replaces Python `compile.py::_CompileInputs.fixture` error and caching
    /// behavior (and literal-word coverage for `compile_extension_test.py`'s
    /// `no_fix` case): missing or invalid fixtures isolate per-call errors with
    /// exact words and cache the error across repeated calls without affecting
    /// `done` passthroughs.
    #[test]
    fn compile_each_missing_fixture_and_error_caching() {
        let done_state = WorkflowState {
            type_name: "ledare.spec.NamedValue".to_string(),
            payload: vec![1, 2, 3],
            ..Default::default()
        };
        let mut fixtures = buffa::alloc::collections::BTreeMap::new();
        fixtures.insert("empty_tb".to_string(), Fixture::default());

        let inputs = CompileInputs {
            pdk: MessageField::some(gf_pdk()),
            fixtures,
            calls: vec![
                CompileCall {
                    id: "miss_1".to_string(),
                    fixture: "missing".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "miss_2".to_string(),
                    fixture: "missing".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "empty_1".to_string(),
                    fixture: "empty_tb".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "empty_2".to_string(),
                    fixture: "empty_tb".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "done_on_missing".to_string(),
                    fixture: "missing".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let plans = Responses {
            responses: vec![
                Response {
                    id: "miss_1".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "miss_2".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "empty_1".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "empty_2".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "done_on_missing".to_string(),
                    outcome: Some(response::Outcome::Done(Box::new(done_state.clone()))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let got = compile_collect(&inputs, &plans, false).expect("compile_each");
        assert_eq!(
            got,
            vec![
                Response {
                    id: "miss_1".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "the compile inputs have no fixture 'missing'".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "miss_2".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "the compile inputs have no fixture 'missing'".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "empty_1".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "a fixture without its testbench".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "empty_2".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "a fixture without its testbench".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "done_on_missing".to_string(),
                    outcome: Some(response::Outcome::Done(Box::new(done_state.clone()))),
                    ..Default::default()
                },
            ]
        );

        // Observe fixture caching directly through `compile_one_response`'s
        // `fixture_cache` parameter: once an entry is cached (missing error,
        // extraction error, or valid `ExtractedFixture`), subsequent calls
        // serve the cached result even if `compile_inputs.fixtures` is mutated
        // underneath — so removing caching fails the cached-entry assertions.
        let mut fixture_cache: HashMap<String, Result<ExtractedFixture, String>> = HashMap::new();
        let mut spice_cache = SpiceCache::default();
        let empty_cd = HashMap::new();
        let make_plan = |id: &str| Response {
            id: id.to_string(),
            outcome: Some(response::Outcome::Planned(Box::new(Planned {
                plans: vec![op_sim(vec![])],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let make_call = |id: &str, fixture: &str| CompileCall {
            id: id.to_string(),
            fixture: fixture.to_string(),
            condition: MessageField::some(nominal_condition()),
            ..Default::default()
        };

        // 1. `done` passthrough never touches `fixture_cache`.
        let done_resp = compile_one_response(
            &Response {
                id: "done_on_missing".to_string(),
                outcome: Some(response::Outcome::Done(Box::new(done_state.clone()))),
                ..Default::default()
            },
            &make_call("done_on_missing", "missing"),
            &inputs,
            process_of(&inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert_eq!(
            done_resp,
            Response {
                id: "done_on_missing".to_string(),
                outcome: Some(response::Outcome::Done(Box::new(done_state))),
                ..Default::default()
            }
        );
        assert!(fixture_cache.is_empty());

        // 2. Missing fixture error is cached: even after `"missing"` is added
        //    as a valid fixture to `repaired_inputs`, the cached error wins.
        let miss1 = compile_one_response(
            &make_plan("miss_1"),
            &make_call("miss_1", "missing"),
            &inputs,
            process_of(&inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert_eq!(
            miss1.outcome,
            Some(response::Outcome::Error(
                "the compile inputs have no fixture 'missing'".to_string(),
            ))
        );
        assert!(matches!(
            fixture_cache.get("missing"),
            Some(Err(msg)) if msg == "the compile inputs have no fixture 'missing'"
        ));
        let mut repaired_inputs = inputs.clone();
        repaired_inputs
            .fixtures
            .insert("missing".to_string(), simple_fixture());
        let miss2_cached = compile_one_response(
            &make_plan("miss_2"),
            &make_call("miss_2", "missing"),
            &repaired_inputs,
            process_of(&repaired_inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert_eq!(
            miss2_cached,
            Response {
                id: "miss_2".to_string(),
                outcome: Some(response::Outcome::Error(
                    "the compile inputs have no fixture 'missing'".to_string(),
                )),
                ..Default::default()
            }
        );

        // 3. Invalid fixture extraction error is cached: even after `"empty_tb"`
        //    is replaced with `simple_fixture()`, the cached error wins.
        let empty1 = compile_one_response(
            &make_plan("empty_1"),
            &make_call("empty_1", "empty_tb"),
            &inputs,
            process_of(&inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert_eq!(
            empty1.outcome,
            Some(response::Outcome::Error(
                "a fixture without its testbench".to_string(),
            ))
        );
        assert!(matches!(
            fixture_cache.get("empty_tb"),
            Some(Err(msg)) if msg == "a fixture without its testbench"
        ));
        repaired_inputs
            .fixtures
            .insert("empty_tb".to_string(), simple_fixture());
        let empty2_cached = compile_one_response(
            &make_plan("empty_2"),
            &make_call("empty_2", "empty_tb"),
            &repaired_inputs,
            process_of(&repaired_inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert_eq!(
            empty2_cached,
            Response {
                id: "empty_2".to_string(),
                outcome: Some(response::Outcome::Error(
                    "a fixture without its testbench".to_string(),
                )),
                ..Default::default()
            }
        );

        // 4. Successful fixture extraction is cached: clearing `fixtures` on the
        //    second call still produces the exact golden `PlannedSimulation`.
        let mut valid_inputs = CompileInputs {
            pdk: MessageField::some(gf_pdk()),
            fixtures: buffa::alloc::collections::BTreeMap::from([(
                "bench".to_string(),
                simple_fixture(),
            )]),
            calls: Vec::new(),
            ..Default::default()
        };
        let ok1 = compile_one_response(
            &make_plan("ok_1"),
            &make_call("ok_1", "bench"),
            &valid_inputs,
            process_of(&valid_inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        assert!(matches!(fixture_cache.get("bench"), Some(Ok(_))));
        valid_inputs.fixtures.clear();
        let ok2_cached = compile_one_response(
            &make_plan("ok_2"),
            &make_call("ok_2", "bench"),
            &valid_inputs,
            process_of(&valid_inputs, Some(&gf_simulation()))
                .unwrap()
                .as_ref(),
            &mut fixture_cache,
            readback::Source::Shown,
            Some(&empty_cd),
            &mut spice_cache,
        );
        let expected_sim = simple_fixture_op_golden();
        assert_eq!(
            ok1,
            Response {
                id: "ok_1".to_string(),
                outcome: Some(response::Outcome::Planned(Box::new(Planned {
                    simulations: vec![expected_sim.clone()],
                    ..Default::default()
                }))),
                ..Default::default()
            }
        );
        assert_eq!(
            ok2_cached,
            Response {
                id: "ok_2".to_string(),
                outcome: Some(response::Outcome::Planned(Box::new(Planned {
                    simulations: vec![expected_sim],
                    ..Default::default()
                }))),
                ..Default::default()
            }
        );
    }

    /// A PDK compiles with its simulator's configuration: compile inputs that
    /// name a PDK, given none, are refused before any response is compiled.
    #[test]
    fn compile_each_refuses_a_pdk_without_its_simulators_configuration() {
        let inputs = CompileInputs {
            pdk: MessageField::some(gf_pdk()),
            ..Default::default()
        };
        let mut emitted = 0usize;
        let err = compile_each(
            &inputs,
            None,
            &Responses::default(),
            readback::Source::Shown,
            Some(&HashMap::new()),
            false,
            |_| -> Result<(), std::convert::Infallible> {
                emitted += 1;
                Ok(())
            },
        )
        .expect_err("a PDK without its configuration");
        let msg = match err {
            CompileEachError::Protocol(msg) => msg,
            CompileEachError::Sink(never) => match never {},
        };
        assert_eq!(
            msg,
            "gf180mcuD has no simulator's configuration; pass the PDK's `ledare.Simulation`"
        );
        assert_eq!(emitted, 0);
        assert_eq!(process_of(&CompileInputs::default(), None), Ok(None));
    }

    /// Replaces Python `compile.py::_CompileInputs.condition` /
    /// `program_test.py::test_a_request_is_refused_with_why` ("compile inputs
    /// name no PDK") on a non-Noise planned call, while passing through
    /// sibling `done` and `error` outcomes unchanged.
    #[test]
    fn compile_each_missing_pdk_on_non_noise_call() {
        let mut fixtures = buffa::alloc::collections::BTreeMap::new();
        fixtures.insert("bench".to_string(), simple_fixture());
        let done_state = WorkflowState {
            type_name: "t".to_string(),
            payload: vec![7],
            ..Default::default()
        };
        let inputs = CompileInputs {
            pdk: MessageField::none(),
            fixtures,
            calls: vec![
                CompileCall {
                    id: "op".to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "done".to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
                CompileCall {
                    id: "err".to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let plans = Responses {
            responses: vec![
                Response {
                    id: "op".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "done".to_string(),
                    outcome: Some(response::Outcome::Done(Box::new(done_state.clone()))),
                    ..Default::default()
                },
                Response {
                    id: "err".to_string(),
                    outcome: Some(response::Outcome::Error("type failed".to_string())),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let got = compile_collect(&inputs, &plans, false).expect("compile_each");
        assert_eq!(
            got,
            vec![
                Response {
                    id: "op".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "compile inputs name no PDK".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "done".to_string(),
                    outcome: Some(response::Outcome::Done(Box::new(done_state))),
                    ..Default::default()
                },
                Response {
                    id: "err".to_string(),
                    outcome: Some(response::Outcome::Error("type failed".to_string())),
                    ..Default::default()
                },
            ]
        );
    }

    /// Replaces Python `compile_test.py::test_malformed_plans_are_refused_per_call`
    /// ("unexpected result outcome") and covers all three non-plan outcomes
    /// (`result`, `figure`, and unset `none`) with exact literal words.
    #[test]
    fn compile_each_refuses_result_figure_and_none_outcomes() {
        let mut fixtures = buffa::alloc::collections::BTreeMap::new();
        fixtures.insert("bench".to_string(), simple_fixture());
        let inputs = CompileInputs {
            pdk: MessageField::some(gf_pdk()),
            fixtures,
            calls: ["r", "f", "n"]
                .into_iter()
                .map(|id| CompileCall {
                    id: id.to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let plans = Responses {
            responses: vec![
                Response {
                    id: "r".to_string(),
                    outcome: Some(response::Outcome::Result(Box::default())),
                    ..Default::default()
                },
                Response {
                    id: "f".to_string(),
                    outcome: Some(response::Outcome::Figure(Box::default())),
                    ..Default::default()
                },
                Response {
                    id: "n".to_string(),
                    outcome: None,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let got = compile_collect(&inputs, &plans, false).expect("compile_each");
        assert_eq!(
            got,
            vec![
                Response {
                    id: "r".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "response 'r' has outcome 'result', expected planned, done or error"
                            .to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "f".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "response 'f' has outcome 'figure', expected planned, done or error"
                            .to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "n".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "response 'n' has outcome 'none', expected planned, done or error"
                            .to_string(),
                    )),
                    ..Default::default()
                },
            ]
        );
    }

    /// Replaces Python `compile_test.py::test_passthrough_and_per_call_error_isolation`
    /// for multi-simulation calls: when simulation 1 fails after simulation 0
    /// succeeds, the whole call becomes a single `Response.error` with no
    /// partial `Planned` leaked, while a sibling call compiles cleanly.
    #[test]
    fn compile_each_later_simulation_failure_isolates_whole_call() {
        let mut fixtures = buffa::alloc::collections::BTreeMap::new();
        fixtures.insert("bench".to_string(), simple_fixture());
        let inputs = CompileInputs {
            pdk: MessageField::some(gf_pdk()),
            fixtures,
            calls: ["bad", "ok"]
                .into_iter()
                .map(|id| CompileCall {
                    id: id.to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let bad_drive = Drive {
            source: "NO_SUCH".to_string(),
            value: MessageField::some(SourceValue {
                dc: 0.5,
                ..Default::default()
            }),
            ..Default::default()
        };
        let plans = Responses {
            responses: vec![
                Response {
                    id: "bad".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![]), op_sim(vec![bad_drive])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Response {
                    id: "ok".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        plans: vec![op_sim(vec![])],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let got = compile_collect(&inputs, &plans, false).expect("compile_each");
        assert_eq!(
            got,
            vec![
                Response {
                    id: "bad".to_string(),
                    outcome: Some(response::Outcome::Error(
                        "a simulation drives NO_SUCH, which the fixture lacks".to_string(),
                    )),
                    ..Default::default()
                },
                Response {
                    id: "ok".to_string(),
                    outcome: Some(response::Outcome::Planned(Box::new(Planned {
                        simulations: vec![simple_fixture_op_golden()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ]
        );
    }

    /// Replaces Python `compile_test.py::test_call_id_pairing_refusals` directly
    /// at the Rust `compile_each` boundary: all 9 pairing refusals fail upfront
    /// before invoking the sink callback, and `subset = true` accepts a strict
    /// subset and an empty response list.
    #[test]
    fn compile_each_all_pairing_refusals_and_subset() {
        let mut fixtures = buffa::alloc::collections::BTreeMap::new();
        fixtures.insert("bench".to_string(), simple_fixture());
        let pdk = gf_pdk();
        let make_inputs = |ids: &[&str]| CompileInputs {
            pdk: MessageField::some(pdk.clone()),
            fixtures: fixtures.clone(),
            calls: ids
                .iter()
                .map(|id| CompileCall {
                    id: (*id).to_string(),
                    fixture: "bench".to_string(),
                    condition: MessageField::some(nominal_condition()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let done = |id: &str| Response {
            id: id.to_string(),
            outcome: Some(response::Outcome::Done(Box::default())),
            ..Default::default()
        };
        let planned = |id: &str| Response {
            id: id.to_string(),
            outcome: Some(response::Outcome::Planned(Box::new(Planned {
                plans: vec![op_sim(vec![])],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let error = |id: &str| Response {
            id: id.to_string(),
            outcome: Some(response::Outcome::Error("boom".to_string())),
            ..Default::default()
        };

        let cases: [(&str, CompileInputs, Responses, bool, &str); 9] = [
            (
                "missing input for planned response",
                make_inputs(&[]),
                Responses {
                    responses: vec![planned("ghost")],
                    ..Default::default()
                },
                false,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input for done response",
                make_inputs(&["other"]),
                Responses {
                    responses: vec![done("ghost")],
                    ..Default::default()
                },
                false,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input for error response",
                make_inputs(&["other"]),
                Responses {
                    responses: vec![error("ghost")],
                    ..Default::default()
                },
                false,
                "no compile input for response id 'ghost'",
            ),
            (
                "missing input in subset mode",
                make_inputs(&["a"]),
                Responses {
                    responses: vec![done("ghost")],
                    ..Default::default()
                },
                true,
                "no compile input for response id 'ghost'",
            ),
            (
                "surplus input in round 0",
                make_inputs(&["a", "b"]),
                Responses {
                    responses: vec![done("a")],
                    ..Default::default()
                },
                false,
                "compile inputs have unmatched call id(s): 'b'",
            ),
            (
                "duplicate compile input id aligned 1:1",
                make_inputs(&["dup", "dup"]),
                Responses {
                    responses: vec![done("dup"), done("dup")],
                    ..Default::default()
                },
                false,
                "duplicate compile input call id 'dup'",
            ),
            (
                "duplicate compile input id in subset mode",
                make_inputs(&["dup", "dup"]),
                Responses {
                    responses: vec![done("dup")],
                    ..Default::default()
                },
                true,
                "duplicate compile input call id 'dup'",
            ),
            (
                "duplicate response id",
                make_inputs(&["a"]),
                Responses {
                    responses: vec![done("a"), done("a")],
                    ..Default::default()
                },
                false,
                "duplicate response id 'a'",
            ),
            (
                "duplicate response id in subset mode",
                make_inputs(&["a", "b"]),
                Responses {
                    responses: vec![done("a"), done("a")],
                    ..Default::default()
                },
                true,
                "duplicate response id 'a'",
            ),
        ];

        for (label, inputs, plans, subset, expected) in cases {
            let mut emitted = 0usize;
            let err = compile_each(
                &inputs,
                Some(&gf_simulation()),
                &plans,
                readback::Source::Shown,
                Some(&HashMap::new()),
                subset,
                |_| -> Result<(), std::convert::Infallible> {
                    emitted += 1;
                    Ok(())
                },
            )
            .expect_err(label);
            let msg = match err {
                CompileEachError::Protocol(msg) => msg,
                CompileEachError::Sink(never) => match never {},
            };
            assert_eq!(msg, expected, "{label}");
            assert_eq!(
                emitted, 0,
                "{label}: callback must not run on pairing error"
            );
        }

        let subset_got = compile_collect(
            &make_inputs(&["a", "b"]),
            &Responses {
                responses: vec![planned("b")],
                ..Default::default()
            },
            true,
        )
        .expect("subset one");
        let full_b = compile_collect(
            &make_inputs(&["b"]),
            &Responses {
                responses: vec![planned("b")],
                ..Default::default()
            },
            false,
        )
        .expect("full b");
        assert_eq!(full_b.len(), 1);
        assert!(matches!(
            &full_b[0].outcome,
            Some(response::Outcome::Planned(stage)) if stage.simulations.len() == 1
        ));
        assert_eq!(subset_got, full_b);

        let empty_got = compile_collect(&make_inputs(&["a", "b"]), &Responses::default(), true)
            .expect("subset empty");
        assert!(empty_got.is_empty());
    }
}
