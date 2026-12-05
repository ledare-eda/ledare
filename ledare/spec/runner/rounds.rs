// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A runner pool's rounds (decisions/specs.md, "The runner's pool is the
//! Python pool's rounds, ..."): each round's calls on its types' programs,
//! the first round's plans (plan.rs) and each later round's advances of a
//! search's last stage; the round's plan, gathered from their responses
//! into the `Preparation` and the requests that a sign-off pool's
//! `plan_stage` writes too (signoff/measure/prepared.rs), which the merge,
//! round copy and solver actions take alike; and after the last, each call's
//! extraction from its last stage's results. Every result reaches an
//! advance or an extraction after what ngspice read back of each finger's
//! stress is held to the estimate (readback.rs), as `data_of` holds it.
//!
//! A call is named by its id, `<test>/<index>/<measure>/<sample>`, its
//! plan's invocation's; the first round's calls (`Requests`) hold each call's
//! parameters, fixture name and view, and its compile inputs (`CompileInputs`)
//! hold the PDK, full fixtures and per-call conditions, which advances,
//! extractions, decoding and the deck compiler read.

use std::borrow::Cow;
use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation};
use sha2::{Digest, Sha256};
use simulation_rust_proto::ledare::Simulation;
use spec_format::MeasurementType;

use crate::compile;
use crate::lookup::{LookupCache, StagePlans};
use crate::protocol::{self, request::Call, response::Outcome};
use crate::readback::{self, Coefficients};
use crate::results::{Results, Unread, simulation_result};

/// The error that the last round gives where a measurement isn't done or a
/// stage is planned, as the Python pools' planning gave it (preparation.py,
/// until step 8 of proposals/done/measurement_api.md).
pub const EXCEEDED: &str = "a measurement exceeded the allocated simulation stages";

/// The first round's calls and compile inputs of each type, by the type's
/// name, and each call's type, by its id.
pub struct First {
    pub calls: BTreeMap<String, protocol::Requests>,
    pub compile_inputs: BTreeMap<String, protocol::CompileInputs>,
    types: BTreeMap<String, String>,
}

/// `inputs` without the typed results of its fixtures' extracted modules
/// (`Annotated.extraction`), and without an annotation that holds nothing else,
/// which a pool's identity binds in their place: each such module's text is
/// what the module's decks are of, as the deck compiler compiles an
/// extraction's cards only where they are the cards that the grammar parses of
/// the text, of the module's ports
/// (ledare/toolbox/ngspice/compile/extracted.rs, spice_writer.rs's
/// `SpiceCache`), so that a pool's plans are the bytes that they were before
/// the extraction was typed (proposals/pdk_packages.md, step 3).
fn without_extractions(inputs: &protocol::CompileInputs) -> Cow<'_, protocol::CompileInputs> {
    let extracted = |fixture: &compile::Fixture| {
        (fixture.annotated.iter()).any(|annotated| annotated.extraction.is_set())
    };
    if !inputs.fixtures.values().any(extracted) {
        return Cow::Borrowed(inputs);
    }
    let mut found = inputs.clone();
    for fixture in found.fixtures.values_mut() {
        for annotated in &mut fixture.annotated {
            annotated.extraction = MessageField::none();
        }
        fixture.annotated.retain(|annotated| {
            *annotated
                != compile::Annotated {
                    module: annotated.module.clone(),
                    ..Default::default()
                }
        });
    }
    Cow::Owned(found)
}

