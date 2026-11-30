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
use std::fmt::Write as _;
use std::io::{self, Read, Write};

use buffa::{Message, MessageField};
use compare_rust_proto::ledare::sim::compile_compare::{
    AdaptAc, AdaptAnalysis, AdaptConditionRequest, AdaptConditionResponse, AdaptDc,
    AdaptDrivenRequest, AdaptDrivenResponse, AdaptFixtureRequest, AdaptFixtureResponse,
    AdaptGradient, AdaptNoise, AdaptParam, AdaptRequest, AdaptResponse, AdaptSimulationRequest,
    AdaptSimulationResponse, AdaptSwept, AdaptTran, CardWords, CircuitDraw, CircuitRequest,
    CircuitResponse, CompileSimulationRequest, CompileSimulationResponse, GradientShiftRequest,
    GradientShiftResponse, GradientShifted, MismatchDealerRequest, MismatchDealerResponse,
    MismatchDealt, MismatchEvalRequest, MismatchEvalResponse, ModuleLinesRequest,
    ModuleLinesResponse, ModulePlaces, ModuleSchematic, ModuleStressScale, ModuleUnits,
    ReadbackRequest, ReadbackResponse, ReadbackWritten, RegisterContextRequest,
    RegisterContextResponse, Request, Response, StressModuleRequest, StressModuleResponse,
    StressedRecord, SubcircuitsRequest, SubcircuitsResponse, adapt_analysis, adapt_request,
    adapt_response, request, response,
};
use compile_rust_proto::ledare::sim as compile;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use sha2::{Digest as _, Sha256};
use sim_compile::adapt::{self, Analysis, Drive, ExtractedFixture};
use sim_compile::deck;
use sim_compile::gradient::{self, Gradient, Parameter, Place};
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

fn estimate_to_proto(est: &Estimated) -> compile::Estimate {
    compile::Estimate {
        name: est.name.clone(),
        cell: est.cell.clone(),
        parameter: est.parameter.clone(),
        parallel: est.parallel.clone(),
        scale: est.scale,
        ..Default::default()
    }
}

fn place_to_proto(p: &Place) -> compile::Place {
    compile::Place {
        device: p.device.clone(),
        polarity: p.polarity.as_str().to_string(),
        x: MessageField::some(Quantity {
            value: Some(p.x),
            unit: Some("nm".to_string()),
            ..Default::default()
        }),
        y: MessageField::some(Quantity {
            value: Some(p.y),
            unit: Some("nm".to_string()),
            ..Default::default()
        }),
        instance: p.instance.clone(),
        ..Default::default()
    }
}

fn unit_to_proto(u: &Unit) -> compile::Unit {
    compile::Unit {
        instance: u.instance.clone(),
        device: u.device.clone(),
        index: u.index,
        cell: u.cell.clone(),
        ..Default::default()
    }
}

fn extracted_fixture_parts(
    extracted: ExtractedFixture,
) -> (
    circuit_rust_proto::ledare::Package,
    Vec<ModulePlaces>,
    Vec<ModuleUnits>,
    Vec<ModuleStressScale>,
    Vec<ModuleSchematic>,
) {
    let places = extracted
        .places
        .iter()
        .map(|(module, list)| ModulePlaces {
            module: module.clone(),
            places: list.iter().map(place_to_proto).collect(),
            ..Default::default()
        })
        .collect();

    let mut unit_entries: Vec<(String, Vec<Unit>)> = extracted.units.into_iter().collect();
    unit_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let units = unit_entries
        .into_iter()
        .map(|(module, list)| ModuleUnits {
            module,
            units: list.iter().map(unit_to_proto).collect(),
            ..Default::default()
        })
        .collect();

    let mut scale_entries: Vec<(String, f64)> = extracted.stress_scales.into_iter().collect();
    scale_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let stress_scales = scale_entries
        .into_iter()
        .map(|(module, scale)| ModuleStressScale {
            module,
            scale,
            ..Default::default()
        })
        .collect();

    let mut schem_entries: Vec<(String, circuit_rust_proto::ledare::Package)> =
        extracted.schematics.into_iter().collect();
    schem_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let schematics = schem_entries
        .into_iter()
        .map(|(module, package)| ModuleSchematic {
            module,
            package: MessageField::some(package),
            ..Default::default()
        })
        .collect();

    (
        extracted.testbench,
        places,
        units,
        stress_scales,
        schematics,
    )
}

