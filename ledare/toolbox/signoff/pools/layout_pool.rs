// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the two pools that a check of a layout plans from its circuit share
//! (simulation.bzl's `_layout_pool`), the electromigration check's and the
//! hot carrier check's of channels, beside the stages that every sign-off
//! pool shares (the crate `signoff_prepared`):
//!
//! - what a pool is planned of, its files (`Given`), which its identity
//!   binds (`Given::identity`), the block's spec's hooks of it
//!   (`Given::hooks`) and the PDK's electromigration limits of the pool's
//!   answers (`Given::tech`);
//! - its entries, each a state's or an activity's measurement at a
//!   condition (`Entry`, `Measure`), which a pool's measurements prepare and
//!   advance (`Measuring`): its logical entries, one for each condition,
//!   and the stored entries that hold them, a group's logical entries one
//!   stored entry where the passive corner changes nothing (`Pooled`,
//!   `pooled`), which alone are planned, as a catalog of the stages'
//!   (`Catalog`);
//! - a planner's command line (`Planning`, `Flags`) and its run
//!   (`planned`, `main_of`).

use std::collections::HashMap;
use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use data_spec_rust_proto::ledare::spec::DataSpec;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimate_part_rust_proto::ledare::EstimatePart;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, WorkflowState};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::{DataSpecHooks, HooksSource, condition_proto};
use signoff_measure::identity::{PoolIdentity, digest, pool_identity};
use signoff_prepared::{
    Cells, Fault, Measurement, Next, Simulation, Start, cells, decoded, last_stage, plan_stage,
    read, value_error, write_requests,
};
use signoff_readings::{Class, Condition, Failure, Raised};
use sim_compile::process::Process;
use sim_compile::{adapt, deck};
use simulation_rust_proto::ledare::Simulation as SimulatorConfig;
use spec_decode::results::Results;
use std::collections::BTreeMap;
use tech::Tech;

/// The version of how a pool's logical entries are grouped into stored
/// ones, which its identity carries (identity.proto's `grouping`), so that
/// a plan of entries grouped otherwise, or of none, as before, is another
/// pool's: 1, the conditions that differ only in a passive corner that
/// changes nothing (`pooled`).
pub const GROUPING: u32 = 1;

/// Whether a class of the Python's is a `ValueError`, which the planners
/// take as the check's to report where they find the conditions of a use.
pub(crate) fn value_error_class(class: Class) -> bool {
    matches!(
        class,
        Class::ValueError
            | Class::PdkError
            | Class::QuantityError
            | Class::CellError
            | Class::ChannelsError
            | Class::RawFileError
            | Class::SymmetryError
            | Class::TechError
    )
}

/// What a pool of a check of a layout is planned of, its action's files:
/// the block's target, as errors name it; the PDK's descriptor, compiled,
/// with its simulator's configuration, by which the pool's decks compile;
/// the circuit that the block's layout action drew; the block's spec of
/// data's hooks, `ledare.spec.DataSpec`, none of a block without a spec;
/// its parameters and its use's requirements; the PDK's answers file of
/// the pool's programs, of the electromigration limits filled from
/// Ledare's estimates as the block takes them; the coefficients of Ledare's
/// estimates of each finger's stress (`Cells`); and how many of the use's
/// conditions it plans, all where none is given (`--max-conditions`, of a
/// fixture's recording, which simulates the first one or two). Each
/// message is kept with its bytes, as its identity binds them.
pub struct Given {
    pub block: String,
    pub pdk: Process,
    pub pdk_bytes: Vec<u8>,
    pub simulation_bytes: Vec<u8>,
    pub circuit: Package,
    pub circuit_bytes: Vec<u8>,
    pub spec: Option<(DataSpec, Vec<u8>)>,
    pub parameters: Vec<u8>,
    pub requirements: Option<Vec<u8>>,
    pub answers: DescriptorAnswers,
    pub answers_bytes: Vec<u8>,
    pub cells: Cells,
    pub max_conditions: Option<usize>,
}

/// The paths of a pool's files, as its action names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paths {
    pub block: String,
    pub pdk: String,
    pub descriptor: PathBuf,
    pub simulation: PathBuf,
    pub circuit: PathBuf,
    pub spec: Option<PathBuf>,
    pub parameters: PathBuf,
    pub requirements: Option<PathBuf>,
    pub answers: PathBuf,
    pub stress: Vec<PathBuf>,
    pub max_conditions: Option<usize>,
}