impl First {
    /// The first round's calls (`calls`) and compile inputs
    /// (`compile_inputs`), by their types' names; or why they aren't a
    /// round's (mismatched type names, duplicate call ids, missing or extra
    /// compile inputs, or disagreeing fixture names).
    pub fn new(
        calls: BTreeMap<String, protocol::Requests>,
        compile_inputs: BTreeMap<String, protocol::CompileInputs>,
    ) -> Result<First, String> {
        if calls.keys().ne(compile_inputs.keys()) {
            return Err(
                "the first round's requests and compile inputs don't name the same types"
                    .to_string(),
            );
        }
        let mut types = BTreeMap::new();
        for (name, requests) in &calls {
            let inputs = &compile_inputs[name];
            let mut input_by_id: BTreeMap<&str, &protocol::CompileCall> = BTreeMap::new();
            for call in &inputs.calls {
                if input_by_id.insert(call.id.as_str(), call).is_some() {
                    return Err(format!("{name}: compile inputs name {} twice", call.id));
                }
            }
            for request in &requests.requests {
                if types.insert(request.id.clone(), name.clone()).is_some() {
                    return Err(format!("{} is called twice", request.id));
                }
                let Some(compile_call) = input_by_id.remove(request.id.as_str()) else {
                    return Err(format!("{name}: {} has no compile input", request.id));
                };
                if compile_call.fixture != request.fixture {
                    return Err(format!(
                        "{name}: {} names fixture {} in requests but {} in compile inputs",
                        request.id, request.fixture, compile_call.fixture
                    ));
                }
            }
            if let Some(extra) = input_by_id.keys().next() {
                return Err(format!(
                    "{name}: compile inputs have extra call {extra} not in requests"
                ));
            }
        }
        Ok(First {
            calls,
            compile_inputs,
            types,
        })
    }

