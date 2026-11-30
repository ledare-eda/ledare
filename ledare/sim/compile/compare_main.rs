// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Streaming binary-protobuf worker invoked by `compare.py` for
//! `<name>_compile_comparison` targets (proposals/measurement_api.md, Step 4b+).
//!
//! Reads length-prefixed `ledare.sim.compile_compare.Request` messages (u32
//! little-endian length followed by protobuf bytes) from stdin and writes
//! matching length-prefixed `Response` messages to stdout until EOF or a zero
//! length frame.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};

use buffa::Message;
use compare_rust_proto::ledare::sim::compile_compare::{
    CardWords, CircuitDraw, CircuitRequest, CircuitResponse, GradientShiftRequest,
    GradientShiftResponse, GradientShifted, MismatchDealerRequest, MismatchDealerResponse,
    MismatchDealt, MismatchEvalRequest, MismatchEvalResponse, ModuleLinesRequest,
    ModuleLinesResponse, ReadbackRequest, ReadbackResponse, ReadbackWritten, Request, Response,
    StressModuleRequest, StressModuleResponse, StressedRecord, SubcircuitsRequest,
    SubcircuitsResponse, request, response,
};
use compile_rust_proto::ledare::sim as compile;
use sim_compile::gradient::{self, Gradient, Place};
use sim_compile::mismatch::{self, Dealer, Draw, Estimated, Unit};
use sim_compile::netlister::{self, CircuitContext};
use sim_compile::readback;
use sim_compile::spice_writer::{self, ModuleLinesContext, SpiceCache};
use sim_compile::stress;

fn handle_gradient(req: &GradientShiftRequest) -> GradientShiftResponse {
    let grad = match Gradient::from_proto(&req.gradient) {
        Ok(g) => g,
        Err(err) => {
            return GradientShiftResponse {
                error: err,
                ..Default::default()
            };
        }
    };
    let mut results = Vec::with_capacity(req.fingers.len());
    for finger in &req.fingers {
        let place = match Place::from_proto(&finger.place) {
            Ok(p) => p,
            Err(err) => {
                return GradientShiftResponse {
                    error: err,
                    ..Default::default()
                };
            }
        };
        if finger.nodes.len() != 4 {
            return GradientShiftResponse {
                error: format!("expected 4 nodes, got {}", finger.nodes.len()),
                ..Default::default()
            };
        }
        let nodes = [
            finger.nodes[0].as_str(),
            finger.nodes[1].as_str(),
            finger.nodes[2].as_str(),
            finger.nodes[3].as_str(),
        ];
        let shift = grad.shift(&place);
        let shifted = gradient::shifted(
            &grad,
            &place,
            &finger.instance,
            nodes,
            finger.gate.as_deref(),
            finger.source.as_deref(),
        );
        results.push(GradientShifted {
            shift,
            nodes: shifted.nodes.into_iter().collect(),
            scale: shifted.scale,
            lines: shifted.lines,
            ..Default::default()
        });
    }
    GradientShiftResponse {
        describe: grad.describe(),
        results,
        ..Default::default()
    }
}

fn handle_stress(req: &StressModuleRequest) -> StressModuleResponse {
    let pdk = req.pdk.as_option();
    let vocab = match external_spice::vocabulary(pdk) {
        Ok(v) => v,
        Err(err) => {
            return StressModuleResponse {
                parse_error: err,
                ..Default::default()
            };
        }
    };
    let spice = match external_spice::parse(&req.module, &req.spice, &vocab, false) {
        Ok(s) => s,
        Err(err) => {
            return StressModuleResponse {
                parse_error: err.to_string(),
                ..Default::default()
            };
        }
    };

    let mut resp = StressModuleResponse::default();

    match stress::count_mosfets(&spice, pdk) {
        Ok(counted) => {
            resp.mosfet_instances = counted.instances as u64;
            resp.mosfet_fingers = counted.fingers as u64;
        }
        Err(err) => {
            resp.count_error = err;
        }
    }

    let mut cards: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
    let mut written = Vec::new();
    match stress::apply_stress(
        &req.module,
        &spice,
        &mut cards,
        pdk,
        req.scale,
        Some(&mut written),
    ) {
        Ok(()) => {
            resp.cards = cards
                .into_iter()
                .map(|words| CardWords {
                    words,
                    ..Default::default()
                })
                .collect();
            resp.stressed = written
                .into_iter()
                .map(|record| StressedRecord {
                    module: record.module,
                    instances: record.instances as u64,
                    scaled: record.scaled as u64,
                    scales: record.scales,
                    ..Default::default()
                })
                .collect();
        }
        Err(err) => {
            resp.stress_error = err;
        }
    }

    let finger_cells: HashSet<String> = req.finger_cells.iter().cloned().collect();
    match stress::fingers(&spice, &finger_cells) {
        Ok(count) => {
            resp.checked_fingers = count as u64;
        }
        Err(err) => {
            resp.fingers_error = err;
        }
    }

    resp
}