impl Given {
    /// The files that `paths` names, read and decoded: the descriptor
    /// refused where it isn't of the PDK that the action names, as pdk.py's
    /// `load` found no descriptor of that name.
    pub fn read(paths: &Paths) -> Result<Given, Fault> {
        let pdk_bytes = read(&paths.descriptor)?;
        let pdk: Pdk = decoded(&pdk_bytes)?;
        if pdk.name != paths.pdk {
            return Err(Fault::Io(signoff_pool_program::missing_descriptor(
                &paths.pdk,
            )));
        }
        let simulation_bytes = read(&paths.simulation)?;
        let simulation: SimulatorConfig = decoded(&simulation_bytes)?;
        let circuit_bytes = read(&paths.circuit)?;
        let circuit = decoded(&circuit_bytes)?;
        let spec = match &paths.spec {
            Some(path) => {
                let bytes = read(path)?;
                Some((decoded(&bytes)?, bytes))
            }
            None => None,
        };
        let requirements = match &paths.requirements {
            Some(path) => Some(read(path)?),
            None => None,
        };
        let answers_bytes = read(&paths.answers)?;
        let answers = decoded(&answers_bytes)?;
        let mut parts = Vec::with_capacity(paths.stress.len());
        for path in &paths.stress {
            parts.push(decoded::<EstimatePart>(&read(path)?)?);
        }
        let cells = if paths.stress.is_empty() {
            Cells(None)
        } else {
            Cells(Some(cells(&pdk, &parts)?))
        };
        Ok(Given {
            block: paths.block.clone(),
            pdk: Process::new(pdk, simulation),
            pdk_bytes,
            simulation_bytes,
            circuit,
            circuit_bytes,
            spec,
            parameters: read(&paths.parameters)?,
            requirements,
            answers,
            answers_bytes,
            cells,
            max_conditions: paths.max_conditions,
        })
    }

    /// The identity of the pool of `kind` that is planned of this, of the
    /// catalog `pooled` (identity.proto's `PoolIdentity`), which its every
    /// stage's plan carries, an empty pool's too: its files, the version of
    /// its grouping (`GROUPING`), how many of the use's conditions it plans,
    /// and its logical entries in their order, each with its stored entry,
    /// so that a plan is bound to the catalog that made it: one of entries
    /// made the old way, or of another logical catalog or other groups of
    /// the same stored entries' names, is refused where it is bound
    /// (prepared.rs's `validate`), at every stage and at the last.
    pub fn identity(&self, kind: pool_identity::Kind, pooled: &Pooled) -> String {
        let logical = pooled
            .logical
            .iter()
            .zip(&pooled.of)
            .map(|(entry, &stored)| {
                let condition = &entry.condition;
                pool_identity::Logical {
                    id: entry.id.clone(),
                    kind: entry.measure.kind().to_string(),
                    name: entry.measure.name().to_string(),
                    corner: condition.corner.clone(),
                    passive_corner: condition.passive_corner.clone(),
                    temperature_c: condition.temperature_c,
                    supply_scale: condition.supply_scale,
                    vdd: condition.vdd,
                    described: condition.described.clone(),
                    stored: u32::try_from(stored).expect("a pool's entries fit in u32"),
                    ..Default::default()
                }
            })
            .collect();
        digest(&PoolIdentity {
            kind: buffa::EnumValue::from(kind),
            block: self.block.clone(),
            pdk: self.pdk_bytes.clone(),
            simulation: self.simulation_bytes.clone(),
            circuit: self.circuit_bytes.clone(),
            spec: self.spec.as_ref().map(|(_, bytes)| bytes.clone()),
            parameters: self.parameters.clone(),
            requirements: self.requirements.clone(),
            answers: Some(self.answers_bytes.clone()),
            grouping: GROUPING,
            max_conditions: self.max_conditions.map(|most| most as u64),
            logical,
            ..Default::default()
        })
    }

    /// The hooks of the block's spec of data, none of a block without a
    /// spec; refused as data_spec.py's `made` refuses its class.
    pub fn hooks(&self) -> Result<Option<DataSpecHooks>, Fault> {
        let Some((spec, _)) = &self.spec else {
            return Ok(None);
        };
        Ok(Some(DataSpecHooks::new(
            spec.clone(),
            self.pdk.descriptor.clone(),
            self.circuit.clone(),
            self.parameters.clone(),
            self.requirements.clone().unwrap_or_default(),
        )?))
    }