    /// The pool's identity, which each round's plan holds, as a Python
    /// plan holds its catalog's: the hash of the first round's calls and
    /// compile inputs, each type's name and its requests' and compile inputs'
    /// bytes, in the types' order, the compile inputs' without the typed
    /// results of their fixtures' extracted modules (`without_extractions`).
    pub fn identity(&self) -> String {
        let mut hash = Sha256::new();
        for (name, requests) in &self.calls {
            let req_bytes = requests.encode_to_vec();
            let input_bytes = without_extractions(&self.compile_inputs[name]).encode_to_vec();
            hash.update(name.as_bytes());
            hash.update([0]);
            hash.update((req_bytes.len() as u64).to_le_bytes());
            hash.update(&req_bytes);
            hash.update((input_bytes.len() as u64).to_le_bytes());
            hash.update(&input_bytes);
        }
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Call `id`'s type's name and its first round's request.
    fn call(&self, id: &str) -> Result<(&str, &protocol::Request), String> {
        let name = self
            .types
            .get(id)
            .ok_or_else(|| format!("{id} is no call of the pool's first round"))?;
        let request = self.calls[name]
            .requests
            .iter()
            .find(|request| request.id == id)
            .expect("a call's type holds it");
        Ok((name, request))
    }

    /// A call of `id` on its type, of `call`, with its first round's
    /// parameters, fixture name and view, added to `into`'s calls of its type
    /// (with no circuit, PDK or condition).
    fn add(
        &self,
        into: &mut BTreeMap<String, protocol::Requests>,
        id: &str,
        call: Call,
    ) -> Result<(), String> {
        let (name, first) = self.call(id)?;
        let given = &self.calls[name];
        let requests = into.entry(name.to_string()).or_default();
        let view = given
            .views
            .get(&first.fixture)
            .ok_or_else(|| format!("{id}'s view {} isn't among its calls'", first.fixture))?;
        requests.views.insert(first.fixture.clone(), view.clone());
        requests.requests.push(protocol::Request {
            id: id.to_string(),
            parameters: first.parameters.clone(),
            fixture: first.fixture.clone(),
            call: Some(call),
            ..Default::default()
        });
        Ok(())
    }

    /// Call `id`'s type name, fixture name, fixture message and PDK, from its
    /// first round's compile inputs.
    fn fixture(&self, id: &str) -> Result<(&str, &str, &compile::Fixture, Option<&Pdk>), String> {
        let (name, request) = self.call(id)?;
        let inputs = &self.compile_inputs[name];
        let fixture = inputs
            .fixtures
            .get(&request.fixture)
            .ok_or_else(|| format!("{id}'s fixture {} isn't among its calls'", request.fixture))?;
        Ok((name, &request.fixture, fixture, inputs.pdk.as_option()))
    }
}

/// The decoded results of `invocation`'s last stage's sessions, each held
/// first to what it read back of each finger's stress, by `cells`, as
/// `data_of` holds them, and each plot read from its Arrow file and decoded
/// using the simulation's fixture and planned probes (`plans`), on the PDK
/// with `simulation`, its simulator's configuration, by which an extracted
/// module's cards parse; or why they can't be given, in `data_of`'s words:
/// the data's, or the machine's, which no call's refusal may hold.
pub fn stage_results(
    invocation: &PreparedInvocation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
    simulation: &Simulation,
    lookups: &mut LookupCache,
) -> Result<Vec<protocol::SimulationResult>, Unread> {
    let (type_name, fixture_name, fixture, pdk) =
        first.fixture(&invocation.id).map_err(Unread::Data)?;
    let sim_probes = plans
        .probes_for(&invocation.id, invocation.stages, invocation.sessions.len())
        .map_err(Unread::Data)?;
    let mut found = Vec::with_capacity(invocation.sessions.len());
    for (session, probes) in invocation.sessions.iter().zip(sim_probes) {
        let result = results.result(&session.digest, session.mismatch_models)?;
        if !session.read_back.is_empty() {
            let scales: Vec<f64> = invocation
                .stressed
                .iter()
                .filter(|stressed| {
                    stressed.digest == session.digest
                        && stressed.mismatch_models == session.mismatch_models
                })
                .flat_map(|stressed| &stressed.modules)
                .flat_map(|module| module.scales.iter().copied())
                .collect();
            let checked = readback::checked(
                &result.texts(),
                &session.read_back,
                &[session.seed],
                session.mismatch_models,
                &scales,
                cells,
                Some(session.mosfets),
                Some(session.fingers),
            )
            .map_err(Unread::Data)?;
            let label = format!("{}: session {}", invocation.id, session.digest);
            if let Some(why) = readback::problems(&checked, &label) {
                return Err(Unread::Data(why));
            }
        }
        let lookup = lookups
            .lookup(
                type_name,
                fixture_name,
                fixture,
                pdk.map(|pdk| (pdk, simulation)),
                probes,
            )
            .map_err(Unread::Data)?;
        found.push(simulation_result(session, &result, &lookup)?);
    }
    Ok(found)
}

/// The round after `previous`'s calls: of each of its invocations that
/// isn't complete, a search's, an advance of its last stage, from its state
/// and its last stage's decoded results, by each type's name; none of a type
/// that has none. Fails where a result can't be read, doesn't decode, or
/// doesn't read back what its netlist states, as a Python pool's planning
/// fails.
pub fn advances(
    previous: &Preparation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
    simulation: &Simulation,
) -> Result<BTreeMap<String, protocol::Requests>, String> {
    let mut calls = BTreeMap::new();
    let mut lookups = LookupCache::new();
    for invocation in previous.invocations.iter().filter(|i| !i.complete) {
        let advance = protocol::Advance {
            state: invocation.state.clone(),
            results: stage_results(
                invocation,
                first,
                plans,
                results,
                cells,
                simulation,
                &mut lookups,
            )
            .map_err(|why| why.to_string())?,
            stage: invocation.stages,
            ..Default::default()
        };
        first.add(&mut calls, &invocation.id, Call::Advance(Box::new(advance)))?;
    }
    Ok(calls)
}

/// A round's plan and the requests that it writes, by their digests, each
/// its deterministic bytes.
#[derive(Debug)]
pub struct Round {
    pub plan: Preparation,
    pub requests: BTreeMap<String, Vec<u8>>,
}

/// The round's plan after `previous`, the merged plan of the round before,
/// or None for the first, from its calls' responses, `responses` by their
/// ids, of `types`, as `plan_stage` writes it: each call's invocation, the
/// first round's each plan's, a search's not complete, its stage 1; a
/// later round's each complete invocation as it was, and each other's
/// advance, done with its state, or its next stage, held to its type's
/// `max_stages`; each new simulation's session and stress, and its request
/// where no earlier round simulated it; the invocations by their ids, the
/// identity of `first`, and the earlier rounds' requests and sessions of
/// several, carried on. With `last`, the pool's last round, it refuses a
/// measurement that isn't done and a request planned. Fails with every
/// call's error, as a Python pool's planning fails.
pub fn gathered(
    previous: Option<&Preparation>,
    first: &First,
    types: &[MeasurementType],
    responses: &BTreeMap<String, protocol::Response>,
    last: bool,
) -> Result<Round, Vec<String>> {
    let mut errors = Vec::new();
    let mut plan = Preparation {
        identity: first.identity(),
        ..Default::default()
    };
    let mut seen: [Vec<String>; 2] = Default::default();
    if let Some(previous) = previous {
        if previous.identity != plan.identity {
            return Err(vec![
                "the previous plan is another pool's, of other calls".to_string(),
            ]);
        }
        let sorted = |digests: &[String]| {
            let mut found = digests.to_vec();
            found.sort();
            found.dedup();
            found
        };
        seen = [
            sorted(&previous.seen_requests),
            sorted(&previous.seen_mismatch_requests),
        ];
        plan.combined = previous.combined.clone();
    }
    plan.seen_requests = seen[0].clone();
    plan.seen_mismatch_requests = seen[1].clone();
    let max_stages = |id: &str| -> Result<(bool, u32), String> {
        let (name, _) = first.call(id)?;
        let found = types
            .iter()
            .find(|found| found.name == name)
            .ok_or_else(|| format!("{id} is of {name}, which the pool's types don't hold"))?;
        Ok((found.search, found.max_stages))
    };
    // Each invocation, and its stage's simulations where the round plans
    // one.
    let mut invocations: Vec<(PreparedInvocation, Option<Vec<protocol::PlannedSimulation>>)> =
        Vec::new();
    let answered = |id: &str| -> Result<&protocol::Response, String> {
        responses
            .get(id)
            .ok_or_else(|| format!("{id} has no response"))
    };
    match previous {
        None => {
            for id in first.types.keys() {
                let outcome = match answered(id).and_then(|r| planned(id, r)) {
                    Ok(found) => found,
                    Err(why) => {
                        errors.push(why);
                        continue;
                    }
                };
                let (search, _) = match max_stages(id) {
                    Ok(found) => found,
                    Err(why) => {
                        errors.push(why);
                        continue;
                    }
                };
                let state = outcome
                    .state
                    .as_option()
                    .filter(|s| !s.type_name.is_empty());
                if search != state.is_some() {
                    errors.push(format!(
                        "{id}: {} planned {}",
                        first.call(id).map(|(name, _)| name).unwrap_or("its type"),
                        if search {
                            "no state, which a search's first stage gives"
                        } else {
                            "a state, which only a search's stage gives"
                        }
                    ));
                    continue;
                }
                let invocation = PreparedInvocation {
                    id: id.clone(),
                    state: MessageField::from(state.cloned()),
                    complete: !search,
                    stages: 1,
                    ..Default::default()
                };
                invocations.push((invocation, Some(outcome.simulations.clone())));
            }
        }
        Some(previous) => {
            for invocation in &previous.invocations {
                let mut invocation = invocation.clone();
                if invocation.complete {
                    invocations.push((invocation, None));
                    continue;
                }
                let id = invocation.id.clone();
                let response = match answered(&id) {
                    Ok(found) => found,
                    Err(why) => {
                        errors.push(why);
                        continue;
                    }
                };
                match &response.outcome {
                    Some(Outcome::Done(state)) => {
                        invocation.state = MessageField::some((**state).clone());
                        invocation.complete = true;
                        invocations.push((invocation, None));
                    }
                    Some(Outcome::Planned(next)) => {
                        let most = match max_stages(&id) {
                            Ok((_, most)) => most,
                            Err(why) => {
                                errors.push(why);
                                continue;
                            }
                        };
                        // The runner's own hold, apart from the program's
                        // and the pool's capacity: a search plans at most
                        // its type's stages.
                        if invocation.stages >= most {
                            errors.push(format!("{id} exceeded its {most} stage budget"));
                            continue;
                        }
                        invocation.stages += 1;
                        invocation.state = next.state.clone();
                        invocation.sessions.clear();
                        invocations.push((invocation, Some(next.simulations.clone())));
                    }
                    Some(Outcome::Error(why)) => errors.push(format!("{id}: {why}")),
                    _ => errors.push(format!("{id}'s advance gave no next stage or end")),
                }
            }
        }
    }
    let mut requests = BTreeMap::new();
    for (invocation, simulations) in &mut invocations {
        let Some(simulations) = simulations else {
            continue;
        };
        if simulations.is_empty() {
            errors.push(format!(
                "{}: a measurement step must request simulations",
                invocation.id
            ));
            continue;
        }
        for simulation in simulations.iter() {
            let (Some(request), Some(session)) = (
                simulation.request.as_option(),
                simulation.session.as_option(),
            ) else {
                errors.push(format!(
                    "{}: a simulation without its request or its session",
                    invocation.id
                ));
                continue;
            };
            let bytes = request.encode_to_vec();
            let digest: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if digest != session.digest {
                errors.push(format!(
                    "{}: its request's digest is {digest}, and its session names {}",
                    invocation.id, session.digest
                ));
                continue;
            }
            if !seen[usize::from(session.mismatch_models)].contains(&digest) {
                requests.insert(digest, bytes);
            }
            invocation.sessions.push(session.clone());
            if let Some(stressed) = simulation.stressed.as_option() {
                invocation.stressed.push(stressed.clone());
            }
        }
    }
    plan.invocations = invocations.into_iter().map(|(found, _)| found).collect();
    plan.invocations.sort_by(|a, b| a.id.cmp(&b.id));
    if last && (plan.invocations.iter().any(|i| !i.complete) || !requests.is_empty()) {
        errors.push(EXCEEDED.to_string());
    }
    if errors.is_empty() {
        Ok(Round { plan, requests })
    } else {
        Err(errors)
    }
}

/// What a first round's call `id` planned, `response`'s.
fn planned<'r>(
    id: &str,
    response: &'r protocol::Response,
) -> Result<&'r protocol::Planned, String> {
    match &response.outcome {
        Some(Outcome::Planned(found)) => Ok(found),
        Some(Outcome::Error(why)) => Err(format!("{id}: {why}")),
        _ => Err(format!("{id}'s plan planned nothing")),
    }
}