fn handle_readback(req: &ReadbackRequest) -> ReadbackResponse {
    let source = match readback::named(&req.source) {
        Ok(s) => s,
        Err(err) => {
            return ReadbackResponse {
                error: err,
                ..Default::default()
            };
        }
    };
    let tags = readback::tags(req.seed, req.negated);
    let written = tags
        .iter()
        .map(|tag| {
            let w = source.written(tag, &req.directory);
            ReadbackWritten {
                tag: tag.clone(),
                commands: w.commands,
                outputs: w.outputs,
                ..Default::default()
            }
        })
        .collect();
    ReadbackResponse {
        tags,
        written,
        ..Default::default()
    }
}

fn handle_mismatch_dealer(req: &MismatchDealerRequest) -> MismatchDealerResponse {
    let empty_units_error = Dealer::default()
        .deal(Vec::new(), None)
        .err()
        .unwrap_or_default();
    let mut dealer = Dealer::default();
    let mut dealt = Vec::with_capacity(req.calls.len());
    for call in &req.calls {
        match dealer.deal(call.units.clone(), call.scale) {
            Ok(expression) => {
                let draw = dealer.draws.last().expect("deal pushed a draw");
                dealt.push(MismatchDealt {
                    parameter: draw.parameter.clone(),
                    expression,
                    units: draw.units.clone(),
                    ..Default::default()
                });
            }
            Err(err) => {
                return MismatchDealerResponse {
                    error: err,
                    empty_units_error,
                    ..Default::default()
                };
            }
        }
    }
    for name in &req.dealer_estimates {
        dealer.estimates.insert(name.clone());
    }
    for cell in &req.dealer_added {
        dealer.added.insert(cell.clone());
    }
    let estimates = req
        .estimates
        .iter()
        .map(Estimated::from_proto)
        .map(|est| compile::Estimate {
            name: est.name,
            cell: est.cell,
            parameter: est.parameter,
            parallel: est.parallel,
            scale: est.scale,
            ..Default::default()
        })
        .collect();
    let units = req
        .units
        .iter()
        .map(Unit::from_proto)
        .map(|u| compile::Unit {
            instance: u.instance,
            device: u.device,
            index: u.index,
            cell: u.cell,
            ..Default::default()
        })
        .collect();
    MismatchDealerResponse {
        empty_units_error,
        dealt,
        estimates,
        units,
        dealer_estimates: dealer.estimates.into_iter().collect(),
        dealer_added: dealer.added.into_iter().collect(),
        ..Default::default()
    }
}

fn handle_mismatch_eval(req: &MismatchEvalRequest) -> MismatchEvalResponse {
    let uniforms = req
        .unit_identities
        .iter()
        .map(|id| mismatch::uniform(req.seed, id))
        .collect();
    let mut values = Vec::with_capacity(req.draws.len());
    for spec in &req.draws {
        if spec.units.is_empty() {
            return MismatchEvalResponse {
                error: "a draw needs at least one unit".to_string(),
                ..Default::default()
            };
        }
        let draw = Draw {
            parameter: String::new(),
            units: spec.units.clone(),
        };
        values.push(draw.value(req.seed));
    }
    MismatchEvalResponse {
        uniforms,
        values,
        ..Default::default()
    }
}

fn handle_subcircuits(req: &SubcircuitsRequest, cache: &mut SpiceCache) -> SubcircuitsResponse {
    let Some(pdk) = req.pdk.as_option() else {
        return SubcircuitsResponse {
            error: "subcircuits requires a PDK".to_string(),
            ..Default::default()
        };
    };
    match spice_writer::subcircuits(&req.package, pdk, Some(cache)) {
        Ok(text) => SubcircuitsResponse {
            text,
            ..Default::default()
        },
        Err(error) => SubcircuitsResponse {
            error,
            ..Default::default()
        },
    }
}