    /// `hooks`, boxed, as a pool's measurements hold them.
    pub fn boxed_hooks(&self) -> Result<Option<Box<dyn HooksSource>>, Fault> {
        Ok(self
            .hooks()?
            .map(|found| Box::new(found) as Box<dyn HooksSource>))
    }

    /// The PDK's rules with its electromigration limits filled from the
    /// pool's answers, as the pool's planning holds a use's temperature to
    /// them (limits.py's `limited`, and `Tech`).
    pub fn tech(&self) -> Result<Tech, Fault> {
        let limits = signoff_pool_program::limited(self.pdk.descriptor.clone(), &self.answers)?;
        Tech::new(limits.pdk).map_err(|error| match signoff_readings::tech_failure(error) {
            Failure::Reported(words) => Fault::Raised(Raised::new(Class::TechError, words)),
            Failure::Raised(raised) => Fault::Raised(raised),
        })
    }

    /// The first of `conditions` that the pool plans: all of them, but the
    /// first `--max-conditions` where it is given.
    pub fn planned(&self, mut conditions: Vec<Condition>) -> Vec<Condition> {
        if let Some(most) = self.max_conditions {
            conditions.truncate(most);
        }
        conditions
    }
}

/// What an entry of a pool measures, of a DC state or an activity by its
/// name: each device's terminals at the DC state (`Terminals`, two stages,
/// simulation.py's `_DcTerminals`), over the activity's period (`Period`,
/// `_ActivityTerminals`), or each MOSFET's channel over it (`Channels`,
/// channels.py's `_ActivityChannels`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Measure {
    Terminals(String),
    Period(String),
    Channels(String),
}

impl Measure {
    /// The DC state's or the activity's name.
    pub fn name(&self) -> &str {
        match self {
            Measure::Terminals(name) | Measure::Period(name) | Measure::Channels(name) => name,
        }
    }

    /// What it measures, by a word of its own, as a pool's identity names
    /// it.
    pub fn kind(&self) -> &'static str {
        match self {
            Measure::Terminals(_) => "terminals",
            Measure::Period(_) => "period",
            Measure::Channels(_) => "channels",
        }
    }

    /// The most stages that it simulates in.
    pub fn max_stages(&self) -> u32 {
        match self {
            Measure::Terminals(_) => 2,
            Measure::Period(_) | Measure::Channels(_) => 1,
        }
    }
}

/// A logical entry of a pool, as `Catalog.for_bench` numbers its benches'
/// calls: its id, `bench/<k>`, the condition of its bench, and what it
/// measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub condition: Condition,
    pub measure: Measure,
}

/// The logical entries of a pool's benches, each bench at a condition with
/// the calls that it makes, in their order: `bench/0`, `bench/1`, ...
/// across them (`Catalog.for_bench`).
pub fn entries(benches: Vec<(Condition, Vec<Measure>)>) -> Vec<Entry> {
    let mut found = Vec::new();
    for (condition, measures) in benches {
        for measure in measures {
            found.push(Entry {
                id: format!("bench/{}", found.len()),
                condition: condition.clone(),
                measure,
            });
        }
    }
    found
}

/// A pool's catalog: its logical entries, one for each bench's call at
/// each condition of the use, in their order (`logical`, `entries`'), and
/// the stored entries that hold them, which alone are planned, simulated
/// and read. A stored entry holds a group's logical entries, the
/// conditions that differ only in their passive corner, where the passive
/// corner changes nothing (`pooled`), or one logical entry alone. Its own
/// logical entry is the first of them in the use's order, whose condition
/// it simulates at and whose id names it in words; its id is its position
/// among the stored entries, `bench/<k>` (`stored_id`), dense, as the
/// plan looks it up.
#[derive(Clone, Debug, PartialEq)]
pub struct Pooled {
    /// The logical entries, in their order.
    pub logical: Vec<Entry>,
    /// Of each logical entry, the position of the stored entry that holds
    /// it.
    pub of: Vec<usize>,
    /// Of each stored entry, the positions of the logical entries that it
    /// holds, in their order, its own first.
    pub stored: Vec<Vec<usize>>,
}

/// The id of the `k`th stored entry of a pool, `bench/<k>`.
pub fn stored_id(k: usize) -> String {
    format!("bench/{k}")
}