fn handle_adapt_condition(req: &AdaptConditionRequest) -> AdaptConditionResponse {
    let cond = match adapt::condition_of(&req.condition) {
        Ok(c) => c,
        Err(error) => {
            return AdaptConditionResponse {
                error,
                ..Default::default()
            };
        }
    };
    let gradient = cond.gradient.map(|g| AdaptGradient {
        parameter: match g.parameter {
            Parameter::Threshold => "threshold".to_string(),
            Parameter::CurrentFactor => "current_factor".to_string(),
        },
        polarity: g.polarity.as_str().to_string(),
        dx: g.dx,
        dy: g.dy,
        size: g.size,
        ..Default::default()
    });
    let mut resp = AdaptConditionResponse {
        corner: cond.corner.clone(),
        passive_corner: cond.passive_corner.clone(),
        temperature_c: cond.temperature_c,
        supply_scale: cond.supply_scale,
        supply_class: cond.supply_class.clone(),
        sample: cond.sample,
        mismatch: cond.mismatch,
        process: cond.process,
        values: cond
            .values
            .iter()
            .map(|(name, value, unit)| AdaptSwept {
                name: name.clone(),
                value: *value,
                unit: unit.clone(),
                ..Default::default()
            })
            .collect(),
        gradient: MessageField::from(gradient),
        estimated: cond.estimated.iter().map(estimate_to_proto).collect(),
        ..Default::default()
    };
    if let Some(pdk) = req.pdk.as_option() {
        let (sess_idx, sess_pos) = match cond.monte_carlo_session(pdk) {
            Ok(pair) => pair,
            Err(error) => {
                return AdaptConditionResponse {
                    error,
                    ..Default::default()
                };
            }
        };
        let sim = match cond.simulator_config(pdk) {
            Ok(s) => s,
            Err(error) => {
                return AdaptConditionResponse {
                    error,
                    ..Default::default()
                };
            }
        };
        let seeds = match sim.seeds() {
            Ok(s) => s,
            Err(error) => {
                return AdaptConditionResponse {
                    error,
                    ..Default::default()
                };
            }
        };
        resp.has_simulator = true;
        resp.sim_corner = sim.corner;
        resp.sim_passive_corner = sim.passive_corner;
        resp.sim_temperature_c = sim.temperature_c;
        resp.sim_gradient = MessageField::from(sim.gradient.map(|g| AdaptGradient {
            parameter: match g.parameter {
                Parameter::Threshold => "threshold".to_string(),
                Parameter::CurrentFactor => "current_factor".to_string(),
            },
            polarity: g.polarity.as_str().to_string(),
            dx: g.dx,
            dy: g.dy,
            size: g.size,
            ..Default::default()
        }));
        resp.sim_params = sim
            .params
            .into_iter()
            .map(|(name, value)| AdaptParam {
                name,
                value,
                ..Default::default()
            })
            .collect();
        resp.sim_seed = sim.seed;
        resp.sim_session_seeds = sim.session_seeds;
        resp.sim_seeds = seeds;
        resp.sim_mismatch = sim.mismatch;
        resp.sim_mismatch_models = sim.mismatch_models;
        resp.sim_estimated = sim.estimated.iter().map(estimate_to_proto).collect();
        resp.mc_session_index = sess_idx;
        resp.mc_session_position = sess_pos;
    }
    resp
}

fn handle_adapt_fixture(req: &AdaptFixtureRequest) -> AdaptFixtureResponse {
    match adapt::extract_fixture(&req.fixture) {
        Ok(extracted) => {
            let (testbench, places, units, stress_scales, schematics) =
                extracted_fixture_parts(extracted);
            AdaptFixtureResponse {
                testbench: MessageField::some(testbench),
                places,
                units,
                stress_scales,
                schematics,
                ..Default::default()
            }
        }
        Err(error) => AdaptFixtureResponse {
            error,
            ..Default::default()
        },
    }
}

