// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `signoff_prepared`: a sign-off pool's stages, as
//! ledare/spec/preparation.py planned and read them, the one implementation
//! that the Rust planners and readings of the electromigration check's pool,
//! the hot carrier check's of channels and the symmetry check's calibration
//! share (proposals/done/measurement_api.md, step 7):
//!
//! - a pool's measurements, each a workflow of stages (`Measurement`), whose
//!   steps plan simulations (`Simulation`), each its fixture, its condition
//!   and its analyses, which the deck compiler compiles, and the one
//!   conversion of what it compiled to a plan's session
//!   (`prepared_session`);
//! - a stage's plan and its requests (`plan_stage`, `plan_stage`'s), written
//!   by their digests (`write_requests`), the last stage's refusal of more
//!   (`last_stage`), and a plan held to its pool (`validate`,
//!   `Catalog.validate`'s);
//! - a measurement's last stage's sessions read, each held first to what it
//!   read back of Ledare's estimate of each finger's stress, by the
//!   coefficients of its cells (`Cells`), before anything decodes it
//!   (`data_of` and `check_read_back`'s), one session's result at a time;
//! - the bytes of a map that protobuf's Python writes deterministically,
//!   whose keys upb orders (`upb_maps`).
//!
//! What the Python raised, these fail with, by its class and its words
//! (`Fault`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

use buffa::{Message, MessageField, MessageName};
use compile_rust_proto::ledare::sim as compile;
use estimate_part_rust_proto::ledare::EstimatePart;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, StressedSession, WorkflowState,
};
use session_buffa_proto::ledare::sim::SessionResult;
use signoff_measure::extract::{Analysis, Mapped, Unreadable, session_analyses, session_plots};
use signoff_readings::{Class, Failure, Raised};
use sim_compile::adapt::{self, ExtractedFixture};
use sim_compile::deck;
/// The PDK as the deck compiler compiles on it, its descriptor with its
/// simulator's configuration, re-exported so that the symmetry calibration's
/// crates name it through this one, their one edge to the toolbox
/// (ledare/lint/pdk_names.bzl's `_TOOLBOX_EXCEPTIONS`).
pub use sim_compile::process::Process;
use sim_compile::readback::Source;
use sim_compile::spice_writer::SpiceCache;
use spec_decode::results::{Results, SessionFiles, Unread};
use spec_runner::readback::{self, Coefficients};

pub mod upb_maps;

// The tests' fixtures: signoff_measure's, of which these tests use some,
// which name its modules from the crate's root, and the stages' that
// signoff_layout_pools' tests share.
#[cfg(test)]
use signoff_measure::extract;
#[cfg(test)]
mod stage_testing;
#[cfg(test)]
#[allow(dead_code)]
mod testing;

/// Why a planner or a pool's readings stopped, as the Python raised it: what
/// a check reports, an `ElectromigrationError` of pool_measuring.py's
/// `ERRORS`; what else it raised, by its class and its words (`Raised`);
/// the stress's read-back that ngspice simulated otherwise than the netlist
/// states it, ledare/sim/readback.py's `ReadbackError`; what the deck
/// compiler refused, ledare/sim/kernel.py's `SimulationError`; and what the machine
/// failed to give, a file that doesn't read, an `OSError`. None of the last
/// three is a check's to record: each fails the action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Reported(String),
    Raised(Raised),
    Readback(String),
    Simulation(String),
    Io(String),
}

impl From<Raised> for Fault {
    fn from(raised: Raised) -> Fault {
        Fault::Raised(raised)
    }
}

impl From<Failure> for Fault {
    fn from(failure: Failure) -> Fault {
        match failure {
            Failure::Reported(words) => Fault::Reported(words),
            Failure::Raised(raised) => Fault::Raised(raised),
        }
    }
}