impl Pooled {
    /// `logical`, each logical entry a stored entry of its own, as a pool of
    /// no group holds them.
    pub fn apart(logical: Vec<Entry>) -> Pooled {
        let count = logical.len();
        Pooled {
            logical,
            of: (0..count).collect(),
            stored: (0..count).map(|k| vec![k]).collect(),
        }
    }

    /// The stored entries' ids, in their order.
    pub fn ids(&self) -> Vec<String> {
        (0..self.stored.len()).map(stored_id).collect()
    }

    /// The `k`th stored entry's own logical entry, the first that it holds.
    pub fn own(&self, k: usize) -> &Entry {
        &self.logical[self.stored[k][0]]
    }

    /// The position of the logical entry whose reading the `index`th
    /// logical entry's is: its stored entry's own, itself where it is that.
    pub fn own_of(&self, index: usize) -> usize {
        self.stored[self.of[index]][0]
    }
}

/// What of an entry its group keeps the same: what it measures and its
/// condition's every field but its passive corner, the corner, the
/// temperature and the supply, each figure by its bits.
type Grouped = (Measure, String, u64, u64, u64);

/// `entry`'s `Grouped`.
fn grouped_by(entry: &Entry) -> Grouped {
    let condition = &entry.condition;
    (
        entry.measure.clone(),
        condition.corner.clone(),
        condition.temperature_c.to_bits(),
        condition.supply_scale.to_bits(),
        condition.vdd.to_bits(),
    )
}

/// Whether every package that `simulations` submit passes the deck
/// compiler's own test of placing no PDK passive (`deck::pdk_passives`,
/// which takes a module of SPICE text, as an extracted netlist, as one
/// that may), of the package that the compiler tests: the fixture's
/// testbench, which no drive of a sign-off pool's simulations replaces. A
/// fixture without one may place one.
pub fn place_no_pdk_passive(simulations: &[Simulation]) -> bool {
    simulations.iter().all(|simulation| {
        simulation
            .fixture
            .testbench
            .as_option()
            .is_some_and(|testbench| !deck::pdk_passives(testbench))
    })
}

/// Whether the deck compiler holds `condition` to `pdk` as a condition that
/// it compiles: its MOSFET corner and its passive corner among the PDK's
/// (`deck::corner_sections`), which it looks up before it takes the typical
/// passive corner's sections for a package without a PDK passive.
pub fn held_to_pdk(condition: &Condition, pdk: &Process) -> bool {
    let Ok(found) = adapt::condition_of(&condition_proto(condition)) else {
        return false;
    };
    let Ok(config) = found.simulator_config(pdk) else {
        return false;
    };
    deck::corner_sections(pdk, &config.corner, &config.passive_corner).is_ok()
}

/// `logical`, a pool's logical entries in their order, grouped
/// (`GROUPING`): the logical entries that differ only in their condition's
/// passive corner share the stored entry of the first of them, where the
/// passive corner changes nothing, which holds where every package that the
/// entry's stages submit places no PDK passive, so that the compiler
/// simulates each at the typical passive corner whatever its condition
/// names. That is the first stage's simulations, `first`'s of the group's
/// first logical entry (`place_no_pdk_passive`); a DC state's second
/// stage's package holds copies of the first's devices and ideal sources
/// alone (transform.rs's `held_devices`), and the stages' catalog refuses
/// a group's stage that would place one (`Catalog`). And every logical
/// entry of a group is held to `pdk` as the compiler would hold its
/// condition (`held_to_pdk`), so that a passive corner that the PDK lacks
/// is refused as before.
///
/// Grouping reports nothing: where any of these checks fails, the first
/// stage not built, a package that places a PDK passive or a condition
/// that the PDK doesn't hold, the entries form no group, each its own
/// stored entry, as every logical entry was, so that the pool's planning
/// and binding meet what failed in their own order and words. A logical
/// entry that no other shares a group with is a stored entry of its own,
/// and its first stage isn't built here.
///
/// What else makes the passive corner change nothing, each held by a test:
/// what a spec's hooks read of a condition has no passive corner
/// (ledare/spec/runner/scope.rs), so that a group's benches, transients,
/// periods and steered inputs are one; no check that reads the pool has a
/// limit, a supply or a choice of conditions of the passive corner; and
/// the devices' placement in a bench and what a session reads back of its
/// stress are its package's, which a group shares.
pub fn pooled(
    logical: Vec<Entry>,
    mut first: impl FnMut(&Entry) -> Result<Vec<Simulation>, Fault>,
    pdk: &Process,
) -> Pooled {
    let keys: Vec<Grouped> = logical.iter().map(grouped_by).collect();
    let mut members: HashMap<&Grouped, Vec<usize>> = HashMap::new();
    for (index, key) in keys.iter().enumerate() {
        members.entry(key).or_default().push(index);
    }
    // Of each key seen, in the logical entries' order, the stored entry
    // that its later logical entries share, none where they are each their
    // own.
    let mut open: HashMap<&Grouped, Option<usize>> = HashMap::new();
    let mut of = Vec::with_capacity(logical.len());
    let mut stored: Vec<Vec<usize>> = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        if let Some(&Some(group)) = open.get(key) {
            stored[group].push(index);
            of.push(group);
            continue;
        }
        let own = stored.len();
        stored.push(vec![index]);
        of.push(own);
        if !open.contains_key(key) {
            let found = &members[key];
            let shared = found.len() > 1
                && found
                    .iter()
                    .all(|&member| held_to_pdk(&logical[member].condition, pdk))
                && first(&logical[index])
                    .is_ok_and(|simulations| place_no_pdk_passive(&simulations));
            open.insert(key, shared.then_some(own));
        }
    }
    Pooled {
        logical,
        of,
        stored,
    }
}