/// Each call's extraction from `plan`, the pool's last merged plan, every
/// invocation complete: its calls, by each type's name, an extraction of
/// its last stage's results, a search's with its end's state; and the
/// calls refused, each with why, as `Responses`, of a result that the data
/// doesn't give or that doesn't read back what its netlist states, which
/// the report records as the test's error. Fails where the filesystem fails
/// to give a result (`Unread::Io`), so that Bazel caches no refusal of the
/// machine's.
pub fn extractions(
    plan: &Preparation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
    simulation: &Simulation,
) -> Result<(BTreeMap<String, protocol::Requests>, protocol::Responses), String> {
    let mut calls = BTreeMap::new();
    let mut refused = protocol::Responses::default();
    let mut lookups = LookupCache::new();
    for invocation in &plan.invocations {
        if !invocation.complete {
            return Err(format!("{}: {EXCEEDED}", invocation.id));
        }
        match stage_results(
            invocation,
            first,
            plans,
            results,
            cells,
            simulation,
            &mut lookups,
        ) {
            Ok(found) => {
                let state = MessageField::from(
                    invocation
                        .state
                        .as_option()
                        .filter(|state| !state.type_name.is_empty())
                        .cloned(),
                );
                let extract = protocol::Extract {
                    state,
                    results: found,
                    ..Default::default()
                };
                first.add(&mut calls, &invocation.id, Call::Extract(Box::new(extract)))?;
            }
            Err(Unread::Data(why)) => refused.responses.push(protocol::Response {
                id: invocation.id.clone(),
                outcome: Some(Outcome::Error(why)),
                ..Default::default()
            }),
            Err(Unread::Io(why)) => return Err(format!("{}: {why}", invocation.id)),
        }
    }
    Ok((calls, refused))
}

/// Every call's extraction, from its type's responses and the calls
/// refused, `answered`, by its id; or why they aren't one a call, a call
/// answered twice or a response of no result or error.
pub fn collected(answered: Vec<protocol::Responses>) -> Result<protocol::Responses, String> {
    let mut found: BTreeMap<String, protocol::Response> = BTreeMap::new();
    for responses in answered {
        for response in responses.responses {
            if !matches!(
                response.outcome,
                Some(Outcome::Result(_)) | Some(Outcome::Error(_))
            ) {
                return Err(format!("{}'s extraction gave no result", response.id));
            }
            let id = response.id.clone();
            if found.insert(id.clone(), response).is_some() {
                return Err(format!("{id} is extracted twice"));
            }
        }
    }
    Ok(protocol::Responses {
        responses: found.into_values().collect(),
        ..Default::default()
    })
}