fn handle_module_lines(req: &ModuleLinesRequest, cache: &mut SpiceCache) -> ModuleLinesResponse {
    let ports: HashMap<String, Vec<String>> = req
        .ports
        .iter()
        .map(|entry| (entry.module.clone(), entry.ports.clone()))
        .collect();
    let subckts: HashMap<String, String> = req
        .subckts
        .iter()
        .map(|entry| (entry.module.clone(), entry.subckt.clone()))
        .collect();
    let fingers_vec = if req.has_fingers {
        let mut parsed = Vec::with_capacity(req.fingers.len());
        for p in &req.fingers {
            match Place::from_proto(p) {
                Ok(place) => parsed.push(place),
                Err(error) => {
                    return ModuleLinesResponse {
                        error,
                        ..Default::default()
                    };
                }
            }
        }
        Some(parsed)
    } else {
        None
    };
    let gradient_val = match req.gradient.as_option() {
        Some(g) => match Gradient::from_proto(g) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                return ModuleLinesResponse {
                    error,
                    ..Default::default()
                };
            }
        },
        None => None,
    };
    let mut stressed = Vec::new();
    let mut counted = HashMap::new();
    let mut ctx = ModuleLinesContext {
        fingers: fingers_vec.as_deref(),
        gradient: gradient_val.as_ref(),
        mismatch: None,
        path: &req.path,
        stress_scale: req.stress_scale,
        stressed: Some(&mut stressed),
        counted: Some(&mut counted),
        cache: Some(cache),
    };
    match spice_writer::module_lines(
        &req.module,
        req.pdk.as_option(),
        &ports,
        &subckts,
        req.top,
        &mut ctx,
    ) {
        Ok(lines) => {
            let mut resp = ModuleLinesResponse {
                lines,
                stressed: stressed
                    .into_iter()
                    .map(|record| StressedRecord {
                        module: record.module,
                        instances: record.instances as u64,
                        scaled: record.scaled as u64,
                        scales: record.scales,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            };
            if let Some(m) = counted.get(&req.module.name) {
                resp.has_counted = true;
                resp.mosfet_instances = m.instances as u64;
                resp.mosfet_fingers = m.fingers as u64;
            }
            resp
        }
        Err(error) => ModuleLinesResponse {
            error,
            ..Default::default()
        },
    }
}

fn handle_circuit(req: &CircuitRequest, cache: &mut SpiceCache) -> CircuitResponse {
    let gradient_val = match req.gradient.as_option() {
        Some(g) => match Gradient::from_proto(g) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                return CircuitResponse {
                    error,
                    ..Default::default()
                };
            }
        },
        None => None,
    };
    let mut places: Vec<(String, Vec<Place>)> = Vec::with_capacity(req.places.len());
    for entry in &req.places {
        let mut list = Vec::with_capacity(entry.places.len());
        for p in &entry.places {
            match Place::from_proto(p) {
                Ok(parsed) => list.push(parsed),
                Err(error) => {
                    return CircuitResponse {
                        error,
                        ..Default::default()
                    };
                }
            }
        }
        places.push((entry.module.clone(), list));
    }
    let units: HashMap<String, Vec<Unit>> = req
        .units
        .iter()
        .map(|entry| {
            (
                entry.module.clone(),
                entry.units.iter().map(Unit::from_proto).collect(),
            )
        })
        .collect();
    let estimated: Vec<Estimated> = req.estimated.iter().map(Estimated::from_proto).collect();
    let stress_scales: HashMap<String, f64> = req
        .stress_scales
        .iter()
        .map(|entry| (entry.module.clone(), entry.scale))
        .collect();
    let cell_devices: HashMap<String, Vec<String>> = req
        .cell_devices
        .iter()
        .map(|entry| (entry.cell.to_lowercase(), entry.devices.clone()))
        .collect();

    let mut dealer = if req.with_dealer {
        Some(Dealer::default())
    } else {
        None
    };
    let mut stressed = Vec::new();
    let mut counted = Vec::new();
    let mut devices = if req.with_devices {
        Some(Vec::new())
    } else {
        None
    };

    let mut ctx = CircuitContext {
        gradient: gradient_val.as_ref(),
        places: if req.places.is_empty() {
            None
        } else {
            Some(&places)
        },
        dealer: dealer.as_mut(),
        units: if req.units.is_empty() {
            None
        } else {
            Some(&units)
        },
        estimated: &estimated,
        stress_scales: if req.stress_scales.is_empty() {
            None
        } else {
            Some(&stress_scales)
        },
        stressed: Some(&mut stressed),
        counted: Some(&mut counted),
        devices: devices.as_mut(),
        cell_devices: if req.cell_devices.is_empty() {
            None
        } else {
            Some(&cell_devices)
        },
        cache: Some(cache),
    };

    match netlister::circuit(&req.package, req.pdk.as_option(), &mut ctx) {
        Ok(text) => {
            let mut resp = CircuitResponse {
                text,
                stressed: stressed
                    .into_iter()
                    .map(|record| StressedRecord {
                        module: record.module,
                        instances: record.instances as u64,
                        scaled: record.scaled as u64,
                        scales: record.scales,
                        ..Default::default()
                    })
                    .collect(),
                devices: devices.unwrap_or_default(),
                ..Default::default()
            };
            if let Some(d) = dealer {
                resp.draws = d
                    .draws
                    .into_iter()
                    .map(|draw| CircuitDraw {
                        parameter: draw.parameter,
                        units: draw.units,
                        ..Default::default()
                    })
                    .collect();
                resp.dealer_estimates = d.estimates.into_iter().collect();
                resp.dealer_added = d.added.into_iter().collect();
            }
            if let Some(m) = counted.first() {
                resp.has_counted = true;
                resp.mosfet_instances = m.instances as u64;
                resp.mosfet_fingers = m.fingers as u64;
            }
            resp
        }
        Err(error) => CircuitResponse {
            error,
            ..Default::default()
        },
    }
}