/// A pool's measurements of its entries, each a measurement of the
/// catalog's: its first stage (`prepare`), and its next after a stage that
/// ended in `state`, of its sessions' analyses (`advance`).
pub trait Measuring {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault>;

    fn advance(
        &self,
        entry: &Entry,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault>;
}

/// A pool's catalog of the stages' (`signoff_prepared::Measurement`): its
/// stored entries, in their order, by their ids, each measured as its own
/// logical entry, which `measuring` measures and whose id names it in
/// words, its workflows' states each a message of `type_name`. A stage of
/// a stored entry that holds a group's logical entries is refused where a
/// package that it submits places a PDK passive, as the group would then
/// simulate apart (`pooled`).
pub struct Catalog<'c> {
    pooled: &'c Pooled,
    by_id: HashMap<String, usize>,
    measuring: &'c dyn Measuring,
    type_name: &'c str,
}

impl<'c> Catalog<'c> {
    pub fn new(pooled: &'c Pooled, measuring: &'c dyn Measuring, type_name: &'c str) -> Self {
        Catalog {
            pooled,
            by_id: pooled.ids().into_iter().zip(0..).collect(),
            measuring,
            type_name,
        }
    }

    /// The stored entry `id`'s position among the stored ones.
    fn stored(&self, id: &str) -> Result<usize, Fault> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| value_error(format!("{id} is no entry of the pool's")))
    }

    /// `simulations`, of a stage of the `k`th stored entry, held to its
    /// group: a group's stored entry may submit no package that places a
    /// PDK passive.
    fn submitted(&self, k: usize, simulations: &[Simulation]) -> Result<(), Fault> {
        if self.pooled.stored[k].len() > 1 && !place_no_pdk_passive(simulations) {
            return Err(value_error(format!(
                "{}: a stage of its group places a PDK passive, so that its conditions, which \
                 differ only in their passive corner, would simulate apart",
                self.pooled.own(k).id
            )));
        }
        Ok(())
    }
}

impl Measurement for Catalog<'_> {
    fn ids(&self) -> Vec<String> {
        self.pooled.ids()
    }

    fn named(&self, id: &str) -> String {
        self.by_id
            .get(id)
            .map_or_else(|| id.to_string(), |&k| self.pooled.own(k).id.clone())
    }

    fn max_stages(&self, id: &str) -> u32 {
        self.by_id
            .get(id)
            .map_or(1, |&k| self.pooled.own(k).measure.max_stages())
    }

    fn type_name(&self) -> &str {
        self.type_name
    }

    fn start(&self, id: &str) -> Result<Start, Fault> {
        let k = self.stored(id)?;
        let found = self.measuring.prepare(self.pooled.own(k))?;
        let (Start::Once(simulations) | Start::Step { simulations, .. }) = &found;
        self.submitted(k, simulations)?;
        Ok(found)
    }

    fn advance(
        &self,
        id: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        let k = self.stored(id)?;
        let found = self
            .measuring
            .advance(self.pooled.own(k), state, sessions)?;
        if let Next::Step { simulations, .. } = &found {
            self.submitted(k, simulations)?;
        }
        Ok(found)
    }
}

