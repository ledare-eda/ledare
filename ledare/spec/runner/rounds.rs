// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A runner pool's rounds (decisions/specs.md, "The runner's pool is the
//! Python pool's rounds, ..."): each round's calls on its types' programs,
//! the first round's plans (plan.rs) and each later round's advances of a
//! search's last stage; the round's plan, gathered from their responses
//! into the `Preparation` and the requests that a sign-off pool's
//! `plan_stage` writes too (signoff/measure/prepared.rs), which the merge,
//! round copy and solver actions take alike; and after the last, each call's
//! extraction from its last stage's results, each stage's found through
//! its index (spec_decode's `stages`). Every result reaches an advance or
//! an extraction after what its session read back of each finger's stress
//! is found to be what its netlist states, as `data_of` finds it.
//!
//! A call whose last stage's simulation failed, as its session records it
//! (`stages::failure`), is failed (proposals/done/looks.md, step 11): its type
//! isn't asked; its search's advance ends it failed, keeping its history,
//! which the next round's plan marks (`PreparedInvocation.failed`) while
//! the round's other calls go on; and its extraction is its error, in
//! ngspice's words.
//!
//! A call is named by its id, `<test>/<index>/<measure>/<sample>`, its
//! plan's invocation's; the first round's calls (`Requests`) hold each call's
//! parameters, fixture name and view, and its compile inputs (`CompileInputs`)
//! hold the PDK, full fixtures and per-call conditions, which advances,
//! extractions, decoding and the deck compiler read.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{Message, MessageField};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use python_format::{format_g, format_general};
use sha2::{Digest, Sha256};
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_format::MeasurementType;

use crate::compile;
use crate::conditions::{SUPPLY_CLASS, TYPICAL_PASSIVE_CORNER, ablation_words};
use crate::lookup::LookupCache;
use crate::protocol::{self, request::Call, response::Outcome};
use crate::readback;
use crate::results::{Failed, Unread};
use crate::stages::{self, Stages, decoded, read_back};

/// The error that the last round gives where a measurement isn't done or a
/// stage is planned, as the Python pools' planning gave it (preparation.py,
/// until step 8 of proposals/done/measurement_api.md).
pub const EXCEEDED: &str = "a measurement exceeded the allocated simulation stages";

/// Which planning round a measurement call's error came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The first round's `plan` call (stage 1).
    Plan,
    /// A search's `advance` call after simulating 1-based `stage`.
    Advance { stage: u32 },
}

impl Phase {
    fn label(self) -> String {
        match self {
            Phase::Plan => "plan (stage 1)".to_string(),
            Phase::Advance { stage } => format!("advance from stage {stage}"),
        }
    }
}

/// A figure and its unit, omitting an empty or dimensionless `"1"` unit, as
/// `words::joined` joins them.
fn joined(text: String, unit: &str) -> String {
    if unit.is_empty() || unit == "1" {
        text
    } else {
        format!("{text} {unit}")
    }
}