impl fmt::Display for Fault {
    /// As a program prints it: `<class>: <words>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Reported(words) => write!(f, "ElectromigrationError: {words}"),
            Fault::Raised(raised) => write!(f, "{raised}"),
            Fault::Readback(words) => write!(f, "ReadbackError: {words}"),
            Fault::Simulation(words) => write!(f, "SimulationError: {words}"),
            Fault::Io(words) => write!(f, "OSError: {words}"),
        }
    }
}

/// A `ValueError` of `words`.
pub fn value_error(words: impl Into<String>) -> Fault {
    Fault::Raised(Raised::new(Class::ValueError, words))
}

/// What a pool's results couldn't give, as preparation.py's `Results`
/// raised it: of the data, a result missing or of another request, a
/// ValueError, or one that doesn't decode, protobuf's DecodeError; of the
/// machine, an OSError.
pub fn unread(why: Unread) -> Fault {
    match why {
        Unread::Data(words)
            if words.starts_with("missing simulation result ")
                || words.starts_with("result identity mismatch for ") =>
        {
            value_error(words)
        }
        Unread::Data(_) => Fault::Raised(Raised::new(
            Class::DecodeError,
            format!(
                "Error parsing message with type '{}'",
                SessionResult::FULL_NAME
            ),
        )),
        Unread::Io(words) => Fault::Io(words),
    }
}

/// The bytes of the file at `path`, or the system's OSError.
pub fn read(path: &Path) -> Result<Vec<u8>, Fault> {
    std::fs::read(path).map_err(|e| Fault::Io(format!("{}: {e}", path.display())))
}

/// `bytes` decoded as `M`, its repeated fields as long as a block's:
/// protobuf's DecodeError where they don't decode, in upb's words.
pub fn decoded<M: Message + MessageName>(bytes: &[u8]) -> Result<M, Raised> {
    build_decode::decode(bytes).map_err(|_| {
        Raised::new(
            Class::DecodeError,
            format!("Error parsing message with type '{}'", M::FULL_NAME),
        )
    })
}

/// The coefficients of Ledare's estimates of each finger's stress, by the
/// cell that they shift (stress_estimates.py's `coefficients`), against
/// which a session's read-back of what ngspice simulated holds each
/// instance; none where the action gives no estimate's file, which a
/// session that reads back the stress then fails, as the Python failed to
/// find them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cells(pub Option<BTreeMap<String, Coefficients>>);

/// The cells of `pdk`'s MOSFETs that `parts`' estimates of a finger's stress
/// shift, by the descriptor's cell of each class and polarity, with their
/// coefficients, each estimate's `stress` by its name, the last part of a
/// name given twice whatever its kind, an estimate of another kind's empty,
/// in the order of their names (stress_estimates.py's `coefficients` and
/// `cells`, the crate `estimates`' `stresses` and `stress_cells`, the one
/// lookup, which stress_estimates.py's `cells` wraps); refused where a
/// class is no PDK's, a polarity neither, two shift one cell, or a
/// coefficient is of another dimension.
pub fn cells(pdk: &Pdk, parts: &[EstimatePart]) -> Result<BTreeMap<String, Coefficients>, Raised> {
    let found =
        estimates::stress_cells(pdk, &estimates::stresses(parts)).map_err(|error| match error {
            estimates::Error::Estimate(words) => Raised::new(Class::ValueError, words),
            estimates::Error::Quantity(words) => Raised::new(Class::QuantityError, words),
            estimates::Error::Pdk(words) => Raised::new(Class::PdkError, words),
            estimates::Error::Decode(words) => Raised::new(Class::DecodeError, words),
        })?;
    Ok(found
        .into_iter()
        .map(|(cell, _, c)| {
            let coefficients = Coefficients {
                kvth0: c.kvth0,
                ku0: c.ku0,
                wkvth0: c.wkvth0,
                wku0: c.wku0,
                reference: c.reference,
            };
            (cell, coefficients)
        })
        .collect())
}

