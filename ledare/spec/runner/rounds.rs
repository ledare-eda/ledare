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

use std::collections::BTreeMap;

use std::collections::HashMap;

use buffa::{Message, MessageField};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use sha2::{Digest, Sha256};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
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
    /// bytes, in the types' order.
    pub fn identity(&self) -> String {
        let mut hash = Sha256::new();
        for (name, requests) in &self.calls {
            let req_bytes = requests.encode_to_vec();
            let input_bytes = self.compile_inputs[name].encode_to_vec();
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

    /// Call `id`'s fixture and condition, and its block's choices of the
    /// simulator's estimates, from its first round's compile inputs.
    fn compiled(
        &self,
        id: &str,
    ) -> Result<
        (
            &compile::Fixture,
            &compile::Condition,
            &[simulations_rust_proto::ledare::sim::TakenEstimate],
        ),
        String,
    > {
        let (name, request) = self.call(id)?;
        let inputs = &self.compile_inputs[name];
        let fixture = inputs
            .fixtures
            .get(&request.fixture)
            .ok_or_else(|| format!("{id}'s fixture {} isn't among its calls'", request.fixture))?;
        let condition = inputs
            .calls
            .iter()
            .find(|call| call.id == id)
            .and_then(|call| call.condition.as_option())
            .ok_or_else(|| format!("{id} has no condition among its compile inputs"))?;
        Ok((fixture, condition, &inputs.estimates))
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
/// `data_of` holds them, and each plot opened of its Arrow file and decoded
/// using the simulation's fixture and planned probes (`plans`), naming the
/// plot and each series' vector's position there; or why they can't be
/// given, in `data_of`'s words: the data's, or the machine's, which no
/// call's refusal may hold.
pub fn stage_results(
    invocation: &PreparedInvocation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
    lookups: &mut LookupCache,
) -> Result<Vec<protocol::SimulationResult>, Unread> {
    let (type_name, fixture_name, fixture, _) =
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
            .lookup(type_name, fixture_name, fixture, probes)
            .map_err(Unread::Data)?;
        found.push(simulation_result(session, &result, &lookup)?);
    }
    Ok(found)
}

/// The round after `previous`'s calls: of each of its invocations that
/// isn't complete, a search's, an advance of its last stage, from its state
/// and its last stage's decoded results (`stage_results`), by
/// each type's name; none of a type that has none. Fails where a result
/// can't be read, doesn't decode, or doesn't read back what its netlist
/// states, as a Python pool's planning fails.
pub fn advances(
    previous: &Preparation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
) -> Result<BTreeMap<String, protocol::Requests>, String> {
    let mut calls = BTreeMap::new();
    let mut lookups = LookupCache::new();
    for invocation in previous.invocations.iter().filter(|i| !i.complete) {
        let advance = protocol::Advance {
            state: invocation.state.clone(),
            results: stage_results(invocation, first, plans, results, cells, &mut lookups)
                .map_err(|why| why.to_string())?,
            stage: invocation.stages,
            ..Default::default()
        };
        first.add(&mut calls, &invocation.id, Call::Advance(Box::new(advance)))?;
    }
    Ok(calls)
}

/// A round's plan and its stage's simulations, which the PDK's compile
/// program compiles.
#[derive(Debug)]
pub struct Round {
    pub plan: Preparation,
    pub simulations: StageSimulations,
}

/// The round's plan after `previous`, the plan of the round before, or None
/// for the first, of stage `stage`, from its calls' responses, `responses`
/// by their ids, the types' programs' plans, of `types`, as `plan_stage`
/// writes it: each call's invocation, the first round's each plan's, a
/// search's not complete, its stage 1; a later round's each complete
/// invocation as it was, and each other's advance, done with its state, or
/// its next stage, held to its type's `max_stages`; and the stage's
/// simulations, of each invocation that simulates the stage, in the
/// invocations' order, each with its call's fixture and condition from the
/// first round's compile inputs, its Monte Carlo samples dealing every
/// choice of the block's of the simulator's estimates (`StageSimulations`),
/// each invocation's history given the stage and its simulations' positions.
/// The invocations are sorted by their ids, and the identity of `first`
/// carried on. With `last`, the pool's last round, it refuses a measurement
/// that isn't done and a simulation planned. Fails with every call's error,
/// as a Python pool's planning fails.
pub fn gathered(
    previous: Option<&Preparation>,
    first: &First,
    types: &[MeasurementType],
    responses: &BTreeMap<String, protocol::Response>,
    last: bool,
    stage: u32,
) -> Result<Round, Vec<String>> {
    let mut errors = Vec::new();
    let mut plan = Preparation {
        identity: first.identity(),
        ..Default::default()
    };
    if let Some(previous) = previous
        && previous.identity != plan.identity
    {
        return Err(vec![
            "the previous plan is another pool's, of other calls".to_string(),
        ]);
    }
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
    let mut invocations: Vec<(PreparedInvocation, Option<Vec<compile::Simulation>>)> = Vec::new();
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
                invocations.push((invocation, Some(outcome.plans.clone())));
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
                        invocations.push((invocation, Some(next.plans.clone())));
                    }
                    Some(Outcome::Error(why)) => errors.push(format!("{id}: {why}")),
                    _ => errors.push(format!("{id}'s advance gave no next stage or end")),
                }
            }
        }
    }
    invocations.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    let mut simulations = StageSimulations::default();
    // The block's choices, one list of the pool's, which its first
    // simulating invocation gives.
    let mut chosen: Option<&[simulations_rust_proto::ledare::sim::TakenEstimate]> = None;
    // Each fixture once, by its bytes, in the order of its first simulation.
    let mut fixtures: HashMap<Vec<u8>, u32> = HashMap::new();
    for (invocation, planned) in &mut invocations {
        let Some(planned) = planned else {
            continue;
        };
        if planned.is_empty() {
            errors.push(format!(
                "{}: a measurement step must request simulations",
                invocation.id
            ));
            continue;
        }
        let (fixture, condition, estimates) = match first.compiled(&invocation.id) {
            Ok(found) => found,
            Err(why) => {
                errors.push(why);
                continue;
            }
        };
        // Every invocation's choices are its block's, one list of the
        // pool's.
        match chosen {
            None => {
                chosen = Some(estimates);
                simulations.estimates = estimates.to_vec();
            }
            Some(found) if found != estimates => {
                errors.push(format!(
                    "{}: its block's choices of the simulator's estimates aren't its pool's",
                    invocation.id
                ));
                continue;
            }
            Some(_) => {}
        }
        let key = fixture.encode_to_vec();
        let at = match fixtures.get(&key) {
            Some(&found) => found,
            None => {
                let found = u32::try_from(simulations.fixtures.len())
                    .expect("a stage's fixtures fit in u32");
                simulations.fixtures.push(fixture.clone());
                fixtures.insert(key, found);
                found
            }
        };
        // A Monte Carlo sample deals every choice of the block's, as each
        // condition carried them before; a nominal simulation deals none,
        // as the deck compiler drops a nominal condition's.
        let dealt: Vec<u32> = if condition.sample > 0 {
            (0..u32::try_from(estimates.len()).expect("a block's estimates fit in u32")).collect()
        } else {
            Vec::new()
        };
        let mut positions = Vec::with_capacity(planned.len());
        for (position, simulation) in planned.iter().enumerate() {
            positions.push(
                u32::try_from(simulations.simulations.len())
                    .expect("a stage's simulations fit in u32"),
            );
            simulations.simulations.push(StageSimulation {
                invocation: invocation.id.clone(),
                position: u32::try_from(position).expect("a stage's simulations fit in u32"),
                fixture: at,
                condition: MessageField::some(condition.clone()),
                simulation: MessageField::some(simulation.clone()),
                estimates: dealt.clone(),
                ..Default::default()
            });
        }
        invocation.history.push(Simulated {
            stage,
            simulations: positions,
            ..Default::default()
        });
    }
    plan.invocations = invocations.into_iter().map(|(found, _)| found).collect();
    if last && (plan.invocations.iter().any(|i| !i.complete) || !simulations.simulations.is_empty())
    {
        errors.push(EXCEEDED.to_string());
    }
    if errors.is_empty() {
        Ok(Round { plan, simulations })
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
/// its last stage's results (`stage_results`), a search's with its end's
/// state; and the calls refused, each with why, as `Responses`, of a result
/// that the data doesn't give or that doesn't read back what its netlist
/// states, which the report records as the test's error. Fails where the filesystem fails to give a result
/// (`Unread::Io`), so that Bazel caches no refusal of the machine's.
pub fn extractions(
    plan: &Preparation,
    first: &First,
    plans: &StagePlans,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
) -> Result<(BTreeMap<String, protocol::Requests>, protocol::Responses), String> {
    let mut calls = BTreeMap::new();
    let mut refused = protocol::Responses::default();
    let mut lookups = LookupCache::new();
    for invocation in &plan.invocations {
        if !invocation.complete {
            return Err(format!("{}: {EXCEEDED}", invocation.id));
        }
        match stage_results(invocation, first, plans, results, cells, &mut lookups) {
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