/// A call's condition from `CompileInputs`, by its values: corner, passive
/// corner where non-typical, temperature in °C, supply scale (with its class
/// where non-core), any swept axes in their units, Monte Carlo seed and
/// mismatch mask, what a wiring ablation leaves out, and any gradient across
/// the block. Unset fields are omitted.
pub fn describe_compile_condition(condition: &compile::Condition) -> String {
    let mut parts = Vec::new();
    if !condition.corner.is_empty() {
        parts.push(condition.corner.clone());
    }
    if !condition.passive_corner.is_empty() && condition.passive_corner != TYPICAL_PASSIVE_CORNER {
        parts.push(format!("passives {}", condition.passive_corner));
    }
    if let Some(temperature) = condition.temperature.as_option() {
        if let Ok(deg_c) = quantity::value_in(temperature, "degC") {
            parts.push(format!("{} °C", format_g(deg_c)));
        } else if let Some(value) = temperature.value {
            let unit = temperature.unit.as_deref().unwrap_or_default();
            parts.push(joined(format_g(value), unit));
        }
    }
    if let Some(supply) = condition.supply_scale.as_option() {
        let scale = quantity::value_in(supply, "1").ok().or(supply.value);
        if let Some(scale) = scale {
            let formatted = format_general(scale, 4);
            if !condition.supply_class.is_empty() && condition.supply_class != SUPPLY_CLASS {
                parts.push(format!("{} supply {formatted}x", condition.supply_class));
            } else {
                parts.push(format!("supply {formatted}x"));
            }
        }
    }
    for swept in &condition.swept {
        if let Some(value) = swept.quantity.value {
            let unit = swept.quantity.unit.as_deref().unwrap_or_default();
            parts.push(format!("{}={}", swept.name, joined(format_g(value), unit)));
        }
    }
    if condition.sample != 0 {
        // As conditions.py's `describe` and the reports number it.
        let what = match (condition.mismatch, condition.process) {
            (true, true) => "mismatch and process ",
            (true, false) => "mismatch ",
            (false, true) => "process ",
            (false, false) => "",
        };
        parts.push(format!("{what}sample {}", condition.sample));
    }
    if let Some(mask) = condition.mismatch_mask.as_option() {
        match &mask.kind {
            Some(compile::mismatch_mask::Kind::Only(list)) => {
                parts.push(format!("only [{}]", list.paths.join(", ")));
            }
            Some(compile::mismatch_mask::Kind::Without(list)) => {
                parts.push(format!("without [{}]", list.paths.join(", ")));
            }
            Some(compile::mismatch_mask::Kind::None(true)) => {
                parts.push("no mismatch".to_string());
            }
            Some(compile::mismatch_mask::Kind::None(false)) | None => {}
        }
    }
    if let Some(ablation) = condition.wiring_ablation.as_option() {
        parts.push(ablation_words(ablation));
    }
    if let Some(gradient) = condition.gradient.as_option() {
        let polarity = gradient.polarity.to_ascii_uppercase();
        let dx = format_g(gradient.dx);
        let dy = format_g(gradient.dy);
        match &gradient.size {
            Some(compile::gradient::Size::Threshold(q)) => {
                if let Some(size) = quantity::value_in(q, "V/m").ok().or(q.value) {
                    parts.push(format!(
                        "{polarity} threshold gradient {} V/m along ({dx}, {dy})",
                        format_g(size)
                    ));
                }
            }
            Some(compile::gradient::Size::CurrentFactor(q)) => {
                if let Some(size) = quantity::value_in(q, "1/m").ok().or(q.value) {
                    parts.push(format!(
                        "{polarity} current factor gradient {} /m along ({dx}, {dy})",
                        format_g(size)
                    ));
                }
            }
            None => {}
        }
    }
    parts.join(", ")
}

/// Names a call by its test and measure, then its id, when `id` has the
/// runner's `<test>/<index>/<measure>/<sample>` shape, or `id` verbatim
/// otherwise. The id's sample counts from 0 where the condition's, which the
/// condition names, counts from 1, so the header names no sample; the id is
/// the key of the call in the plan's and the calls' files.
fn call_header(id: &str) -> String {
    let mut parts = id.split('/');
    if let (Some(test), Some(index), Some(measure), Some(sample), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) && !test.is_empty()
        && !measure.is_empty()
        && index.parse::<u32>().is_ok()
        && sample.parse::<u32>().is_ok()
    {
        return format!("test {test}, measure {measure} [{id}]");
    }
    id.to_string()
}