/// Holds `session`'s read-back of what ngspice simulated of Ledare's estimate
/// of each finger's stress, of its result `result`, to the estimate, at the
/// scales that `stressed`, its invocation's, carries of it, by `cells`'
/// coefficients, and ngspice's counts of its instances to its netlist's,
/// naming the invocation `invocation` and the session (preparation.py's
/// `check_read_back`); a session that read nothing back passes.
pub fn check_read_back(
    session: &PreparedSession,
    stressed: &[StressedSession],
    result: &SessionFiles,
    cells: &Cells,
    invocation: &str,
) -> Result<(), Fault> {
    if session.read_back.is_empty() {
        return Ok(());
    }
    let Some(coefficients) = &cells.0 else {
        return Err(Fault::Io(format!(
            "{} read back what ngspice simulated, which no coefficients were given to check",
            session.digest
        )));
    };
    let mut scales = Vec::new();
    for found in stressed {
        if (found.digest.as_str(), found.mismatch_models)
            == (session.digest.as_str(), session.mismatch_models)
        {
            for module in &found.modules {
                scales.extend(module.scales.iter().copied());
            }
        }
    }
    // Its read-backs alone, `stress_<tag>.show`, of its text outputs.
    let outputs: BTreeMap<String, Vec<u8>> = result
        .texts()
        .into_iter()
        .filter(|(name, _)| name.starts_with("stress_"))
        .collect();
    let label = format!("{invocation}: session {}", session.digest);
    let found = readback::checked(
        &outputs,
        &session.read_back,
        &[session.seed],
        session.mismatch_models,
        &scales,
        coefficients,
        Some(session.mosfets),
        Some(session.fingers),
    )
    .map_err(|words| Fault::Readback(format!("{label}: {words}")))?;
    match readback::problems(&found, &label) {
        Some(words) => Err(Fault::Readback(words)),
        None => Ok(()),
    }
}

/// The analyses of each session of `invocation`'s last stage, of its result
/// in `results`, read once and held to its read-back of the stress before
/// anything decodes it (`session_analyses`, preparation.py's `data_of`),
/// what fails the read-back naming the measurement `name`, as its catalog
/// names it in words (`Measurement::named`): a pool of a check of a layout
/// names a stored entry by its own logical entry, `bench/<n>`, whatever its
/// invocation's id.
pub fn data_of(
    invocation: &PreparedInvocation,
    results: &mut Results,
    cells: &Cells,
    name: &str,
) -> Result<Vec<Vec<Analysis>>, Fault> {
    held_sessions(
        invocation,
        results,
        cells,
        name,
        |results, session, verify| session_analyses(results, session, verify),
    )
}

/// The plots of each session of `invocation`'s last stage, as `data_of`
/// reads its analyses and refuses them, in its order and its words, each
/// held to its read-back first, but mapped and where it is
/// (`session_plots`), none of its values read: what a period that names its
/// plot's rows reads (readings.proto's `Stored`).
pub fn plots_of(
    invocation: &PreparedInvocation,
    results: &mut Results,
    cells: &Cells,
    name: &str,
) -> Result<Vec<Vec<Mapped>>, Fault> {
    held_sessions(
        invocation,
        results,
        cells,
        name,
        |results, session, verify| session_plots(results, session, verify),
    )
}

/// What `read` gives of each session of `invocation`'s last stage, of its
/// result in `results`, held to its read-back first, as `data_of` reads
/// it.
fn held_sessions<T>(
    invocation: &PreparedInvocation,
    results: &mut Results,
    cells: &Cells,
    name: &str,
    read: impl Fn(
        &mut Results,
        &PreparedSession,
        &mut dyn FnMut(&SessionFiles) -> Result<(), Raised>,
    ) -> Result<Vec<T>, Unreadable>,
) -> Result<Vec<Vec<T>>, Fault> {
    let mut sessions = Vec::with_capacity(invocation.sessions.len());
    for session in &invocation.sessions {
        // What the read-back's check raised, which `read` gives back as its
        // own error, kept as the check raised it.
        let mut held: Option<Fault> = None;
        let found = read(results, session, &mut |result| {
            check_read_back(session, &invocation.stressed, result, cells, name).map_err(|fault| {
                let raised = Raised::new(Class::RuntimeError, fault.to_string());
                held = Some(fault);
                raised
            })
        });
        match found {
            Ok(analyses) => sessions.push(analyses),
            Err(Unreadable::Unread(why)) => return Err(unread(why)),
            Err(Unreadable::Raised(raised)) => return Err(held.unwrap_or(Fault::Raised(raised))),
        }
    }
    Ok(sessions)
}