fn handle_adapt_simulation(req: &AdaptSimulationRequest) -> AdaptSimulationResponse {
    let sim = match adapt::simulation_of(&req.simulation) {
        Ok(s) => s,
        Err(error) => {
            return AdaptSimulationResponse {
                error,
                ..Default::default()
            };
        }
    };
    let analyses = sim
        .analyses
        .into_iter()
        .map(|analysis| {
            let kind = match analysis {
                Analysis::Op => adapt_analysis::Kind::Op(Box::default()),
                Analysis::Dc {
                    source,
                    start,
                    stop,
                    step,
                } => adapt_analysis::Kind::Dc(Box::new(AdaptDc {
                    source,
                    start,
                    stop,
                    step,
                    ..Default::default()
                })),
                Analysis::Ac {
                    start_hz,
                    stop_hz,
                    points_per_decade,
                } => adapt_analysis::Kind::Ac(Box::new(AdaptAc {
                    start_hz,
                    stop_hz,
                    points_per_decade,
                    ..Default::default()
                })),
                Analysis::Tran {
                    step_s,
                    stop_s,
                    max_step_s,
                    method,
                } => adapt_analysis::Kind::Tran(Box::new(AdaptTran {
                    step_s,
                    stop_s,
                    max_step_s,
                    method: method.as_str().to_string(),
                    ..Default::default()
                })),
                Analysis::Noise {
                    output,
                    source,
                    start_hz,
                    stop_hz,
                    points_per_decade,
                } => adapt_analysis::Kind::Noise(Box::new(AdaptNoise {
                    output,
                    source,
                    start_hz,
                    stop_hz,
                    points_per_decade,
                    ..Default::default()
                })),
            };
            AdaptAnalysis {
                kind: Some(kind),
                ..Default::default()
            }
        })
        .collect();
    let drives = sim
        .drives
        .into_iter()
        .map(|d| compile::Drive {
            source: d.source,
            value: MessageField::some(d.value),
            ..Default::default()
        })
        .collect();
    AdaptSimulationResponse {
        analyses,
        probes: sim.probes,
        drives,
        ..Default::default()
    }
}

fn handle_adapt_driven(req: &AdaptDrivenRequest) -> AdaptDrivenResponse {
    let extracted = match adapt::extract_fixture(&req.fixture) {
        Ok(f) => f,
        Err(error) => {
            return AdaptDrivenResponse {
                error,
                ..Default::default()
            };
        }
    };
    let drives: Vec<Drive> = req
        .drives
        .iter()
        .map(|d| Drive {
            source: d.source.clone(),
            value: d.value.as_option().cloned().unwrap_or_default(),
        })
        .collect();
    match adapt::driven(&extracted, &drives) {
        Ok(updated) => {
            let (testbench, places, units, stress_scales, schematics) =
                extracted_fixture_parts(updated);
            AdaptDrivenResponse {
                testbench: MessageField::some(testbench),
                places,
                units,
                stress_scales,
                schematics,
                ..Default::default()
            }
        }
        Err(error) => AdaptDrivenResponse {
            error,
            ..Default::default()
        },
    }
}

fn handle_adapt(req: &AdaptRequest) -> Result<AdaptResponse, String> {
    let kind = match &req.kind {
        Some(adapt_request::Kind::Condition(r)) => {
            adapt_response::Kind::Condition(Box::new(handle_adapt_condition(r)))
        }
        Some(adapt_request::Kind::Fixture(r)) => {
            adapt_response::Kind::Fixture(Box::new(handle_adapt_fixture(r)))
        }
        Some(adapt_request::Kind::Simulation(r)) => {
            adapt_response::Kind::Simulation(Box::new(handle_adapt_simulation(r)))
        }
        Some(adapt_request::Kind::Driven(r)) => {
            adapt_response::Kind::Driven(Box::new(handle_adapt_driven(r)))
        }
        None => return Err("adapt request has no kind".to_string()),
    };
    Ok(AdaptResponse {
        kind: Some(kind),
        ..Default::default()
    })
}

#[derive(Default)]
struct ContextCache {
    pdks: HashMap<Vec<u8>, Pdk>,
    fixtures: HashMap<Vec<u8>, ExtractedFixture>,
    cell_devices: HashMap<Vec<u8>, HashMap<String, Vec<String>>>,
}