/// Splits `why` into a single-line headline and optional detail lines.
///
/// When `why` holds a Python traceback (including chained `__cause__` /
/// `__context__` tracebacks and Python 3.11+ `ExceptionGroup` tracebacks),
/// the headline is the final exception line (the first non-empty line at the
/// traceback's exception column after the last top-level traceback header)
/// and the full traceback is returned as the detail lines. Otherwise the
/// first non-empty line is the headline and any following non-empty tail is
/// returned as detail lines.
pub fn headline_and_detail(why: &str) -> (String, Vec<&str>) {
    let raw: Vec<&str> = why.lines().map(str::trim_end).collect();
    let Some(first) = raw.iter().position(|line| !line.trim().is_empty()) else {
        return ("error".to_string(), Vec::new());
    };
    let last = raw
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .unwrap_or(first);
    let lines = &raw[first..=last];

    let traceback_header = |line: &str| -> Option<&'static str> {
        if line == "Traceback (most recent call last):" {
            Some("")
        } else if line == "  + Exception Group Traceback (most recent call last):" {
            Some("  | ")
        } else {
            None
        }
    };

    if let Some((header_at, prefix)) = lines
        .iter()
        .enumerate()
        .rev()
        .find_map(|(at, line)| traceback_header(line).map(|prefix| (at, prefix)))
    {
        let headline = lines[header_at + 1..]
            .iter()
            .find_map(|line| {
                let rest = line.strip_prefix(prefix)?;
                if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                    Some(rest)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| lines.last().map_or("error", |line| line.trim()));
        return (headline.to_string(), lines.to_vec());
    }

    let headline = lines[0].trim().to_string();
    let detail = match lines[1..].iter().position(|line| !line.trim().is_empty()) {
        Some(offset) => lines[1 + offset..].to_vec(),
        None => Vec::new(),
    };
    (headline, detail)
}

/// Formats one planning or advancing error for call `id` at `condition` and
/// `phase` into a single message: test, measure, sample, condition values,
/// phase and headline on the first line, with any traceback or multi-line
/// detail indented below.
pub fn format_call_error(
    id: &str,
    condition: Option<&compile::Condition>,
    phase: Phase,
    why: &str,
) -> String {
    let mut out = call_header(id);
    if let Some(condition) = condition {
        let described = describe_compile_condition(condition);
        if !described.is_empty() {
            out.push_str(" (");
            out.push_str(&described);
            out.push(')');
        }
    }
    out.push_str(", ");
    out.push_str(&phase.label());
    let (headline, detail) = headline_and_detail(why);
    out.push_str(": ");
    out.push_str(&headline);
    for line in detail {
        out.push('\n');
        if !line.trim().is_empty() {
            out.push_str("  ");
            out.push_str(line);
        }
    }
    out
}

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

    /// Call `id`'s fixture, condition and a look's saves, and its block's
    /// choices of the simulator's estimates, from its first round's compile
    /// inputs.
    fn compiled(&self, id: &str) -> Result<Compiled<'_>, String> {
        let (name, request) = self.call(id)?;
        let inputs = &self.compile_inputs[name];
        let fixture = inputs
            .fixtures
            .get(&request.fixture)
            .ok_or_else(|| format!("{id}'s fixture {} isn't among its calls'", request.fixture))?;
        let call = inputs
            .calls
            .iter()
            .find(|call| call.id == id)
            .ok_or_else(|| format!("{id} has no condition among its compile inputs"))?;
        let condition = call
            .condition
            .as_option()
            .ok_or_else(|| format!("{id} has no condition among its compile inputs"))?;
        Ok(Compiled {
            fixture,
            condition,
            saves: &call.saves,
            meters: &call.meters,
            readings: &call.readings,
            estimates: &inputs.estimates,
        })
    }

    /// Call `id`'s condition from its first round's compile inputs, if present.
    fn condition(&self, id: &str) -> Option<&compile::Condition> {
        let name = self.types.get(id)?;
        let inputs = self.compile_inputs.get(name)?;
        inputs
            .calls
            .iter()
            .find(|call| call.id == id)
            .and_then(|call| call.condition.as_option())
    }

    /// Call `id`'s type name, fixture name and fixture message, from its
    /// first round's compile inputs.
    fn fixture(&self, id: &str) -> Result<(&str, &str, &compile::Fixture), String> {
        let (name, request) = self.call(id)?;
        let inputs = &self.compile_inputs[name];
        let fixture = inputs
            .fixtures
            .get(&request.fixture)
            .ok_or_else(|| format!("{id}'s fixture {} isn't among its calls'", request.fixture))?;
        Ok((name, &request.fixture, fixture))
    }
}

