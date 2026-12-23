// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Batch compile library for the ngspice simulator (`proposals/done/pdk_packages.md`,
//! "The compile program's batch interface", "The index", and "The request's
//! table, and the renaming").
//!
//! Lowers a stage's `StageSimulations` via `sim_compile`, keys members by
//! today's `session.proto` request SHA-256 and model set (`ordinary` /
//! `mismatch`), reuses earlier-stage members from `CompileState`, groups fresh
//! members per set via `preparation_merge::{key, sessions, combined_request}`
//! in today's order, and emits:
//! - the stage index (`ledare.sim.Compiled`),
//! - the next cross-stage state (`ledare.toolbox.ngspice.CompileState`),
//! - each fresh session's request (`ledare.toolbox.ngspice.SessionRequest`),
//!   carrying per-role vector `Table`s, `ListedDevice`s, `ReadBack`
//!   expectations, and the sequence of its deck's analyses and captures
//!   (`sequence`), named by the SHA-256 of its deterministic bytes,
//! - empty `.arrow` plot markers `<plots>/<session>/<file>.arrow`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use compile_rust_proto::ledare::sim as compile;
use estimate_part_rust_proto::ledare::{EstimatePart, estimate_part};
use index_rust_proto::ledare::sim::{Bindings, Compiled, Covered, Located, Member, Outputs};
use lowered_proto::ledare::toolbox::ngspice::{
    LoweredOutput as LegacyProstOutput, LoweredRequest as LegacyProstRequest,
};
use lowered_rust_proto::ledare::toolbox::ngspice::LoweredRequest as LegacyBuffaRequest;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    Coefficients as ProtoCoefficients, Output as NgspiceOutput, ReadBack as ProtoReadBack,
    SessionRequest as NgspiceSessionRequest, Table, output as ngspice_output,
};
use result_rust_proto::ledare::sim::{Count, Record, Values};
use sha2::{Digest as _, Sha256};
use sim_compile::adapt::{self, Analysis, ExtractedFixture};
use sim_compile::deck;
use sim_compile::meters;
use sim_compile::mismatch::Estimated;
use sim_compile::process::Process;
use sim_compile::readback;
use sim_compile::spice_writer::SpiceCache;
use sim_names::Role;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulatorConfig;
use simulations_rust_proto::ledare::sim::StageSimulations;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use state_rust_proto::ledare::toolbox::ngspice::{CompileState, LocatedMember};

pub mod bindings;
pub mod deck_tables;
pub mod sequence;

use bindings::{build_bindings, decode_kept, validate_kept};
use deck_tables::DeckModel;

/// The ordinary models' set name.
pub const SET_ORDINARY: &str = "ordinary";

/// The mismatch models' set name.
pub const SET_MISMATCH: &str = "mismatch";

/// The ngspice simulator's model sets, in canonical order.
pub const SETS: [&str; 2] = [SET_ORDINARY, SET_MISMATCH];

/// The name of the whole-netlist stress read-back record.
pub const WHOLE_RECORD_NAME: &str = "read_back";

/// Why batch compilation failed, classified by exit code
/// (`proposals/done/pdk_packages.md`, "What fails it, and how it exits"):
/// - [`BatchError::Compile`] -> exit 1 (simulation compilation / data error)
/// - [`BatchError::Usage`] -> exit 2 (CLI / interface / bad file / unknown set)
/// - [`BatchError::Io`] -> exit 4 (I/O error reading or writing files)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchError {
    Compile(Vec<String>),
    Usage(String),
    Io(String),
}