/// `plan`, a pool's plan, held to the pool whose identity is `identity` and
/// whose measurements' ids are `ids`, every one of them complete where
/// `complete` (preparation.py's `Catalog.validate`): its invocations by
/// their ids.
pub fn validate<'p>(
    plan: &'p Preparation,
    identity: &str,
    ids: &[String],
    complete: bool,
) -> Result<BTreeMap<&'p str, &'p PreparedInvocation>, Fault> {
    if plan.identity != identity {
        return Err(value_error(
            "prepared measurements belong to another circuit or population",
        ));
    }
    let found: BTreeMap<&str, &PreparedInvocation> = plan
        .invocations
        .iter()
        .map(|invocation| (invocation.id.as_str(), invocation))
        .collect();
    let wanted: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    if found.len() != plan.invocations.len() || !found.keys().copied().eq(wanted) {
        return Err(value_error(
            "prepared measurements have incomplete or duplicate invocation coverage",
        ));
    }
    if complete && found.values().any(|invocation| !invocation.complete) {
        return Err(value_error(
            "a multistage measurement exceeded its allocated stages",
        ));
    }
    Ok(found)
}

/// A simulation that a measurement's stage plans (bench.py's `Simulation`):
/// its fixture, the condition that it simulates at, and what it simulates,
/// its analyses, the nets inside its instances that it saves, and whether
/// its deck saves every device's currents too, as the deck compiler takes
/// them.
#[derive(Clone, Debug, PartialEq)]
pub struct Simulation {
    pub fixture: compile::Fixture,
    pub condition: compile::Condition,
    pub plan: compile::Simulation,
}

/// What a measurement's first stage does (preparation.py's `prepare`): its
/// simulations, complete once simulated (`Once`), or the first step of a
/// workflow of stages, with its state, its message's encoding (`Step`).
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Once(Vec<Simulation>),
    Step {
        simulations: Vec<Simulation>,
        state: Vec<u8>,
    },
}

/// What a workflow does after a stage (bench.py's `Step` and `Done`):
/// simulate `simulations` in a stage of their own, then advance from their
/// results; or end. Each with its state, its message's encoding.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Step {
        simulations: Vec<Simulation>,
        state: Vec<u8>,
    },
    Done {
        state: Vec<u8>,
    },
}

/// A pool's measurements, as its catalog declares them (preparation.py's
/// `Catalog`): each by its id, in the order in which the pool plans them,
/// each of at most `max_stages` stages, whose state is a message of
/// `type_name`, which starts (`start`) and advances from its last stage's
/// analyses, each session's in its order (`advance`).
pub trait Measurement {
    /// The ids of its measurements, in the order in which it plans them.
    fn ids(&self) -> Vec<String>;

    /// The name by which words name the measurement `id`: its id, unless
    /// the catalog names it otherwise, as a pool of a check of a layout
    /// names a stored entry by its own logical entry's id.
    fn named(&self, id: &str) -> String {
        id.to_string()
    }

    /// How many stages the measurement `id` may take.
    fn max_stages(&self, id: &str) -> u32;

    /// The full name of its states' message.
    fn type_name(&self) -> &str;

    /// The first stage of the measurement `id`.
    fn start(&self, id: &str) -> Result<Start, Fault>;