/// What a call's first round's compile inputs give each of its simulations.
struct Compiled<'f> {
    fixture: &'f compile::Fixture,
    condition: &'f compile::Condition,
    /// The paths inside the block that a look saves in each of its
    /// simulations (`CompileCall.saves`).
    saves: &'f [String],
    /// The terminals that a look meters in each of its simulations
    /// (`CompileCall.meters`).
    meters: &'f [String],
    /// The terminals and pins whose voltages a look reads in each of its
    /// simulations (`CompileCall.readings`).
    readings: &'f [String],
    estimates: &'f [simulations_rust_proto::ledare::sim::TakenEstimate],
}

/// `simulation`, as a type planned it, with the saves of a look's that its
/// type doesn't probe, of `saves`, each once, in their order
/// (`Simulation.saves`; proposals/done/looks.md, step 9): a look's saves stand
/// beside the probes, and a type's simulation states none.
pub fn saving(
    simulation: &compile::Simulation,
    saves: &[String],
) -> Result<compile::Simulation, String> {
    if !simulation.saves.is_empty() {
        return Err(
            "its type's simulation states saves, which are a look's alone: a type saves what it reads by its probes"
                .to_string(),
        );
    }
    let mut found = simulation.clone();
    for save in saves {
        if !simulation.probes.contains(save) && !found.saves.contains(save) {
            found.saves.push(save.clone());
        }
    }
    Ok(found)
}

/// `simulation` with the meters of a look's, `meters`, each once, in their
/// order, which the planner sorts (`Simulation.meters`; proposals/done/looks.md,
/// step 15): a look's meters stand beside the type's probes, in every
/// simulation of every stage, and a type's simulation states none. The
/// compile program refuses them of a simulation that breaks a loop.
pub fn metering(
    simulation: &compile::Simulation,
    meters: &[String],
) -> Result<compile::Simulation, String> {
    if !simulation.meters.is_empty() {
        return Err(
            "its type's simulation states meters, which are a look's alone: a type reads what its simulation saves"
                .to_string(),
        );
    }
    let mut found = simulation.clone();
    for terminal in meters {
        if !found.meters.contains(terminal) {
            found.meters.push(terminal.clone());
        }
    }
    Ok(found)
}

/// `simulation` with the readings of a look's, `readings`, each once, in
/// their order, which the planner sorts, of those that its type doesn't read
/// (`Simulation.readings`; proposals/done/names_and_terminals.md, step 5, "In a
/// look"): a look's readings stand beside the type's, in every simulation of
/// every stage. The compile program refuses them of a simulation that breaks
/// a loop.
pub fn reading(simulation: &compile::Simulation, readings: &[String]) -> compile::Simulation {
    let mut found = simulation.clone();
    for path in readings {
        if !found.readings.contains(path) {
            found.readings.push(path.clone());
        }
    }
    found
}