impl BatchError {
    /// Process exit status for this failure class.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Compile(_) => 1,
            Self::Usage(_) => 2,
            Self::Io(_) => 4,
        }
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compile(lines) => {
                for (i, line) in lines.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    f.write_str(line)?;
                }
                Ok(())
            }
            Self::Usage(msg) | Self::Io(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for BatchError {}

/// Whether `name` is a valid simulator model set identifier (`[a-z][a-z0-9]*`).
#[must_use]
pub fn is_valid_set_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase() && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// PDK-supplied simulator configuration loaded from `PdkInfo`'s files.
#[derive(Clone, Debug)]
pub struct PdkConfig {
    pub pdk: Pdk,
    pub simulation: SimulatorConfig,
    /// The PDK's cards' facts, how its devices are written as SPICE cards
    /// (`--spice-card-format`), which the configuration holds none of.
    pub cards: CardFormat,
    pub cell_devices: HashMap<String, Vec<String>>,
    pub facts: Option<SimulatorFacts>,
    pub estimates: Vec<EstimatePart>,
}

/// Complete in-memory outputs of compiling one stage, ready to write to disk
/// (deterministic function of inputs alone, independent of directory paths).
#[derive(Clone, Debug)]
pub struct StageOutput {
    pub compiled: Compiled,
    pub next_state: CompileState,
    /// Per model set (`"ordinary"`, `"mismatch"`): `session_sha256 -> encoded
    /// `ledare.toolbox.ngspice.SessionRequest` bytes`.
    pub requests: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    /// Per session SHA-256 that writes at least one plot: set of `<file>.arrow`
    /// marker names.
    pub plots: BTreeMap<String, BTreeSet<String>>,
}

/// Compiles one stage in memory without touching the filesystem.
///
/// Validates all configuration, state, and interface invariants upfront (exit
/// 2), lowers every simulation collecting all per-simulation failures (exit 1),
/// groups fresh members per set via `preparation_merge`, and builds the stage
/// index, next state, new-format session requests, and plot marker list.
pub fn compile_stage(
    config: &PdkConfig,
    stage_sims: &StageSimulations,
    stage: u32,
    prev_state: Option<&CompileState>,
) -> Result<StageOutput, BatchError> {
    // 1. Validate PDK config consistency (exit 2).
    if let Some(facts) = &config.facts {
        let expected_samples = match config.simulation.monte_carlo_session {
            0 => 1u32,
            n if n > 0 => n as u32,
            other => {
                return Err(BatchError::Usage(format!(
                    "simulation.monte_carlo_session is negative: {other}"
                )));
            }
        };
        if facts.samples != expected_samples {
            return Err(BatchError::Usage(format!(
                "simulator facts samples ({}) disagrees with simulation.monte_carlo_session ({expected_samples})",
                facts.samples
            )));
        }
    }

    let mut mismatch_parts: HashMap<String, EstimatePart> = HashMap::new();
    let mut stress_parts: Vec<EstimatePart> = Vec::new();
    let mut seen_est_names: BTreeSet<String> = BTreeSet::new();
    for part in &config.estimates {
        if part.name.is_empty() {
            return Err(BatchError::Usage(
                "loaded estimate has an empty name".to_string(),
            ));
        }
        if !seen_est_names.insert(part.name.clone()) {
            return Err(BatchError::Usage(format!(
                "duplicate --estimate for {:?}",
                part.name
            )));
        }
        match &part.fills {
            Some(estimate_part::Fills::Mismatch(_)) => {
                mismatch_parts.insert(part.name.clone(), part.clone());
            }
            Some(estimate_part::Fills::Stress(_)) => {
                stress_parts.push(part.clone());
            }
            other => {
                return Err(BatchError::Usage(format!(
                    "estimate {:?} is neither mismatch nor stress ({other:?})",
                    part.name
                )));
            }
        }
    }

    let stress_map = estimates::stresses(&stress_parts);
    let mut stress_cells: Vec<ProtoCoefficients> =
        estimates::stress_cells(&config.pdk, &stress_map)
            .map_err(|err| BatchError::Usage(format!("stress estimates: {err}")))?
            .into_iter()
            .map(|(cell, _, c)| ProtoCoefficients {
                cell,
                kvth0: c.kvth0,
                ku0: c.ku0,
                wkvth0: c.wkvth0,
                wku0: c.wku0,
                reference: c.reference,
                ..Default::default()
            })
            .collect();
    stress_cells.sort_by(|a, b| a.cell.cmp(&b.cell));

    // 2. Validate --stage / --state consistency (exit 2).
    let mut prev_members: BTreeMap<(String, String), LocatedMember> = BTreeMap::new();
    if stage == 0 {
        if prev_state.is_some() {
            return Err(BatchError::Usage(
                "--state must not be passed for stage 0".to_string(),
            ));
        }
    } else {
        let Some(state) = prev_state else {
            return Err(BatchError::Usage(format!(
                "stage {stage} requires --state from stage {}",
                stage - 1
            )));
        };
        if !state.has_stage || state.last_stage != stage - 1 {
            return Err(BatchError::Usage(format!(
                "--state is for stage {} (has_stage={}), expected stage {}",
                state.last_stage,
                state.has_stage,
                stage - 1
            )));
        }
        for loc in &state.members {
            if loc.set != SET_ORDINARY && loc.set != SET_MISMATCH {
                return Err(BatchError::Usage(format!(
                    "--state contains unknown set {:?}",
                    loc.set
                )));
            }
            if loc.key.is_empty() || loc.session.is_empty() || loc.session_size == 0 {
                return Err(BatchError::Usage(format!(
                    "--state contains invalid located member ({:?}, {:?})",
                    loc.set, loc.key
                )));
            }
            if loc.stage > state.last_stage {
                return Err(BatchError::Usage(format!(
                    "--state member ({:?}, {:?}) has stage {} > last_stage {}",
                    loc.set, loc.key, loc.stage, state.last_stage
                )));
            }
            if loc.rank >= loc.session_size {
                return Err(BatchError::Usage(format!(
                    "--state member ({:?}, {:?}) has rank {} >= session_size {}",
                    loc.set, loc.key, loc.rank, loc.session_size
                )));
            }
            if loc.seeds.is_empty() || !loc.seeds.windows(2).all(|w| w[0] < w[1]) {
                return Err(BatchError::Usage(format!(
                    "--state member ({:?}, {:?}) has invalid seeds {:?} (must be non-empty and strictly increasing)",
                    loc.set, loc.key, loc.seeds
                )));
            }
            if prev_members
                .insert((loc.set.clone(), loc.key.clone()), loc.clone())
                .is_some()
            {
                return Err(BatchError::Usage(format!(
                    "--state repeats member ({:?}, {:?})",
                    loc.set, loc.key
                )));
            }
        }
    }

    // 3. Validate StageSimulations.estimates (TakenEstimate -> Estimated) (exit 2).
    // Two invocations in one stage may make different choices for the same
    // estimate name (e.g. taken vs declined, or two overrides), so `estimates`
    // may list the same name more than once; per-simulation uniqueness is
    // checked below.
    let mut taken_dealt: Vec<Estimated> = Vec::with_capacity(stage_sims.estimates.len());
    for taken in &stage_sims.estimates {
        let Some(part) = mismatch_parts.get(&taken.name) else {
            return Err(BatchError::Usage(format!(
                "simulations.estimates names {:?}, which no loaded mismatch --estimate provides",
                taken.name
            )));
        };
        let mut declined_set = BTreeSet::new();
        let mut override_map = BTreeMap::new();
        if taken.declined {
            if taken.figure.is_set() {
                return Err(BatchError::Usage(format!(
                    "simulations.estimates {:?} is both declined and overridden",
                    taken.name
                )));
            }
            declined_set.insert(taken.name.clone());
        } else if let Some(figure) = taken.figure.as_option() {
            let value = quantity::value_in(figure, estimates::OWN_MISMATCH_UNIT)
                .map_err(|err| BatchError::Usage(format!("estimate {:?}: {err}", taken.name)))?;
            override_map.insert(taken.name.clone(), value);
        }
        let dealt = estimates::dealt(
            config.cards.length_unit_m,
            std::slice::from_ref(part),
            &declined_set,
            &override_map,
        )
        .map_err(|err| BatchError::Usage(format!("estimate {:?}: {err}", taken.name)))?;
        let one = dealt
            .into_iter()
            .next()
            .expect("one estimate yields one dealt");
        taken_dealt.push(Estimated {
            name: one.name,
            cell: one.cell,
            parameter: one.parameter,
            parallel: one.parallel,
            scale: one.scale,
        });
    }

    // 4. Validate structural fields of every StageSimulation upfront (exit 2).
    let mut decoded_kept: Vec<Vec<kept_rust_proto::ledare::sim::Kept>> =
        Vec::with_capacity(stage_sims.simulations.len());
    let mut seen_sim_places: BTreeSet<(&str, u32)> = BTreeSet::new();
    for (idx, stage_sim) in stage_sims.simulations.iter().enumerate() {
        if !seen_sim_places.insert((stage_sim.invocation.as_str(), stage_sim.position)) {
            return Err(BatchError::Usage(format!(
                "simulation index {idx}: duplicate ({:?}, position {})",
                stage_sim.invocation, stage_sim.position
            )));
        }
        if (stage_sim.fixture as usize) >= stage_sims.fixtures.len() {
            return Err(BatchError::Usage(format!(
                "simulation index {idx} ({} simulation {}): fixture index {} out of bounds (have {})",
                stage_sim.invocation,
                stage_sim.position,
                stage_sim.fixture,
                stage_sims.fixtures.len()
            )));
        }
        let Some(cond_proto) = stage_sim.condition.as_option() else {
            return Err(BatchError::Usage(format!(
                "simulation index {idx} ({} simulation {}): missing condition",
                stage_sim.invocation, stage_sim.position
            )));
        };
        // The reserved `Condition.estimated`, field 11, as an older format
        // wrote it.
        if cond_proto
            .__buffa_unknown_fields
            .iter()
            .any(|field| field.number == 11)
        {
            return Err(BatchError::Usage(format!(
                "simulation index {idx} ({} simulation {}): legacy Condition.estimated is not accepted on the batch interface; use StageSimulations.estimates",
                stage_sim.invocation, stage_sim.position
            )));
        }
        let Some(sim_proto) = stage_sim.simulation.as_option() else {
            return Err(BatchError::Usage(format!(
                "simulation index {idx} ({} simulation {}): missing simulation",
                stage_sim.invocation, stage_sim.position
            )));
        };
        let kept = decode_kept(sim_proto).map_err(|err| {
            BatchError::Usage(format!(
                "simulation index {idx} ({} simulation {}): {err}",
                stage_sim.invocation, stage_sim.position
            ))
        })?;
        let mut seen_est_indices = BTreeSet::new();
        let mut seen_est_names: BTreeSet<&str> = BTreeSet::new();
        for &est_idx in &stage_sim.estimates {
            if (est_idx as usize) >= stage_sims.estimates.len() {
                return Err(BatchError::Usage(format!(
                    "simulation index {idx} ({} simulation {}): estimate index {est_idx} out of bounds (have {})",
                    stage_sim.invocation,
                    stage_sim.position,
                    stage_sims.estimates.len()
                )));
            }
            if !seen_est_indices.insert(est_idx) {
                return Err(BatchError::Usage(format!(
                    "simulation index {idx} ({} simulation {}): duplicate estimate index {est_idx}",
                    stage_sim.invocation, stage_sim.position
                )));
            }
            let est_name = stage_sims.estimates[est_idx as usize].name.as_str();
            if !seen_est_names.insert(est_name) {
                return Err(BatchError::Usage(format!(
                    "simulation index {idx} ({} simulation {}): duplicate estimate {est_name:?}",
                    stage_sim.invocation, stage_sim.position
                )));
            }
        }
        decoded_kept.push(kept);
    }

    // 5. Lower every simulation, collecting EVERY per-simulation compile error.
    let process = Process::new(
        config.pdk.clone(),
        config.simulation.clone(),
        config.cards.clone(),
    );
    let mut fixture_cache: HashMap<usize, Result<ExtractedFixture, String>> = HashMap::new();
    // The keys whose tables and listed devices were checked, and the last
    // deck parsed, for the bindings of the simulations of its key that
    // follow it. A parsed deck of an extracted block, and its tables of
    // every vector that it saves, are many times its text, so none is kept
    // of every request: a session's are made again of its own deck.
    let mut checked_decks: HashSet<String> = HashSet::new();
    let mut last_deck: Option<(String, DeckModel)> = None;
    let mut spice_cache = SpiceCache::new();
    let mut compile_errors: Vec<String> = Vec::new();

    struct LoweredSim {
        invocation: String,
        position: u32,
        set: &'static str,
        key: String,
        seed: u32,
        seeds: Vec<u32>,
        analyses: Vec<Analysis>,
        /// Whether it breaks a loop, its analysis run twice.
        broken: bool,
        request: LegacyBuffaRequest,
        shared: usize,
        seams: Vec<usize>,
        estimates: Vec<String>,
        added: Vec<String>,
        read_back: String,
        mosfets: usize,
        fingers: usize,
        stressed: Vec<sim_compile::stress::Stressed>,
        /// The tokens of its capture's own `save` lines, the nets inside
        /// instances that it saves beside its analyses' vectors
        /// (`DeckModel::capture_saves`).
        capture_saves: Vec<String>,
        /// Its bindings' position in `bindings_list`.
        bindings: u32,
    }

    // Each distinct simulation's bindings once, in the order of the
    // simulations that first have them, as the index holds them: a stage's
    // simulations of one extracted fixture share bindings of every card of
    // its extraction, which a copy a simulation would hold many times over.
    let mut bindings_list: Vec<Bindings> = Vec::new();
    let mut bindings_index: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut lowered_sims: Vec<LoweredSim> = Vec::with_capacity(stage_sims.simulations.len());
    for (idx, stage_sim) in stage_sims.simulations.iter().enumerate() {
        let cond_proto = stage_sim.condition.as_option().expect("validated");
        let sim_proto = stage_sim.simulation.as_option().expect("validated");
        let kept = &decoded_kept[idx];

        let lowered_res: Result<(LoweredSim, Bindings), String> = (|| {
            let fix_idx = stage_sim.fixture as usize;
            let fixture = fixture_cache
                .entry(fix_idx)
                .or_insert_with(|| adapt::extract_fixture(&stage_sims.fixtures[fix_idx]))
                .as_ref()
                .map_err(Clone::clone)?;
            let mut condition = adapt::condition_of(cond_proto)?;
            condition.estimated = stage_sim
                .estimates
                .iter()
                .map(|&est_idx| taken_dealt[est_idx as usize].clone())
                .collect();
            let mut simulation = adapt::simulation_of(sim_proto)?;
            simulation.device_currents = !kept.is_empty();

            if simulation.analyses.is_empty() {
                return Err("a simulation needs at least one analysis".to_string());
            }

            // Compute the driven fixture once and pass it straight to
            // `deck::lowered` (avoiding running `adapt::driven` twice).
            // Validate `kept` against the driven fixture first so a bad
            // quantity or non-MOSFET is reported directly rather than masked.
            let sim_cfg = condition.simulator_config(&process)?;
            // Before everything that edits or reads the fixture, so that all
            // of it is of the circuit that is simulated.
            let fixture =
                sim_compile::ablation::ablated(fixture, condition.wiring_ablation.as_ref())?;
            let fixture = fixture.as_ref();
            // A mask's paths name what the stage's fixture has, before a
            // drive, a break or a meter edits it: a source that one adds is
            // the compiler's (mask.rs, `check`).
            if let Some(mask) = &sim_cfg.mismatch_mask {
                sim_compile::mask::check(mask, fixture)?;
            }
            let driven_fixture = adapt::driven(fixture, &simulation.drives)?;
            // A break edits the driven fixture's copy, its probe in the
            // testbench (adapt.rs, `broken`).
            let (driven_fixture, probe) = match &simulation.broken {
                Some(terminal) => {
                    let (found, probe) = adapt::broken(&driven_fixture, terminal)?;
                    (found, Some(probe))
                }
                None => (driven_fixture, None),
            };
            // Its readings, each resolved to the nodes that it reads, on the
            // fixture as it is written, before a look's meters rename the
            // copies that they edit; the deck saves each among a look's saves
            // and the index binds it (readings.rs). A refusal of one is
            // reported after `kept`'s, as before.
            let readings = sim_compile::readings::resolved(
                &driven_fixture,
                &simulation.readings,
                Some(&process),
            );
            // A look's meters edit it too, their sources in the testbench
            // (meters.rs, `metered`); a simulation that breaks a loop meters
            // none (adapt.rs, `simulation_of`), and none of a threshold
            // gradient meters (`gradient_refused`).
            meters::gradient_refused(&simulation.meters, sim_cfg.gradient.as_ref())?;
            let (driven_fixture, meters) = if simulation.meters.is_empty() {
                (driven_fixture, None)
            } else {
                let (found, meters) = meters::metered(&driven_fixture, &simulation.meters)?;
                (found, Some(meters))
            };
            validate_kept(&driven_fixture, kept, &process)?;
            let readings = readings?;
            sim_compile::readings::check_unsaved_nets(&readings, &simulation.unsaved_nets)?;
            let saving = sim_compile::readings::saving(&simulation.saves, &readings);

            let mut seeds = sim_cfg.seeds()?;
            seeds.sort_unstable();
            seeds.dedup();

            let lowered = deck::lowered_metered(
                &driven_fixture,
                &sim_cfg,
                &simulation.analyses,
                (&simulation.probes, &saving, &simulation.unsaved_nets),
                probe.as_ref(),
                meters.as_ref(),
                simulation.device_currents,
                Some(&process),
                Some(readback::Source::Shown),
                Some(&config.cell_devices),
                &mut spice_cache,
            )?;
            let mut lowered = lowered;
            // Held until the stage's sessions are merged: its deck at its
            // length, not the capacity that writing it grew.
            lowered.request.deck.shrink_to_fit();
            let key = deck::request_digest(&lowered.request);
            let mut stressed = lowered.stressed;
            stressed.sort_by(|a, b| a.module.cmp(&b.module));
            for found in &mut stressed {
                found.scales.sort_by(f64::total_cmp);
            }

            if last_deck.as_ref().is_none_or(|(last, _)| *last != key) {
                last_deck = Some((
                    key.clone(),
                    DeckModel::parse(&lowered.request.deck, &config.pdk, &config.cell_devices)?,
                ));
            }
            let deck_model = &last_deck.as_ref().expect("the deck just parsed").1;
            if !checked_decks.contains(&key) {
                // Validate the member's own tables and listed devices now so
                // any collision reports this simulation's invocation/position.
                let prost_req = buffa_to_prost(&lowered.request);
                let (_, roles) = classify_outputs(&prost_req.outputs)
                    .map_err(|err| format!("classify outputs: {err}"))?;
                for role in roles {
                    deck_model.table_for(role)?;
                }
                deck_model.listed_devices()?;
                checked_decks.insert(key.clone());
            }

            let capture_saves = deck_model.capture_saves().to_vec();
            let sim_bindings = build_bindings(
                &driven_fixture,
                &simulation,
                probe.as_ref(),
                meters.as_ref(),
                &readings,
                kept,
                sim_cfg.gradient.as_ref(),
                deck_model,
                &process,
                &config.cell_devices,
            )?;

            let set = if sim_cfg.mismatch_models {
                SET_MISMATCH
            } else {
                SET_ORDINARY
            };

            Ok((
                LoweredSim {
                    invocation: stage_sim.invocation.clone(),
                    position: stage_sim.position,
                    set,
                    key,
                    seed: condition.sample,
                    seeds,
                    analyses: simulation.analyses,
                    broken: probe.is_some(),
                    request: lowered.request,
                    shared: lowered.shared,
                    seams: lowered.seams,
                    estimates: lowered.estimates,
                    added: lowered.added,
                    read_back: lowered.read_back,
                    mosfets: lowered.mosfets,
                    fingers: lowered.fingers,
                    stressed,
                    capture_saves,
                    bindings: 0,
                },
                sim_bindings,
            ))
        })();

        match lowered_res {
            Ok((mut item, found)) => {
                let encoded = found.encode_to_vec();
                item.bindings = match bindings_index.get(&encoded) {
                    Some(&pos) => pos,
                    None => {
                        let pos = u32::try_from(bindings_list.len())
                            .expect("a stage's bindings fit in u32");
                        bindings_index.insert(encoded, pos);
                        bindings_list.push(found);
                        pos
                    }
                };
                lowered_sims.push(item);
            }
            Err(err) => {
                compile_errors.push(format!(
                    "{} simulation {}: {err}",
                    stage_sim.invocation, stage_sim.position
                ));
            }
        }
    }

    if !compile_errors.is_empty() {
        return Err(BatchError::Compile(compile_errors));
    }

    // 6. Collect distinct `(set, key)` members in order of first simulation and
    // separate reused earlier-stage members from fresh members.
    struct FreshMemberInfo {
        prost_req: LegacyProstRequest,
        shared: u32,
        seams: Vec<u32>,
        seeds: Vec<u32>,
        has_read_back: bool,
        read_back_source: String,
        mosfets: u32,
        fingers: u32,
        netlisted: Option<NetlistedSummary>,
        scales: Vec<f64>,
        capture_saves: Vec<String>,
    }

    let mut stage_member_order: Vec<(String, String)> = Vec::new();
    let mut stage_member_index: HashMap<(String, String), u32> = HashMap::new();
    let mut member_sims: HashMap<(String, String), Vec<(String, u32)>> = HashMap::new();
    let mut fresh_info: HashMap<(String, String), FreshMemberInfo> = HashMap::new();

    for item in &mut lowered_sims {
        // Its request is the merge's to hold, once, as `prost_req`.
        let request = std::mem::take(&mut item.request);
        let mk = (item.set.to_string(), item.key.clone());
        member_sims
            .entry(mk.clone())
            .or_default()
            .push((item.invocation.clone(), item.position));
        if !stage_member_index.contains_key(&mk) {
            let pos = stage_member_order.len() as u32;
            stage_member_index.insert(mk.clone(), pos);
            stage_member_order.push(mk.clone());
        }
        if prev_members.contains_key(&mk) {
            continue;
        }
        let shared = u32::try_from(item.shared).map_err(|_| {
            BatchError::Usage(format!(
                "member {}: shared length {} exceeds u32",
                item.key, item.shared
            ))
        })?;
        let seams: Vec<u32> = item
            .seams
            .iter()
            .map(|&s| {
                u32::try_from(s).map_err(|_| {
                    BatchError::Usage(format!("member {}: seam {s} exceeds u32", item.key))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mosfets = u32::try_from(item.mosfets).map_err(|_| {
            BatchError::Usage(format!(
                "member {}: mosfets {} exceeds u32",
                item.key, item.mosfets
            ))
        })?;
        let fingers = u32::try_from(item.fingers).map_err(|_| {
            BatchError::Usage(format!(
                "member {}: fingers {} exceeds u32",
                item.key, item.fingers
            ))
        })?;

        if let Some(existing) = fresh_info.get(&mk) {
            if existing.shared != shared || existing.seams != seams {
                return Err(BatchError::Usage(format!(
                    "sessions of {} share different lines",
                    item.key
                )));
            }
            continue;
        }

        let prost_req = buffa_to_prost(&request);
        drop(request);
        let (netlisted, scales) = summarize_stressed(&item.stressed);
        let has_read_back = !item.read_back.is_empty();
        if has_read_back && stress_cells.is_empty() {
            return Err(BatchError::Usage(format!(
                "member {} requires stress read-back, but no stress estimate coefficients were given via --estimate",
                item.key
            )));
        }
        fresh_info.insert(
            mk,
            FreshMemberInfo {
                prost_req,
                shared,
                seams,
                seeds: item.seeds.clone(),
                has_read_back,
                read_back_source: item.read_back.clone(),
                mosfets,
                fingers,
                netlisted,
                scales,
                capture_saves: std::mem::take(&mut item.capture_saves),
            },
        );
    }

    // 7. Group fresh members per set with `preparation_merge::{key, sessions,
    // combined_request}` and build new-format `SessionRequest`s + markers.
    let mut located_all: BTreeMap<(String, String), LocatedMember> = prev_members;
    let mut requests_out: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for set in SETS {
        requests_out.insert(set.to_string(), BTreeMap::new());
    }
    let mut plots_out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut merged_compile_errors: Vec<String> = Vec::new();

    for set in SETS {
        let mut merge_keys: BTreeMap<String, Option<String>> = BTreeMap::new();
        for ((m_set, m_key), info) in &fresh_info {
            if m_set != set {
                continue;
            }
            let k = preparation_merge::key(&info.prost_req, info.shared, &info.seams)
                .map_err(|err| BatchError::Usage(format!("merge key for {m_key}: {err}")))?;
            merge_keys.insert(m_key.clone(), k);
        }

        let groups = preparation_merge::sessions(&merge_keys);
        for group in groups {
            let (session_prost, shared_outputs, session_read_back) = if group.len() == 1 {
                let info = &fresh_info[&(set.to_string(), group[0].clone())];
                let rb = if info.has_read_back {
                    Some(ProtoReadBack {
                        scales: info.scales.clone(),
                        cells: stress_cells.clone(),
                        mosfets: info.mosfets,
                        fingers: info.fingers,
                        whole: WHOLE_RECORD_NAME.to_string(),
                        ..Default::default()
                    })
                } else {
                    None
                };
                (info.prost_req.clone(), Vec::new(), rb)
            } else {
                let first = &fresh_info[&(set.to_string(), group[0].clone())];
                let mut merge_members: Vec<preparation_merge::Member> =
                    Vec::with_capacity(group.len());
                for m_key in &group {
                    let info = &fresh_info[&(set.to_string(), m_key.clone())];
                    if info.read_back_source != first.read_back_source
                        || info.mosfets != first.mosfets
                        || info.fingers != first.fingers
                        || info.scales != first.scales
                    {
                        return Err(BatchError::Usage(format!(
                            "merged members {} and {} disagree on read-back expectations",
                            group[0], m_key
                        )));
                    }
                    merge_members.push((info.prost_req.clone(), info.shared, info.seams.clone()));
                }
                let (combined, mut shared_outs) =
                    preparation_merge::combined_request(&merge_members).map_err(|err| {
                        BatchError::Usage(format!("combining session for set {set:?}: {err}"))
                    })?;
                shared_outs.sort();
                let rb = if first.has_read_back {
                    Some(ProtoReadBack {
                        scales: first.scales.clone(),
                        cells: stress_cells.clone(),
                        mosfets: first.mosfets,
                        fingers: first.fingers,
                        whole: WHOLE_RECORD_NAME.to_string(),
                        ..Default::default()
                    })
                } else {
                    None
                };
                (combined, shared_outs, rb)
            };

            struct BuiltSession {
                outputs: Vec<NgspiceOutput>,
                tables: Vec<Table>,
                listed_devices: Vec<request_rust_proto::ledare::toolbox::ngspice::ListedDevice>,
                sequence: sequence::Sequence,
            }
            let built: Result<BuiltSession, String> = (|| {
                let (mut outputs, roles) = classify_outputs(&session_prost.outputs)?;
                // Of its own deck, parsed and dropped once its tables are made.
                let session_model =
                    DeckModel::parse(&session_prost.deck, &config.pdk, &config.cell_devices)?;
                let mut tables: Vec<Table> = Vec::with_capacity(roles.len());
                for &role in &roles {
                    tables.push(session_model.table_for(role)?);
                }
                if group.len() > 1
                    && let Some(at) = roles.iter().position(|&role| role == Role::Capture)
                {
                    let saves: Vec<&[String]> = group
                        .iter()
                        .map(|m_key| {
                            fresh_info[&(set.to_string(), m_key.clone())]
                                .capture_saves
                                .as_slice()
                        })
                        .collect();
                    member_capture_tables(&session_model, &saves, at, &mut tables, &mut outputs)?;
                }
                let listed_devices = session_model.listed_devices()?;
                // The deck's analyses as it runs them, and its captures,
                // to which the solve program binds ngspice's statements.
                let sequence = sequence::sequence(&session_prost.deck, &outputs)?;
                Ok(BuiltSession {
                    outputs,
                    tables,
                    listed_devices,
                    sequence,
                })
            })();

            let BuiltSession {
                outputs,
                tables,
                listed_devices,
                sequence,
            } = match built {
                Ok(v) => v,
                Err(err) => {
                    for m_key in &group {
                        if let Some(sims) = member_sims.get(&(set.to_string(), m_key.clone())) {
                            for (inv, pos) in sims {
                                merged_compile_errors
                                    .push(format!("{inv} simulation {pos}: {err}"));
                            }
                        }
                    }
                    continue;
                }
            };

            let ngspice_req = NgspiceSessionRequest {
                deck: session_prost.deck,
                spiceinit: session_prost.spiceinit,
                outputs: outputs.clone(),
                tables,
                devices: listed_devices,
                read_back: session_read_back.map_or_else(MessageField::none, MessageField::some),
                analyses: sequence.analyses,
                captures: sequence.captures,
                ..Default::default()
            };
            let encoded = ngspice_req.encode_to_vec();
            let session_sha = sha256_hex(&encoded);

            let set_map = requests_out.get_mut(set).expect("set present");
            if let Some(prev_bytes) = set_map.get(&session_sha) {
                if *prev_bytes != encoded {
                    return Err(BatchError::Usage(format!(
                        "session request SHA-256 collision on {session_sha}"
                    )));
                }
            } else {
                set_map.insert(session_sha.clone(), encoded);
            }

            let plot_files: BTreeSet<String> = outputs
                .iter()
                .filter(|out| out.kind.as_known() == Some(ngspice_output::Kind::PLOT))
                .map(|out| out.result.clone())
                .collect();
            if !plot_files.is_empty() {
                let entry = plots_out.entry(session_sha.clone()).or_default();
                entry.extend(plot_files);
            }

            let session_size = group.len() as u32;
            for (rank, m_key) in group.into_iter().enumerate() {
                let info = &fresh_info[&(set.to_string(), m_key.clone())];
                let (has_netlisted, net_instances, net_scaled, net_scales) = match &info.netlisted {
                    Some(net) => (true, net.instances, net.scaled, net.scales.clone()),
                    None => (false, 0, 0, Vec::new()),
                };
                located_all.insert(
                    (set.to_string(), m_key.clone()),
                    LocatedMember {
                        set: set.to_string(),
                        key: m_key,
                        stage,
                        session: session_sha.clone(),
                        rank: rank as u32,
                        session_size,
                        shared_outputs: shared_outputs.clone(),
                        seeds: info.seeds.clone(),
                        has_read_back: info.has_read_back,
                        has_netlisted,
                        netlisted_instances: net_instances,
                        netlisted_scaled: net_scaled,
                        netlisted_scales: net_scales,
                        ..Default::default()
                    },
                );
            }
        }
    }

    if !merged_compile_errors.is_empty() {
        return Err(BatchError::Compile(merged_compile_errors));
    }

    // 8. Build `Compiled` index (members in first-simulation order, bindings
    // deduplicated in first-simulation order, simulations in input order).
    let members: Vec<Member> = stage_member_order
        .iter()
        .map(|mk| member_from_located(&located_all[mk]))
        .collect();

    drop(bindings_index);
    let mut simulations: Vec<Located> = Vec::with_capacity(lowered_sims.len());

    for item in lowered_sims {
        let mk = (item.set.to_string(), item.key.clone());
        let member_pos = stage_member_index[&mk];
        let loc = &located_all[&mk];
        let bindings_pos = item.bindings;

        let outputs = outputs_for_simulation(loc, item.seed, &item.analyses, item.broken);
        simulations.push(Located {
            member: member_pos,
            seed: item.seed,
            outputs: MessageField::some(outputs),
            estimates: item.estimates,
            added: item.added,
            bindings: bindings_pos,
            ..Default::default()
        });
    }

    let compiled = Compiled {
        stage,
        members,
        simulations,
        bindings: bindings_list,
        ..Default::default()
    };

    // `located_all` is a BTreeMap keyed by `(set, key)`, so values are sorted
    // deterministically by `(set, key)`.
    let next_state = CompileState {
        has_stage: true,
        last_stage: stage,
        members: located_all.into_values().collect(),
        ..Default::default()
    };

    Ok(StageOutput {
        compiled,
        next_state,
        requests: requests_out,
        plots: plots_out,
    })
}

/// Writes all outputs of [`compile_stage`] to disk, creating every requested
/// directory even when empty. Any filesystem error is returned as
/// [`BatchError::Io`] (exit 4).
pub fn write_stage_output(
    output: &StageOutput,
    compiled_path: &Path,
    next_state_path: &Path,
    request_dirs: &BTreeMap<String, PathBuf>,
    plots_dir: &Path,
) -> Result<(), BatchError> {
    for set in output.requests.keys() {
        if !request_dirs.contains_key(set) {
            return Err(BatchError::Usage(format!(
                "missing --requests directory for set {set:?}"
            )));
        }
    }

    for dir in request_dirs.values() {
        create_dir(dir)?;
    }
    create_dir(plots_dir)?;

    for (set, sessions) in &output.requests {
        let dir = &request_dirs[set];
        for (session, bytes) in sessions {
            let target = dir.join(format!("{session}.binpb"));
            write_bytes(&target, bytes)?;
        }
    }

    for (session, plot_files) in &output.plots {
        let session_dir = plots_dir.join(session);
        create_dir(&session_dir)?;
        for file in plot_files {
            let marker = session_dir.join(file);
            write_bytes(&marker, b"")?;
        }
    }

    if let Some(parent) = compiled_path.parent()
        && !parent.as_os_str().is_empty()
    {
        create_dir(parent)?;
    }
    write_bytes(compiled_path, &output.compiled.encode_to_vec())?;

    if let Some(parent) = next_state_path.parent()
        && !parent.as_os_str().is_empty()
    {
        create_dir(parent)?;
    }
    write_bytes(next_state_path, &output.next_state.encode_to_vec())?;

    Ok(())
}

/// A session of several members' capture tables, of `session`, its deck's
/// model, where the members' captures save `saves`, each its own nets inside
/// instances, by its rank: where each member's capture's table is the
/// session's of every member's saves, at `tables[at]`, they keep it, so that
/// a session whose members save alike has one capture table, as it did; else
/// each member's capture is renamed by its own (`DeckModel::capture_table_of`),
/// the first member's at `at` and each other one that differs after the
/// roles' tables, the same table once, and each capture plot of `outputs`,
/// its member's by its `m<rank>_` prefix, names its member's. A member's
/// capture deletes its own saves after it (`deck::captured`), so its plot
/// holds its own nets inside instances and none of another member's, which a
/// table of every member's would name and its plot lack.
fn member_capture_tables(
    session: &DeckModel,
    saves: &[&[String]],
    at: usize,
    tables: &mut Vec<Table>,
    outputs: &mut [NgspiceOutput],
) -> Result<(), String> {
    let mut own: Vec<Table> = Vec::with_capacity(saves.len());
    for member in saves {
        own.push(session.capture_table_of(member)?);
    }
    if own.iter().all(|table| *table == tables[at]) {
        return Ok(());
    }
    let mut placed: Vec<u32> = Vec::with_capacity(own.len());
    for (rank, table) in own.into_iter().enumerate() {
        if rank == 0 {
            tables[at] = table;
            placed.push(at as u32);
            continue;
        }
        // A capture's table, which names its mark of no operating point,
        // is no other role's.
        let index = match tables.iter().position(|found| *found == table) {
            Some(index) => index,
            None => {
                tables.push(table);
                tables.len() - 1
            }
        };
        placed.push(index as u32);
    }
    let capture = Role::Capture.as_str();
    for output in outputs.iter_mut().filter(|output| output.role == capture) {
        let (prefix, _) = split_member_prefix(&output.name);
        let rank = prefix
            .strip_prefix('m')
            .and_then(|rest| rest.strip_suffix('_'))
            .and_then(|digits| digits.parse::<usize>().ok())
            .ok_or_else(|| format!("capture plot {:?} names no member", output.name))?;
        output.table = *placed.get(rank).ok_or_else(|| {
            format!(
                "capture plot {:?} names no member of the session's",
                output.name
            )
        })?;
    }
    Ok(())
}

fn create_dir(path: &Path) -> Result<(), BatchError> {
    fs::create_dir_all(path)
        .map_err(|err| BatchError::Io(format!("create directory {}: {err}", path.display())))
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), BatchError> {
    fs::write(path, bytes).map_err(|err| BatchError::Io(format!("write {}: {err}", path.display())))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn buffa_to_prost(req: &LegacyBuffaRequest) -> LegacyProstRequest {
    LegacyProstRequest {
        deck: req.deck.clone(),
        spiceinit: req.spiceinit.clone(),
        outputs: req
            .outputs
            .iter()
            .map(|o| LegacyProstOutput {
                name: o.name.clone(),
                plot_prefix: o.plot_prefix.clone(),
                text: o.text,
            })
            .collect(),
    }
}

fn entry_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// Splits a legacy output name into its optional `m<rank>_` prefix and base
/// filename.
fn split_member_prefix(name: &str) -> (&str, &str) {
    if let Some(rest) = name.strip_prefix('m')
        && let Some((digits, tail)) = rest.split_once('_')
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        return (&name[..1 + digits.len() + 1], tail);
    }
    ("", name)
}

/// Converts a session's legacy `session.proto` outputs into new-format
/// `ledare.toolbox.ngspice.Output` entries, returning the distinct plot roles
/// in `Role::ALL` order (matching `SessionRequest.tables`).
fn classify_outputs(
    legacy: &[LegacyProstOutput],
) -> Result<(Vec<NgspiceOutput>, Vec<Role>), String> {
    let mut roles_present: BTreeSet<Role> = BTreeSet::new();
    let mut parsed_roles: Vec<Option<Role>> = Vec::with_capacity(legacy.len());

    for out in legacy {
        if !entry_name(&out.name) {
            return Err(format!("invalid output file name {:?}", out.name));
        }
        if !out.text {
            if !out.name.ends_with(".raw") {
                return Err(format!("plot output {:?} does not end with .raw", out.name));
            }
            let (_, base) = split_member_prefix(&out.name);
            let role = if base.ends_with("_op.raw") {
                Role::Capture
            } else if base.ends_with("_noise.raw") {
                Role::NoiseTotals
            } else {
                match out.plot_prefix.as_str() {
                    "operating point" => Role::Op,
                    "dc transfer characteristic" => Role::Dc,
                    "ac analysis" => Role::Ac,
                    "transient analysis" => Role::Tran,
                    "noise spectral density curves" => Role::Noise,
                    other => {
                        return Err(format!(
                            "plot output {:?} has unrecognized plot_prefix {other:?}",
                            out.name
                        ));
                    }
                }
            };
            roles_present.insert(role);
            parsed_roles.push(Some(role));
        } else {
            parsed_roles.push(None);
        }
    }

    let ordered_roles: Vec<Role> = Role::ALL
        .into_iter()
        .filter(|r| roles_present.contains(r))
        .collect();
    let role_index: HashMap<Role, u32> = ordered_roles
        .iter()
        .enumerate()
        .map(|(i, &r)| (r, i as u32))
        .collect();

    let mut outputs = Vec::with_capacity(legacy.len());
    for (out, maybe_role) in legacy.iter().zip(parsed_roles) {
        if let Some(role) = maybe_role {
            let stem = out.name.strip_suffix(".raw").expect("checked .raw");
            outputs.push(NgspiceOutput {
                name: out.name.clone(),
                kind: EnumValue::from(ngspice_output::Kind::PLOT),
                plot_prefix: out.plot_prefix.clone(),
                role: role.as_str().to_string(),
                table: role_index[&role],
                result: format!("{stem}.arrow"),
                ..Default::default()
            });
        } else if let Some(stem) = out.name.strip_suffix("_devices.show") {
            outputs.push(NgspiceOutput {
                name: out.name.clone(),
                kind: EnumValue::from(ngspice_output::Kind::LISTING),
                result: format!("{stem}_devices"),
                ..Default::default()
            });
        } else {
            let (prefix, base) = split_member_prefix(&out.name);
            let Some(tag) = base
                .strip_prefix("stress_")
                .and_then(|rest| rest.strip_suffix(".show"))
            else {
                return Err(format!("unrecognized text output {:?}", out.name));
            };
            let (seed_str, negated) = match tag.strip_suffix('n') {
                Some(s) => (s, true),
                None => (tag, false),
            };
            if seed_str.is_empty() || !seed_str.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("invalid read-back output name {:?}", out.name));
            }
            let seed: u32 = seed_str
                .parse()
                .map_err(|_| format!("invalid seed in read-back output {:?}", out.name))?;
            outputs.push(NgspiceOutput {
                name: out.name.clone(),
                kind: EnumValue::from(ngspice_output::Kind::READ_BACK),
                seed,
                negated,
                result: format!("{prefix}read_back_{seed}"),
                ..Default::default()
            });
        }
    }

    Ok((outputs, ordered_roles))
}

fn summarize_stressed(
    stressed: &[sim_compile::stress::Stressed],
) -> (Option<NetlistedSummary>, Vec<f64>) {
    if stressed.is_empty() {
        return (None, Vec::new());
    }
    let mut instances = 0u64;
    let mut scaled = 0u64;
    let mut scales: Vec<f64> = Vec::new();
    for entry in stressed {
        instances += entry.instances as u64;
        scaled += entry.scaled as u64;
        for &scale in &entry.scales {
            if !scales.contains(&scale) {
                scales.push(scale);
            }
        }
    }
    scales.sort_by(f64::total_cmp);
    (
        Some(NetlistedSummary {
            instances,
            scaled,
            scales: scales.clone(),
        }),
        scales,
    )
}

#[derive(Clone, Debug, PartialEq)]
struct NetlistedSummary {
    instances: u64,
    scaled: u64,
    scales: Vec<f64>,
}

fn member_from_located(loc: &LocatedMember) -> Member {
    let netlisted = if loc.has_netlisted {
        let counts = vec![
            Count {
                name: "instances".to_string(),
                count: loc.netlisted_instances,
                ..Default::default()
            },
            Count {
                name: "scaled".to_string(),
                count: loc.netlisted_scaled,
                ..Default::default()
            },
        ];
        let values = if loc.netlisted_scales.is_empty() {
            Vec::new()
        } else {
            vec![Values {
                name: "scale".to_string(),
                values: loc
                    .netlisted_scales
                    .iter()
                    .map(|&value| Quantity {
                        value: Some(value),
                        unit: Some("1".to_string()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }]
        };
        MessageField::some(Record {
            counts,
            values,
            ..Default::default()
        })
    } else {
        MessageField::none()
    };

    let (whole, records) = if loc.has_read_back {
        let shared_set: BTreeSet<&str> = loc.shared_outputs.iter().map(String::as_str).collect();
        let whole = MessageField::some(Covered {
            record: WHOLE_RECORD_NAME.to_string(),
            seed: 0,
            shared: loc.session_size > 1,
            ..Default::default()
        });
        let records = loc
            .seeds
            .iter()
            .map(|&seed| {
                let own_show = format!("stress_{seed}.show");
                let shared = loc.session_size > 1 && shared_set.contains(own_show.as_str());
                let record = if shared || loc.session_size == 1 {
                    format!("read_back_{seed}")
                } else {
                    format!("m{}_read_back_{seed}", loc.rank)
                };
                Covered {
                    record,
                    seed,
                    shared,
                    ..Default::default()
                }
            })
            .collect();
        (whole, records)
    } else {
        (MessageField::none(), Vec::new())
    };

    Member {
        key: loc.key.clone(),
        set: loc.set.clone(),
        stage: loc.stage,
        session: loc.session.clone(),
        seeds: loc.seeds.clone(),
        netlisted,
        whole,
        records,
        ..Default::default()
    }
}

fn outputs_for_simulation(
    loc: &LocatedMember,
    seed: u32,
    analyses: &[Analysis],
    broken: bool,
) -> Outputs {
    let shared_set: BTreeSet<&str> = loc.shared_outputs.iter().map(String::as_str).collect();
    let prefix_for = |raw_name: &str| -> String {
        if loc.session_size == 1 || shared_set.contains(raw_name) {
            String::new()
        } else {
            format!("m{}_", loc.rank)
        }
    };

    let mut analysis_files = Vec::with_capacity(analyses.len());
    let mut noise_total_files = Vec::with_capacity(analyses.len());
    // A break's simulation runs its one analysis twice, its second run's
    // plot its shunt one's (deck.rs, `runs`).
    let mut shunt = String::new();
    for (index, analysis) in analyses.iter().enumerate() {
        let raw = format!("{seed}_{index}.raw");
        let prefix = prefix_for(&raw);
        analysis_files.push(format!("{prefix}{seed}_{index}.arrow"));
        if broken {
            let shunt_raw = format!("{seed}_{index}_shunt.raw");
            shunt = format!("{}{seed}_{index}_shunt.arrow", prefix_for(&shunt_raw));
        }
        if matches!(analysis, Analysis::Noise { .. }) {
            let noise_raw = format!("{seed}_{index}_noise.raw");
            let noise_prefix = prefix_for(&noise_raw);
            noise_total_files.push(format!("{noise_prefix}{seed}_{index}_noise.arrow"));
        } else {
            noise_total_files.push(String::new());
        }
    }

    let op_raw = format!("{seed}_op.raw");
    let capture = format!("{}{seed}_op.arrow", prefix_for(&op_raw));

    let dev_raw = format!("{seed}_devices.show");
    let devices = format!("{}{seed}_devices", prefix_for(&dev_raw));

    Outputs {
        analyses: analysis_files,
        noise_totals: noise_total_files,
        capture,
        devices,
        shunt,
        ..Default::default()
    }
}

/// Ensures `compile_rust_proto::ledare::sim::Condition` is referenced only as
/// needed while keeping module imports clean.
#[allow(dead_code)]
fn _assert_compile_condition_type(_: &compile::Condition) {}