fn run() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut spice_cache = SpiceCache::new();

    loop {
        let mut len_buf = [0u8; 4];
        match reader.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(err) => return Err(format!("read frame length: {err}")),
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 {
            break;
        }
        let mut payload = vec![0u8; len];
        reader
            .read_exact(&mut payload)
            .map_err(|err| format!("read frame payload ({len} bytes): {err}"))?;
        let req = Request::decode_from_slice(&payload)
            .map_err(|err| format!("decode compare request: {err}"))?;
        let resp = match req.kind {
            Some(request::Kind::GradientShift(r)) => Response {
                kind: Some(response::Kind::GradientShift(Box::new(handle_gradient(&r)))),
                ..Default::default()
            },
            Some(request::Kind::StressModule(r)) => Response {
                kind: Some(response::Kind::StressModule(Box::new(handle_stress(&r)))),
                ..Default::default()
            },
            Some(request::Kind::Readback(r)) => Response {
                kind: Some(response::Kind::Readback(Box::new(handle_readback(&r)))),
                ..Default::default()
            },
            Some(request::Kind::MismatchDealer(r)) => Response {
                kind: Some(response::Kind::MismatchDealer(Box::new(
                    handle_mismatch_dealer(&r),
                ))),
                ..Default::default()
            },
            Some(request::Kind::MismatchEval(r)) => Response {
                kind: Some(response::Kind::MismatchEval(Box::new(
                    handle_mismatch_eval(&r),
                ))),
                ..Default::default()
            },
            Some(request::Kind::Subcircuits(r)) => Response {
                kind: Some(response::Kind::Subcircuits(Box::new(handle_subcircuits(
                    &r,
                    &mut spice_cache,
                )))),
                ..Default::default()
            },
            Some(request::Kind::ModuleLines(r)) => Response {
                kind: Some(response::Kind::ModuleLines(Box::new(handle_module_lines(
                    &r,
                    &mut spice_cache,
                )))),
                ..Default::default()
            },
            Some(request::Kind::Circuit(r)) => Response {
                kind: Some(response::Kind::Circuit(Box::new(handle_circuit(
                    &r,
                    &mut spice_cache,
                )))),
                ..Default::default()
            },
            None => return Err("compare request has no kind".to_string()),
        };
        let encoded = resp.encode_to_vec();
        let out_len = u32::try_from(encoded.len())
            .map_err(|_| format!("response too large: {} bytes", encoded.len()))?;
        writer
            .write_all(&out_len.to_le_bytes())
            .map_err(|err| format!("write response length: {err}"))?;
        writer
            .write_all(&encoded)
            .map_err(|err| format!("write response payload: {err}"))?;
        writer
            .flush()
            .map_err(|err| format!("flush response: {err}"))?;
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("compare_main: {err}");
        std::process::exit(1);
    }
}
