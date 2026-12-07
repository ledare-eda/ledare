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
//!   and its analyses, which the PDK's compile program compiles
//!   (proposals/pdk_packages.md, "The compile program's batch interface");
//! - a stage's plan and its simulations (`plan_stage`, `plan_stage`'s),
//!   written in Ledare's format (`write_simulations`), the last stage's
//!   refusal of more (`last_stage`), and a plan held to its pool
//!   (`validate`, `Catalog.validate`'s);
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
    Preparation, PreparedInvocation, PreparedSession, Simulated, StressedSession, WorkflowState,
};
use session_buffa_proto::ledare::sim::SessionResult;
use signoff_measure::extract::{Analysis, Mapped, Unreadable, session_analyses, session_plots};
use signoff_readings::{Class, Failure, Raised};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_decode::results::{Results, SessionFiles, Unread};
use spec_runner::readback::{self, Coefficients};

pub mod upb_maps;

/// A PDK as a sign-off planner plans on it: its descriptor and what
/// Ledare's planning reads of its simulator (`SimulatorFacts`), which a
/// planner holds its conditions and its samples' sessions to, where the
/// PDK's compile program compiles what it plans (proposals/pdk_packages.md,
/// "What planning reads of the simulator"). It derefs to the descriptor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub descriptor: Pdk,
    pub facts: SimulatorFacts,
}

impl Process {
    pub fn new(descriptor: Pdk, facts: SimulatorFacts) -> Process {
        Process { descriptor, facts }
    }
}

impl std::ops::Deref for Process {
    type Target = Pdk;

    fn deref(&self) -> &Pdk {
        &self.descriptor
    }
}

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
/// its analyses, the nets inside its instances that it saves and what of
/// its devices it keeps, as the PDK's compile program takes them; and
/// whether its Monte Carlo sample deals the stage's choices of the
/// simulator's estimates (`StageSimulation.estimates`), as the symmetry
/// calibration's samples of a passive unit do.
#[derive(Clone, Debug, PartialEq)]
pub struct Simulation {
    pub fixture: compile::Fixture,
    pub condition: compile::Condition,
    pub plan: compile::Simulation,
    pub deals: bool,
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

/// A stage's plan and its simulations, in Ledare's format, which the PDK's
/// compile program compiles (`--simulations`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub plan: Preparation,
    pub simulations: StageSimulations,
}

/// `state`, of a message of `type_name`, as a plan holds it.
fn workflow(type_name: &str, state: Vec<u8>) -> WorkflowState {
    WorkflowState {
        type_name: type_name.to_string(),
        payload: state,
        ..Default::default()
    }
}

/// A stage's file of simulations as it is written, each fixture once, by
/// its bytes, in the order of the simulations that first simulate it
/// (proposals/pdk_packages.md, "The simulations' format").
#[derive(Debug, Default)]
pub struct Simulations {
    file: StageSimulations,
    fixtures: HashMap<Vec<u8>, u32>,
}

impl Simulations {
    /// A stage's simulations, whose Monte Carlo samples that deal
    /// estimates deal `estimates`, the stage's choices of the simulator's
    /// estimates, in their names' order.
    pub fn new(estimates: &[TakenEstimate]) -> Simulations {
        Simulations {
            file: StageSimulations {
                estimates: estimates.to_vec(),
                ..Default::default()
            },
            fixtures: HashMap::new(),
        }
    }

    /// Adds `simulation`, at `position` among `invocation`'s simulations of
    /// the stage, and gives its position in the file.
    pub fn add(&mut self, invocation: &str, position: u32, simulation: &Simulation) -> u32 {
        let key = simulation.fixture.encode_to_vec();
        let fixture = match self.fixtures.get(&key) {
            Some(&found) => found,
            None => {
                let found = u32::try_from(self.file.fixtures.len())
                    .expect("a stage's fixtures fit in u32");
                self.file.fixtures.push(simulation.fixture.clone());
                self.fixtures.insert(key, found);
                found
            }
        };
        let estimates = if simulation.deals {
            (0..u32::try_from(self.file.estimates.len()).expect("a block's estimates fit in u32"))
                .collect()
        } else {
            Vec::new()
        };
        let at = u32::try_from(self.file.simulations.len()).expect("a stage's simulations fit in u32");
        self.file.simulations.push(StageSimulation {
            invocation: invocation.to_string(),
            position,
            fixture,
            condition: MessageField::some(simulation.condition.clone()),
            simulation: MessageField::some(simulation.plan.clone()),
            estimates,
            ..Default::default()
        });
        at
    }

    /// The file.
    pub fn file(self) -> StageSimulations {
        self.file
    }
}

/// The plan of stage `number` of `catalog`'s measurements, of the pool of
/// `identity`, after `previous`, the plan of the stage before, whose results
/// `results` reads, each session held to what it read back by `cells`, or
/// None for the first stage; each measurement allowed `stages` stages
/// (preparation.py's `plan_stage`); and its simulations, whose Monte Carlo
/// samples that deal estimates deal `estimates`, the block's choices of the
/// simulator's estimates. Its invocations are sorted by their ids, each that
/// simulates the stage with the stage and its simulations' positions in the
/// stage's file appended to its history; the simulations are in the
/// invocations' order, each invocation's in its own.
#[allow(clippy::too_many_arguments)]
pub fn plan_stage(
    catalog: &dyn Measurement,
    identity: &str,
    estimates: &[TakenEstimate],
    previous: Option<&Preparation>,
    results: &mut Results,
    cells: &Cells,
    stages: u32,
    number: u32,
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
    let mut plan = Preparation {
        identity: identity.to_string(),
        ..Default::default()
    };
    let mut planned: Vec<(PreparedInvocation, Vec<Simulation>)> = Vec::new();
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
                plan.invocations.push(found.clone());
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
                        plan.invocations.push(invocation);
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
        invocation.sessions.clear();
        planned.push((invocation, simulations));
    }
    // The stage's simulations in its invocations' order, the order of their
    // ids, as the plan holds them.
    planned.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    let mut file = Simulations::new(estimates);
    for (mut invocation, simulations) in planned {
        let mut positions = Vec::with_capacity(simulations.len());
        for (position, simulation) in simulations.iter().enumerate() {
            let position = u32::try_from(position).expect("a stage's simulations fit in u32");
            positions.push(file.add(&invocation.id, position, simulation));
        }
        invocation.history.push(Simulated {
            stage: number,
            simulations: positions,
            ..Default::default()
        });
        plan.invocations.push(invocation);
    }
    plan.invocations.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Stage {
        plan,
        simulations: file.file(),
    })
}

/// Writes `simulations`, a stage's, at `path`.
pub fn write_simulations(simulations: &StageSimulations, path: &Path) -> Result<(), Fault> {
    std::fs::write(path, simulations.encode_to_vec())
        .map_err(|e| Fault::Io(format!("{}: {e}", path.display())))
}

/// `stage`, a pool's last stage's, refused in `exceeded`'s words where a
/// measurement of its plan isn't complete or it plans a simulation, which
/// no stage would simulate (the planners' `--simulation-final`).
pub fn last_stage(stage: &Stage, exceeded: &str) -> Result<(), Fault> {
    if !stage.simulations.simulations.is_empty()
        || stage.plan.invocations.iter().any(|i| !i.complete)
    {
        return Err(value_error(exceeded));
    }
    Ok(())
}

#[cfg(test)]
#[path = "prepared_tests.rs"]
mod tests;