    /// The step of the measurement `id` after the stage that ended in
    /// `state`, whose sessions' analyses are `sessions`.
    fn advance(
        &self,
        id: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault>;
}

/// A stage's plan and the requests that it writes, by their digests, those
/// that no earlier stage simulated, each its `SessionRequest`'s encoding.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub plan: Preparation,
    pub requests: BTreeMap<String, Vec<u8>>,
}

/// `state`, of a message of `type_name`, as a plan holds it.
fn workflow(type_name: &str, state: Vec<u8>) -> WorkflowState {
    WorkflowState {
        type_name: type_name.to_string(),
        payload: state,
        ..Default::default()
    }
}

/// The deck compiler of a stage's simulations on its PDK, its descriptor
/// with its simulator's configuration: each fixture extracted once, and its
/// netlists' SPICE text kept between them.
struct Compiler<'p> {
    pdk: &'p Process,
    extracted: HashMap<Vec<u8>, ExtractedFixture>,
    cache: SpiceCache,
}

impl Compiler<'_> {
    /// `simulation` compiled as a plan holds it, each deck reading back what
    /// ngspice simulated by `show`, as every process of the Python's did
    /// (the runner's readback.rs's `SOURCE`).
    fn compile(&mut self, simulation: &Simulation) -> Result<prepared_session::Prepared, Fault> {
        let key = simulation.fixture.encode_to_vec();
        if !self.extracted.contains_key(&key) {
            let found = adapt::extract_fixture(&simulation.fixture).map_err(Fault::Simulation)?;
            self.extracted.insert(key.clone(), found);
        }
        let condition = adapt::condition_of(&simulation.condition).map_err(Fault::Simulation)?;
        let planned = adapt::simulation_of(&simulation.plan).map_err(Fault::Simulation)?;
        let compiled = deck::compile_simulation(
            &self.extracted[&key],
            &condition,
            &planned,
            self.pdk,
            Some(Source::Shown),
            None,
            &mut self.cache,
        )
        .map_err(Fault::Simulation)?;
        prepared_session::prepared(compiled).map_err(Fault::Simulation)
    }
}