/// The decoded results of `invocation`'s last stage's simulations, as its
/// history names them in `stages`, each refused first where what its
/// session read back of each finger's stress isn't what its netlist states
/// (`stages::read_back`), and each plot opened of its Arrow file and named
/// by the labels that its bindings give its fixture's names and its planned
/// probes (`stages::decoded`), naming the plot and each series' vector's
/// position there; or why they can't be given: the data's; the
/// simulation's, where a session records an analysis of one of them as
/// failed (`stages::failure`), in its words, an abort's before those of an
/// analysis that followed one (`stages::worse`), so that the call is
/// failed whatever its other simulations read; or the machine's, which no
/// call's refusal may hold.
pub fn stage_results(
    invocation: &PreparedInvocation,
    first: &First,
    stages: &Stages,
    lookups: &mut LookupCache,
) -> Result<Vec<protocol::SimulationResult>, Unread> {
    let (type_name, fixture_name, fixture) = first.fixture(&invocation.id).map_err(Unread::Data)?;
    let last = invocation
        .history
        .last()
        .ok_or_else(|| Unread::Data(format!("{} simulated no stage", invocation.id)))?;
    let simulated = stages.each(last.stage, &last.simulations)?;
    let mut found = Vec::with_capacity(simulated.len());
    // The failure that the call's error gives, and the simulation of it.
    let mut failed: Option<(usize, Failed)> = None;
    for (at, simulation) in simulated.iter().enumerate() {
        let session = stages.session(simulation.member, false)?;
        if let Some(failure) = stages::failure(simulation, &session) {
            let kept = failed.as_ref().map(|(_, kept)| kept.clone());
            if stages::worse(kept.clone(), failure) != kept {
                failed = Some((at, failure.clone()));
            }
            continue;
        }
        if failed.is_some() {
            continue;
        }
        let problems = read_back(simulation, &session)?;
        let label = format!("{}: session {}", invocation.id, simulation.member.key);
        if let Some(why) = readback::refusal(&problems, &label) {
            return Err(Unread::Data(why));
        }
        let lookup = lookups
            .lookup(
                type_name,
                fixture_name,
                fixture,
                &simulation.simulation.probes,
            )
            .map_err(Unread::Data)?;
        found.push(decoded(simulation, &session, &lookup)?);
    }
    if let Some((at, failure)) = failed {
        return Err(Unread::Failed(stages::failed_error(
            &simulated[at],
            &failure,
        )));
    }
    Ok(found)
}

/// A round's advances (`advances`): each type's calls, by its name, and
/// the calls that ended failed, each with its error, in ngspice's words,
/// as `Responses`, which the round's plan marks failed (`gathered`).
#[derive(Debug, Default)]
pub struct Advanced {
    pub calls: BTreeMap<String, protocol::Requests>,
    pub failed: protocol::Responses,
}