/// A planner's command line, `--flag=value` each, as simulation.bzl's
/// `_pool` writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    values: BTreeMap<String, Vec<String>>,
}

impl Flags {
    /// `argv`, each argument `--name=value` of a name of `takes`, or
    /// `--name` of one of `switches`; the usage's words where it isn't.
    pub fn parse(argv: &[String], takes: &[&str], switches: &[&str]) -> Result<Flags, String> {
        let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for argument in argv {
            let Some(flag) = argument.strip_prefix("--") else {
                return Err(format!("unrecognized arguments: {argument}"));
            };
            match flag.split_once('=') {
                Some((name, value)) if takes.contains(&name) => {
                    values
                        .entry(name.to_string())
                        .or_default()
                        .push(value.to_string());
                }
                None if switches.contains(&flag) => {
                    values
                        .entry(flag.to_string())
                        .or_default()
                        .push(String::new());
                }
                _ => return Err(format!("unrecognized arguments: {argument}")),
            }
        }
        Ok(Flags { values })
    }

    /// The value of `name`, given once at most; the usage's words where it
    /// is given more than once.
    pub fn one(&self, name: &str) -> Result<Option<&str>, String> {
        match self.values.get(name).map(Vec::as_slice) {
            None => Ok(None),
            Some([value]) => Ok(Some(value)),
            Some(_) => Err(format!("argument --{name}: given more than once")),
        }
    }

    /// The value of `name`, which is required.
    pub fn required(&self, name: &str) -> Result<&str, String> {
        self.one(name)?
            .ok_or_else(|| format!("the following arguments are required: --{name}"))
    }