fn handle_register_context(
    req: &RegisterContextRequest,
    cache: &mut ContextCache,
) -> RegisterContextResponse {
    if !req.pdk_key.is_empty() {
        let Some(pdk) = req.pdk.as_option() else {
            return RegisterContextResponse {
                error: "register_context: pdk_key given without pdk".to_string(),
                ..Default::default()
            };
        };
        cache.pdks.insert(req.pdk_key.clone(), pdk.clone());
    }
    if !req.fixture_key.is_empty() {
        let Some(fixture) = req.fixture.as_option() else {
            return RegisterContextResponse {
                error: "register_context: fixture_key given without fixture".to_string(),
                ..Default::default()
            };
        };
        match adapt::extract_fixture(fixture) {
            Ok(extracted) => {
                cache.fixtures.insert(req.fixture_key.clone(), extracted);
            }
            Err(error) => {
                return RegisterContextResponse {
                    error,
                    ..Default::default()
                };
            }
        }
    }
    if !req.cell_devices_key.is_empty() {
        let map: HashMap<String, Vec<String>> = req
            .cell_devices
            .iter()
            .map(|entry| (entry.cell.to_lowercase(), entry.devices.clone()))
            .collect();
        cache.cell_devices.insert(req.cell_devices_key.clone(), map);
    }
    RegisterContextResponse::default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in hash {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Packs `compiled` into a `CompileSimulationResponse`, deciding the
/// `request_matched` fast path by hashing the **final** encoded
/// `compiled.request` bytes directly (apart from `compiled.digest`, which is
/// itself under test) and verifying `compiled.digest` matches that hash. Any
/// stale/wrong digest or mutated request forces `request_matched = false` and
/// returns the full `SessionRequest` so Python sees the real bytes and fails.
fn build_compile_simulation_response(
    compiled: deck::Compiled,
    expected_request_sha256: &str,
) -> CompileSimulationResponse {
    let actual_request_sha256 = sha256_hex(&compiled.request.encode_to_vec());
    let request_matched = !expected_request_sha256.is_empty()
        && actual_request_sha256 == expected_request_sha256
        && compiled.digest == actual_request_sha256;
    CompileSimulationResponse {
        request: if request_matched {
            MessageField::none()
        } else {
            MessageField::some(compiled.request)
        },
        digest: compiled.digest,
        seed: compiled.seed,
        commands: compiled.commands,
        plot_prefixes: compiled.plot_prefixes,
        mismatch_models: compiled.mismatch_models,
        shared: compiled.shared as u64,
        seams: compiled.seams.into_iter().map(|s| s as u64).collect(),
        estimates: compiled.estimates,
        added: compiled.added,
        read_back: compiled.read_back,
        mosfets: compiled.mosfets as u64,
        fingers: compiled.fingers as u64,
        stressed: compiled
            .stressed
            .into_iter()
            .map(|s| StressedRecord {
                module: s.module,
                instances: s.instances as u64,
                scaled: s.scaled as u64,
                scales: s.scales,
                ..Default::default()
            })
            .collect(),
        probes: compiled.probes,
        request_matched,
        ..Default::default()
    }
}

fn handle_compile_simulation(
    req: &CompileSimulationRequest,
    ctx_cache: &ContextCache,
    spice_cache: &mut SpiceCache,
) -> CompileSimulationResponse {
    let err = |error: String| CompileSimulationResponse {
        error,
        ..Default::default()
    };

    let owned_fixture: Option<ExtractedFixture>;
    let fixture: &ExtractedFixture = if !req.fixture_key.is_empty() {
        match ctx_cache.fixtures.get(&req.fixture_key) {
            Some(found) => found,
            None => return err("compile_simulation: unknown fixture_key".to_string()),
        }
    } else {
        match adapt::extract_fixture(&req.fixture) {
            Ok(extracted) => {
                owned_fixture = Some(extracted);
                owned_fixture.as_ref().expect("just set")
            }
            Err(e) => return err(e),
        }
    };

    let pdk: &Pdk = if !req.pdk_key.is_empty() {
        match ctx_cache.pdks.get(&req.pdk_key) {
            Some(found) => found,
            None => return err("compile_simulation: unknown pdk_key".to_string()),
        }
    } else {
        match req.pdk.as_option() {
            Some(found) => found,
            None => return err("compile inputs name no PDK".to_string()),
        }
    };

    let owned_cd: Option<HashMap<String, Vec<String>>>;
    let cell_devices: Option<&HashMap<String, Vec<String>>> = if !req.cell_devices_key.is_empty() {
        match ctx_cache.cell_devices.get(&req.cell_devices_key) {
            Some(found) => Some(found),
            None => return err("compile_simulation: unknown cell_devices_key".to_string()),
        }
    } else if req.has_cell_devices {
        owned_cd = Some(
            req.cell_devices
                .iter()
                .map(|entry| (entry.cell.to_lowercase(), entry.devices.clone()))
                .collect(),
        );
        owned_cd.as_ref()
    } else {
        None
    };

    let read_back = if req.read_back.is_empty() {
        None
    } else {
        match readback::named(&req.read_back) {
            Ok(source) => Some(source),
            Err(e) => return err(e),
        }
    };

    let condition = match adapt::condition_of(&req.condition) {
        Ok(c) => c,
        Err(e) => return err(e),
    };
    let simulation = match adapt::simulation_of(&req.simulation) {
        Ok(s) => s,
        Err(e) => return err(e),
    };

    match deck::compile_simulation(
        fixture,
        &condition,
        &simulation,
        pdk,
        read_back,
        cell_devices,
        spice_cache,
    ) {
        Ok(compiled) => build_compile_simulation_response(compiled, &req.expected_request_sha256),
        Err(e) => err(e),
    }
}

fn run() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut spice_cache = SpiceCache::new();
    let mut ctx_cache = ContextCache::default();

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
            Some(request::Kind::Adapt(r)) => Response {
                kind: Some(response::Kind::Adapt(Box::new(handle_adapt(&r)?))),
                ..Default::default()
            },
            Some(request::Kind::CompileSimulation(r)) => Response {
                kind: Some(response::Kind::CompileSimulation(Box::new(
                    handle_compile_simulation(&r, &ctx_cache, &mut spice_cache),
                ))),
                ..Default::default()
            },
            Some(request::Kind::RegisterContext(r)) => Response {
                kind: Some(response::Kind::RegisterContext(Box::new(
                    handle_register_context(&r, &mut ctx_cache),
                ))),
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

#[cfg(test)]
mod tests {
    use super::*;
    use session_buffa_proto::ledare::sim::SessionRequest;

    fn sample_compiled(deck_text: &str) -> deck::Compiled {
        let req = SessionRequest {
            deck: deck_text.to_string(),
            ..Default::default()
        };
        let digest = sha256_hex(&req.encode_to_vec());
        deck::Compiled {
            request: req,
            digest,
            seed: 0,
            commands: vec!["option reltol=1e-4\nop".to_string()],
            plot_prefixes: vec!["operating point".to_string()],
            mismatch_models: false,
            shared: 0,
            seams: Vec::new(),
            estimates: Vec::new(),
            added: Vec::new(),
            read_back: String::new(),
            mosfets: 0,
            fingers: 0,
            stressed: Vec::new(),
            probes: Vec::new(),
        }
    }

    #[test]
    fn fast_path_hashes_final_request_independently_of_reported_digest() {
        let ok = sample_compiled("* tb\n.options klu\n.control\nop\n.endc\n.end\n");
        let expected_sha = ok.digest.clone();

        // 1. Clean match omits request and sets request_matched=true.
        let matched = build_compile_simulation_response(ok.clone(), &expected_sha);
        assert!(matched.request_matched);
        assert!(matched.request.as_option().is_none());
        assert_eq!(matched.digest, expected_sha);

        // 2. Reviewer P1 injection: deck mutated from `.options klu` to
        //    `.options sparse` AFTER `compiled.digest` was computed (so
        //    `compiled.digest` still equals `expected_sha`!). Must NOT set
        //    `request_matched=true`, and must return the real mutated request.
        let mut stale = ok.clone();
        stale.request.deck = stale
            .request
            .deck
            .replace(".options klu", ".options sparse");
        assert_eq!(stale.digest, expected_sha);
        let stale_resp = build_compile_simulation_response(stale, &expected_sha);
        assert!(!stale_resp.request_matched);
        let returned_req = stale_resp
            .request
            .as_option()
            .expect("mutated request must be returned");
        assert!(returned_req.deck.contains(".options sparse"));
        assert_ne!(sha256_hex(&returned_req.encode_to_vec()), stale_resp.digest);

        // 3. Unmodified request with a corrupted `compiled.digest` also fails
        //    the fast path and returns the full request so the wrong digest fails.
        let mut wrong_digest = ok;
        wrong_digest.digest = "0".repeat(64);
        let wrong_resp = build_compile_simulation_response(wrong_digest, &expected_sha);
        assert!(!wrong_resp.request_matched);
        assert!(wrong_resp.request.as_option().is_some());
        assert_eq!(wrong_resp.digest, "0".repeat(64));
    }
}