/// The round after `previous`'s calls: of each of its invocations that
/// isn't complete, a search's, an advance of its last stage, from its state
/// and its last stage's decoded results (`stage_results`), by
/// each type's name; none of a type that has none; and of each whose last
/// stage's simulation failed, which its type isn't asked of, its error
/// (`Advanced::failed`), the round's other calls going on. Fails where a
/// result can't be read, doesn't decode, or doesn't read back what its
/// netlist states, as a Python pool's planning fails.
pub fn advances(
    previous: &Preparation,
    first: &First,
    stages: &Stages,
) -> Result<Advanced, String> {
    let mut found = Advanced::default();
    let mut lookups = LookupCache::new();
    for invocation in previous.invocations.iter().filter(|i| !i.complete) {
        let results = match stage_results(invocation, first, stages, &mut lookups) {
            Ok(results) => results,
            Err(Unread::Failed(why)) => {
                found.failed.responses.push(protocol::Response {
                    id: invocation.id.clone(),
                    outcome: Some(Outcome::Error(why)),
                    ..Default::default()
                });
                continue;
            }
            Err(why) => return Err(why.to_string()),
        };
        let advance = protocol::Advance {
            state: invocation.state.clone(),
            results,
            stage: invocation.stages,
            ..Default::default()
        };
        first.add(
            &mut found.calls,
            &invocation.id,
            Call::Advance(Box::new(advance)),
        )?;
    }
    Ok(found)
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
/// and each saving the nets of a look's that the call's compile inputs name
/// and its type doesn't probe ([`saving`]), none of a spec's call, each
/// invocation's history given the stage and its simulations' positions.
/// An invocation of `failed`, whose last stage's simulation failed, which
/// the advance asked its type nothing of, ends failed: complete, marked
/// failed and its history kept, advanced no further (proposals/done/looks.md,
/// step 11). The invocations are sorted by their ids, and the identity of
/// `first` carried on. With `last`, the pool's last round, it refuses a
/// measurement that isn't done and a simulation planned, and accepts one
/// that ended failed. Fails with every call's error, as a Python pool's
/// planning fails.
pub fn gathered(
    previous: Option<&Preparation>,
    first: &First,
    types: &[MeasurementType],
    responses: &BTreeMap<String, protocol::Response>,
    failed: &BTreeSet<String>,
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
    // Each call that ended failed is one that the previous plan advances.
    let advanced: BTreeSet<&str> = previous
        .map(|previous| {
            previous
                .invocations
                .iter()
                .filter(|invocation| !invocation.complete)
                .map(|invocation| invocation.id.as_str())
                .collect()
        })
        .unwrap_or_default();
    for id in failed {
        if !advanced.contains(id.as_str()) {
            errors.push(format!(
                "{id} ended failed, and the previous plan advances no such call"
            ));
        } else if responses.contains_key(id) {
            errors.push(format!("{id} ended failed, and its type answered it"));
        }
    }
    let max_stages = |id: &str| -> Result<(bool, u32), String> {
        let (name, _) = first.call(id)?;
        let found = types
            .iter()
            .find(|found| found.name == name)
            .ok_or_else(|| format!("{id} is of {name}, which the pool's types don't hold"))?;
        Ok((found.search, found.max_stages))
    };
    // Each invocation, and its stage's simulations, with their phase and
    // names, where the round plans one.
    let mut invocations: Vec<(PreparedInvocation, Option<(Phase, &protocol::Planned)>)> =
        Vec::new();
    let format_error =
        |id: &str, phase: Phase, why: &str| format_call_error(id, first.condition(id), phase, why);
    let answered = |id: &str, phase: Phase| -> Result<&protocol::Response, String> {
        responses
            .get(id)
            .ok_or_else(|| format_error(id, phase, "no response"))
    };
    match previous {
        None => {
            let phase = Phase::Plan;
            for id in first.types.keys() {
                let outcome = match answered(id, phase)
                    .and_then(|r| planned(r).map_err(|why| format_error(id, phase, &why)))
                {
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
                    let why = format!(
                        "{} planned {}",
                        first.call(id).map(|(name, _)| name).unwrap_or("its type"),
                        if search {
                            "no state, which a search's first stage gives"
                        } else {
                            "a state, which only a search's stage gives"
                        }
                    );
                    errors.push(format_error(id, phase, &why));
                    continue;
                }
                let invocation = PreparedInvocation {
                    id: id.clone(),
                    state: MessageField::from(state.cloned()),
                    complete: !search,
                    stages: 1,
                    ..Default::default()
                };
                invocations.push((invocation, Some((phase, outcome))));
            }
        }
        Some(previous) => {
            for invocation in &previous.invocations {
                let mut invocation = invocation.clone();
                if invocation.complete {
                    invocations.push((invocation, None));
                    continue;
                }
                if failed.contains(&invocation.id) {
                    // Its last stage's simulation failed: it ends there,
                    // complete, as nothing advances it, its history kept.
                    invocation.failed = true;
                    invocation.complete = true;
                    invocations.push((invocation, None));
                    continue;
                }
                let id = invocation.id.clone();
                let phase = Phase::Advance {
                    stage: invocation.stages,
                };
                let response = match answered(&id, phase) {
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
                            errors.push(format_error(
                                &id,
                                phase,
                                &format!("exceeded its {most} stage budget"),
                            ));
                            continue;
                        }
                        invocation.stages += 1;
                        invocation.state = next.state.clone();
                        invocations.push((invocation, Some((phase, &**next))));
                    }
                    Some(Outcome::Error(why)) => errors.push(format_error(&id, phase, why)),
                    _ => errors.push(format_error(
                        &id,
                        phase,
                        "advance gave no next stage or end",
                    )),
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
        let Some((phase, planned)) = *planned else {
            continue;
        };
        if planned.plans.is_empty() {
            errors.push(format_error(
                &invocation.id,
                phase,
                "a measurement step must request simulations",
            ));
            continue;
        }
        let Compiled {
            fixture,
            condition,
            saves,
            meters,
            readings,
            estimates,
        } = match first.compiled(&invocation.id) {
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
        // Each name travels with its simulation into the stage's file, and
        // into no request (proposals/done/looks.md, step 10).
        let named = match stages::names(planned.plans.len(), &planned.names) {
            Ok(found) => found,
            Err(why) => {
                errors.push(format_call_error(
                    &invocation.id,
                    Some(condition),
                    phase,
                    &why,
                ));
                continue;
            }
        };
        let mut positions = Vec::with_capacity(planned.plans.len());
        for (position, (simulation, name)) in planned.plans.iter().zip(named).enumerate() {
            // A look's saves, meters and readings, beside the type's probes
            // and readings, in every stage.
            let simulation =
                match saving(simulation, saves).and_then(|found| metering(&found, meters)) {
                    Ok(found) => reading(&found, readings),
                    Err(why) => {
                        errors.push(format_call_error(
                            &invocation.id,
                            Some(condition),
                            phase,
                            &why,
                        ));
                        continue;
                    }
                };
            positions.push(
                u32::try_from(simulations.simulations.len())
                    .expect("a stage's simulations fit in u32"),
            );
            simulations.simulations.push(stages::planned(
                &invocation.id,
                u32::try_from(position).expect("a stage's simulations fit in u32"),
                name,
                at,
                condition,
                &simulation,
                estimates.len(),
            ));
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

/// What a first round's call planned, `response`'s.
fn planned(response: &protocol::Response) -> Result<&protocol::Planned, String> {
    match &response.outcome {
        Some(Outcome::Planned(found)) => Ok(found),
        Some(Outcome::Error(why)) => Err(why.clone()),
        _ => Err("plan planned nothing".to_string()),
    }
}

/// Each call's extraction from `plan`, the pool's last merged plan, every
/// invocation complete: its calls, by each type's name, an extraction of
/// its last stage's results (`stage_results`), a search's with its end's
/// state; and the calls refused, each with why, as `Responses`, of a result
/// that the data doesn't give or that doesn't read back what its netlist
/// states, and of a simulation that failed, in ngspice's words, whose type
/// isn't asked, which the report records as the test's error. A call that
/// ended failed (`PreparedInvocation.failed`) is refused so, its last
/// stage being the one that failed; one whose sessions record no failure is
/// refused as the data's. Fails where the filesystem fails to give a result
/// (`Unread::Io`), so that Bazel caches no refusal of the machine's.
pub fn extractions(
    plan: &Preparation,
    first: &First,
    stages: &Stages,
) -> Result<(BTreeMap<String, protocol::Requests>, protocol::Responses), String> {
    let mut calls = BTreeMap::new();
    let mut refused = protocol::Responses::default();
    let mut lookups = LookupCache::new();
    for invocation in &plan.invocations {
        if !invocation.complete {
            return Err(format!("{}: {EXCEEDED}", invocation.id));
        }
        let refuse = |why: String| protocol::Response {
            id: invocation.id.clone(),
            outcome: Some(Outcome::Error(why)),
            ..Default::default()
        };
        match stage_results(invocation, first, stages, &mut lookups) {
            Ok(_) if invocation.failed => refused.responses.push(refuse(format!(
                "{} ended failed, and its last stage's sessions record no failure",
                invocation.id
            ))),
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
            Err(Unread::Data(why) | Unread::Failed(why)) => refused.responses.push(refuse(why)),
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