    /// Every value of `name`, in their order.
    pub fn all(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// Whether the switch `name` is given.
    pub fn given(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// The paths of a pool's files that it names, its answers by
    /// `answers`: `--answers` of the electromigration check's planner,
    /// `--pool-answers` of the others.
    pub fn paths(&self, answers: &str) -> Result<Paths, String> {
        let path = |name: &str| -> Result<Option<PathBuf>, String> {
            Ok(self.one(name)?.map(PathBuf::from))
        };
        let max_conditions = match self.one("max-conditions")? {
            None => None,
            Some(text) => Some(text.parse::<usize>().map_err(|_| {
                format!(
                    "argument --max-conditions: invalid int value: {}",
                    quoted(text)
                )
            })?),
        };
        Ok(Paths {
            block: self.required("block")?.to_string(),
            pdk: self.required("pdk")?.to_string(),
            descriptor: PathBuf::from(self.required("descriptor")?),
            simulation: PathBuf::from(self.required("simulation")?),
            circuit: PathBuf::from(self.required("circuit")?),
            spec: path("spec-file")?,
            parameters: PathBuf::from(self.required("parameters-file")?),
            requirements: path("requirements-file")?,
            answers: PathBuf::from(self.required(answers)?),
            stress: self
                .all("stress-coefficients")
                .iter()
                .map(PathBuf::from)
                .collect(),
            max_conditions,
        })
    }
}

/// What a pool's files and its readings' action take of a pool's files:
/// the flags of `Flags::paths`, but its answers'.
pub const POOL_FLAGS: [&str; 10] = [
    "block",
    "pdk",
    "descriptor",
    "simulation",
    "circuit",
    "spec-file",
    "parameters-file",
    "requirements-file",
    "stress-coefficients",
    "max-conditions",
];

/// What a planner takes beside a pool's files, `POOL_FLAGS`: where it
/// writes its plan and its requests, the plan of the stage before and the
/// results of the stages so far, and how many stages the pool has.
const STAGE_FLAGS: [&str; 6] = [
    "simulation-plan-out",
    "simulation-requests-out",
    "simulation-previous",
    "simulation-stages",
    "simulation-results",
    "simulation-mismatch-results",
];

/// A planner's run, of its command line: the pool's files, and its stage's.
pub struct Planning {
    pub paths: Paths,
    pub plan: PathBuf,
    pub requests: PathBuf,
    pub previous: Option<PathBuf>,
    pub stages: u32,
    pub last: bool,
    pub results: Vec<PathBuf>,
    pub mismatch_results: Vec<PathBuf>,
}

impl Planning {
    /// The run of `argv`, a planner's arguments of a pool whose answers'
    /// flag is `answers` and whose stages are `stages` unless it says
    /// otherwise; `--input-paths`, which simulation.bzl's `_pool` gave each
    /// sign-off planner until measurement_api.md's step 8, it refuses.
    pub fn parse(argv: &[String], answers: &str, stages: u32) -> Result<Planning, String> {
        let mut takes: Vec<&str> = POOL_FLAGS.to_vec();
        takes.extend(STAGE_FLAGS);
        takes.push(answers);
        let flags = Flags::parse(argv, &takes, &["simulation-final"])?;
        let stages = match flags.one("simulation-stages")? {
            None => stages,
            Some(text) => text.parse().map_err(|_| {
                format!(
                    "argument --simulation-stages: invalid int value: {}",
                    quoted(text)
                )
            })?,
        };
        Ok(Planning {
            paths: flags.paths(answers)?,
            plan: PathBuf::from(flags.required("simulation-plan-out")?),
            requests: PathBuf::from(flags.required("simulation-requests-out")?),
            previous: flags.one("simulation-previous")?.map(PathBuf::from),
            stages,
            last: flags.given("simulation-final"),
            results: flags
                .all("simulation-results")
                .iter()
                .map(PathBuf::from)
                .collect(),
            mismatch_results: flags
                .all("simulation-mismatch-results")
                .iter()
                .map(PathBuf::from)
                .collect(),
        })
    }
}

/// Plans a stage of a pool whose run is `run`, of the stored entries of
/// the catalog that `catalog` gives of the pool's files, which its
/// measurements measure, of states of `type_name`, bound to the pool's
/// identity of that catalog (`Given::identity`), and writes the plan and
/// the requests: in the last stage, refused, in `exceeded`'s words, where a
/// measurement isn't complete or a request is written (the planners'
/// `main`).
///
/// # Safety
///
/// No file under `run`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_decode::results`'s account).
pub unsafe fn planned(
    run: &Planning,
    kind: pool_identity::Kind,
    type_name: &str,
    catalog: impl FnOnce(&Given) -> Result<(Box<dyn Measuring + '_>, Pooled), Fault>,
    exceeded: &str,
) -> Result<(), Fault> {
    let given = Given::read(&run.paths)?;
    let (measuring, pooled) = catalog(&given)?;
    let identity = given.identity(kind, &pooled);
    let previous = match &run.previous {
        Some(path) => Some(decoded::<Preparation>(&read(path)?)?),
        None => None,
    };
    // SAFETY: this function's own contract, of `run`'s results'
    // directories; the results and all that is read of them are gone
    // before it returns.
    let mut results = unsafe {
        Results::new(
            run.results.clone(),
            run.mismatch_results.clone(),
            previous
                .as_ref()
                .map_or(&[][..], |plan| plan.combined.as_slice()),
        )
    };
    let stage = plan_stage(
        &Catalog::new(&pooled, measuring.as_ref(), type_name),
        &identity,
        &given.pdk,
        previous.as_ref(),
        &mut results,
        &given.cells,
        run.stages,
    )?;
    write_requests(&stage.requests, &run.requests)?;
    if run.last {
        last_stage(&stage.plan, &run.requests, exceeded)?;
    }
    std::fs::write(&run.plan, stage.plan.encode_to_vec())
        .map_err(|e| Fault::Io(format!("{}: {e}", run.plan.display())))
}

/// Runs a program of `argv`, its arguments after its name, by `run`: on a
/// usage's error, prints it under `usage` and exits 2, as argparse does; on
/// a fault, prints it and exits 1.
pub fn main_of(
    program: &str,
    argv: &[String],
    run: impl FnOnce(&[String]) -> Result<Result<(), Fault>, String>,
) -> std::process::ExitCode {
    match run(argv) {
        Err(usage) => {
            eprintln!("usage: {program} [options]\n{program}: error: {usage}");
            std::process::ExitCode::from(2)
        }
        Ok(Err(fault)) => {
            eprintln!("{fault}");
            std::process::ExitCode::from(1)
        }
        Ok(Ok(())) => std::process::ExitCode::SUCCESS,
    }
}

#[cfg(test)]
#[path = "layout_pool_tests.rs"]
mod tests;