/// The plan of a stage of `catalog`'s measurements, of the pool of
/// `identity` on `pdk`, its descriptor with its simulator's configuration,
/// after `previous`, the merged plan of the stage
/// before, whose results `results` reads, each session held to what it read
/// back by `cells`, or None for the first stage; each measurement allowed
/// `stages` stages (preparation.py's `plan_stage`). It carries the requests
/// that the stages before simulated, each once, sorted, and their sessions
/// of several; its requests are those that no earlier stage simulated; its
/// invocations are sorted by their ids, as merging writes them.
pub fn plan_stage(
    catalog: &dyn Measurement,
    identity: &str,
    pdk: &Process,
    previous: Option<&Preparation>,
    results: &mut Results,
    cells: &Cells,
    stages: u32,
) -> Result<Stage, Fault> {
    if stages < 1 {
        return Err(value_error("invalid stage capacity"));
    }
    let ids = catalog.ids();
    for id in &ids {
        let most = catalog.max_stages(id);
        if most > stages {
            return Err(value_error(format!(
                "{} requires {most} stages; BUILD allocates {stages}",
                catalog.named(id)
            )));
        }
    }
    let old = match previous {
        Some(previous) => validate(previous, identity, &ids, false)?,
        None => BTreeMap::new(),
    };
    let seen: [BTreeSet<String>; 2] = match previous {
        Some(previous) => [
            previous.seen_requests.iter().cloned().collect(),
            previous.seen_mismatch_requests.iter().cloned().collect(),
        ],
        None => Default::default(),
    };
    let mut stage = Stage {
        plan: Preparation {
            identity: identity.to_string(),
            seen_requests: seen[0].iter().cloned().collect(),
            seen_mismatch_requests: seen[1].iter().cloned().collect(),
            // Carried on, so that the stages after read the requests that
            // sessions of several simulated.
            combined: previous.map_or_else(Vec::new, |previous| previous.combined.clone()),
            ..Default::default()
        },
        requests: BTreeMap::new(),
    };
    let mut compiler = Compiler {
        pdk,
        extracted: HashMap::new(),
        cache: SpiceCache::new(),
    };
    for id in &ids {
        let (mut invocation, simulations) = match old.get(id.as_str()) {
            None => {
                let mut invocation = PreparedInvocation {
                    id: id.clone(),
                    stages: 1,
                    ..Default::default()
                };
                let simulations = match catalog.start(id)? {
                    Start::Once(simulations) => {
                        invocation.complete = true;
                        simulations
                    }
                    Start::Step { simulations, state } => {
                        invocation.state = MessageField::some(workflow(catalog.type_name(), state));
                        simulations
                    }
                };
                (invocation, simulations)
            }
            Some(&found) if found.complete => {
                stage.plan.invocations.push(found.clone());
                continue;
            }
            Some(&found) => {
                let mut invocation = found.clone();
                let sessions = data_of(&invocation, results, cells, &catalog.named(id))?;
                let state = invocation.state.as_option().cloned().unwrap_or_default();
                match catalog.advance(id, &state, sessions)? {
                    Next::Done { state } => {
                        invocation.state = MessageField::some(workflow(catalog.type_name(), state));
                        invocation.complete = true;
                        stage.plan.invocations.push(invocation);
                        continue;
                    }
                    Next::Step { simulations, state } => {
                        let most = catalog.max_stages(id);
                        if invocation.stages >= most {
                            return Err(value_error(format!(
                                "{} exceeded its {most} stage budget",
                                catalog.named(id)
                            )));
                        }
                        invocation.stages += 1;
                        invocation.state = MessageField::some(workflow(catalog.type_name(), state));
                        invocation.sessions.clear();
                        (invocation, simulations)
                    }
                }
            }
        };
        if simulations.is_empty() {
            return Err(value_error(format!(
                "{}: a measurement step must request simulations",
                catalog.named(id)
            )));
        }
        for simulation in &simulations {
            let found = compiler.compile(simulation)?;
            let session = found.session;
            if !seen[usize::from(session.mismatch_models)].contains(&session.digest) {
                stage
                    .requests
                    .insert(session.digest.clone(), found.request.encode_to_vec());
            }
            invocation.sessions.push(session);
            // Kept across the stages, which replace `sessions`.
            if let Some(stressed) = found.stressed {
                invocation.stressed.push(stressed);
            }
        }
        stage.plan.invocations.push(invocation);
    }
    stage.plan.invocations.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(stage)
}

/// Writes `requests` in the directory `directory`, each `<digest>.binpb`,
/// the directory made where it isn't.
pub fn write_requests(requests: &BTreeMap<String, Vec<u8>>, directory: &Path) -> Result<(), Fault> {
    std::fs::create_dir_all(directory)
        .map_err(|e| Fault::Io(format!("{}: {e}", directory.display())))?;
    for (digest, bytes) in requests {
        let path = directory.join(format!("{digest}.binpb"));
        std::fs::write(&path, bytes).map_err(|e| Fault::Io(format!("{}: {e}", path.display())))?;
    }
    Ok(())
}

/// `plan`, a pool's last stage's, refused in `exceeded`'s words where a
/// measurement of it isn't complete or the directory of its requests,
/// `requests`, holds one, which no stage would simulate (the planners'
/// `--simulation-final`).
pub fn last_stage(plan: &Preparation, requests: &Path, exceeded: &str) -> Result<(), Fault> {
    let written = std::fs::read_dir(requests)
        .map_err(|e| Fault::Io(format!("{}: {e}", requests.display())))?
        .next()
        .is_some();
    if written || plan.invocations.iter().any(|i| !i.complete) {
        return Err(value_error(exceeded));
    }
    Ok(())
}

#[cfg(test)]
#[path = "prepared_tests.rs"]
mod tests;
