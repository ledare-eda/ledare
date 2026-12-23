// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the layout sign-off pool (simulation.bzl's `_layout_pool`, the
//! electromigration check's) plans from a block's circuit, beside the stages
//! that every sign-off pool shares (the crate `signoff_prepared`):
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
//!   (`planned`, `main_of`), which in its first round may publish what the
//!   pool's measurements say of its entries (`Measuring::published`).

use std::collections::HashMap;
use std::path::PathBuf;

use buffa::Message;
use circuit::devices::{PassiveKinds, pdk_passive_kinds};
use circuit_rust_proto::ledare::Package;
use data_spec_rust_proto::ledare::spec::DataSpec;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use dut_rust_proto::ledare::dut::BlockUnderTest;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, WorkflowState};
use signoff_measure::extract::Analysis;
use signoff_measure::extracted::Extraction;
use signoff_measure::hooks::{DataSpecHooks, HooksSource};
use signoff_measure::identity::{PoolIdentity, digest, pool_identity};
use signoff_measure::transform::Under;
use signoff_prepared::{
    Fault, Measurement, Next, Simulation, Start, decoded, last_stage, plan_stage, read,
    value_error, write_simulations,
};
use signoff_readings::{Class, Condition, Failure, Raised, TYPICAL_PASSIVE_CORNER};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_decode::results::Unread;
use spec_decode::stages::Stages;
use std::collections::BTreeMap;
use tech::Tech;

/// The version of how a pool's logical entries are grouped into stored
/// ones, which its identity carries (identity.proto's `grouping`), so that
/// a plan of entries grouped otherwise, or of none, as before, is another
/// pool's: 1 grouped only passive-free benches; 2 also groups resistor-only
/// and capacitor-only benches by `SimulatorFacts`'s per-kind passive-corner
/// equivalence groups (`pooled`).
pub const GROUPING: u32 = 2;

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
/// and what Ledare's planning reads of its simulator, its corners among
/// them (`SimulatorFacts`); the circuit that the block's layout action drew; the block's spec of
/// data's hooks, `ledare.spec.DataSpec`, none of a block without a spec;
/// its parameters and its use's requirements; the PDK's answers file of
/// the pool's programs, of the electromigration limits filled from
/// Ledare's estimates as the block takes them; and how many of the use's
/// conditions it plans, all where none is given (`--max-conditions`, of a
/// fixture's recording, which simulates the first one or two). Each
/// message is kept with its bytes, as its identity binds them.
pub struct Given {
    pub block: String,
    pub pdk: Pdk,
    pub pdk_bytes: Vec<u8>,
    pub facts: SimulatorFacts,
    pub facts_bytes: Vec<u8>,
    pub circuit: Package,
    pub circuit_bytes: Vec<u8>,
    pub spec: Option<(DataSpec, Vec<u8>)>,
    pub parameters: Vec<u8>,
    pub requirements: Option<Vec<u8>>,
    pub answers: DescriptorAnswers,
    pub answers_bytes: Vec<u8>,
    pub max_conditions: Option<usize>,
    pub circuit_only: bool,
    /// Of a block with a layout: its extraction, of the block under test of its
    /// spec's check after layout, and that file's bytes.
    pub extracted: Option<(Extraction, Vec<u8>)>,
}

/// The paths of a pool's files, as its action names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paths {
    pub block: String,
    pub pdk: String,
    pub descriptor: PathBuf,
    pub facts: PathBuf,
    pub circuit: PathBuf,
    pub spec: Option<PathBuf>,
    pub parameters: PathBuf,
    pub requirements: Option<PathBuf>,
    pub answers: PathBuf,
    pub max_conditions: Option<usize>,
    pub circuit_only: bool,
    pub block_under_test: Option<PathBuf>,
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
        let facts_bytes = read(&paths.facts)?;
        let facts: SimulatorFacts = decoded(&facts_bytes)?;
        let circuit_bytes = read(&paths.circuit)?;
        let circuit = decoded(&circuit_bytes)?;
        let extracted = match &paths.block_under_test {
            Some(path) => {
                let bytes = read(path)?;
                Some((extraction(&decoded(&bytes)?, &circuit)?, bytes))
            }
            None => None,
        };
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
        Ok(Given {
            block: paths.block.clone(),
            pdk,
            pdk_bytes,
            facts,
            facts_bytes,
            circuit,
            circuit_bytes,
            spec,
            parameters: read(&paths.parameters)?,
            requirements,
            answers,
            answers_bytes,
            max_conditions: paths.max_conditions,
            circuit_only: paths.circuit_only,
            extracted,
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
            facts: Some(self.facts_bytes.clone()),
            circuit: self.circuit_bytes.clone(),
            spec: self.spec.as_ref().map(|(_, bytes)| bytes.clone()),
            parameters: self.parameters.clone(),
            requirements: self.requirements.clone(),
            answers: Some(self.answers_bytes.clone()),
            grouping: GROUPING,
            max_conditions: self.max_conditions.map(|most| most as u64),
            logical,
            circuit_only: self.circuit_only,
            block_under_test: self.extracted.as_ref().map(|(_, bytes)| bytes.clone()),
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
            self.pdk.clone(),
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
        let limits = signoff_pool_program::limited(self.pdk.clone(), &self.answers)?;
        Tech::new(limits.pdk).map_err(|error| match signoff_readings::tech_failure(error) {
            Failure::Reported(words) => Fault::Raised(Raised::new(Class::TechError, words)),
            Failure::Raised(raised) => Fault::Raised(raised),
        })
    }

    /// What the pool simulates: the block's extraction where it has one, else
    /// its schematic.
    pub fn under(&self) -> Under<'_> {
        Under {
            circuit: &self.circuit,
            extracted: self.extracted.as_ref().map(|(found, _)| found),
        }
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

/// The extraction that `block` is of, a block under test of a check after
/// layout, of the block whose circuit is `circuit`.
fn extraction(block: &BlockUnderTest, circuit: &Package) -> Result<Extraction, Fault> {
    let placed = signoff_measure::transform::flat_devices(circuit)?;
    let fixture = block
        .dut
        .as_option()
        .ok_or_else(|| value_error("the block under test has no circuit".to_string()))?;
    let mut found = Extraction::of(fixture, circuit, &placed)?;
    found.pex = block.report.pex.as_option().cloned();
    Ok(found)
}

/// What an entry of a pool measures, of a DC state or an activity by its
/// name: each device's terminals at the DC state (`Terminals`, two stages,
/// simulation.py's `_DcTerminals`), or over the activity's period (`Period`,
/// `_ActivityTerminals`, which also keeps MOSFET channel currents).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Measure {
    Terminals(String),
    Period(String),
}

impl Measure {
    /// The DC state's or the activity's name.
    pub fn name(&self) -> &str {
        match self {
            Measure::Terminals(name) | Measure::Period(name) => name,
        }
    }

    /// What it measures, by a word of its own, as a pool's identity names
    /// it.
    pub fn kind(&self) -> &'static str {
        match self {
            Measure::Terminals(_) => "terminals",
            Measure::Period(_) => "period",
        }
    }

    /// The most stages that it simulates in.
    pub fn max_stages(&self) -> u32 {
        match self {
            Measure::Terminals(_) => 2,
            Measure::Period(_) => 1,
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
    /// Of each stored entry, the PDK passive kinds allowed in every stage
    /// of that stored entry (`PassiveKinds::ALL` for singleton entries, or
    /// the stage-0 passive kinds that justified grouping when `stored[k].len() > 1`).
    pub kinds: Vec<PassiveKinds>,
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
            kinds: vec![PassiveKinds::ALL; count],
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

/// The union of PDK passive kinds placed across every package submitted by
/// `simulations`, each package's as `placed` tells it
/// (`circuit::devices::pdk_passive_kinds`, which treats a module of cards as
/// `PassiveKinds::ALL`, or `signoff_measure::transform::passive_kinds`, which
/// knows those of an extraction). A simulation without a testbench is
/// conservatively treated as `PassiveKinds::ALL`.
pub fn passive_kinds_of(
    simulations: &[Simulation],
    placed: impl Fn(&Package) -> PassiveKinds,
) -> PassiveKinds {
    let mut found = PassiveKinds::NONE;
    for simulation in simulations {
        let Some(testbench) = simulation.fixture.testbench.as_option() else {
            return PassiveKinds::ALL;
        };
        found = found.union(placed(testbench));
        if found == PassiveKinds::ALL {
            return found;
        }
    }
    found
}

/// Whether the simulator holds `condition` as a condition that it
/// simulates: its MOSFET corner and its passive corner among its corners
/// (`SimulatorFacts.corners`), which the compile program looks up before it
/// takes the typical passive corner's sections for a package without a PDK
/// passive (proposals/done/pdk_packages.md, "What planning reads of the
/// simulator").
pub fn held_to_pdk(condition: &Condition, facts: &SimulatorFacts) -> bool {
    facts.corners.iter().any(|corner| {
        corner.name == condition.corner
            && corner.passive_corners.contains(&condition.passive_corner)
    })
}

/// Whether `facts` defines the typical passive corner (`TYPICAL_PASSIVE_CORNER`)
/// for `corner_name`, which deck compilation needs whenever passive substitution
/// occurs.
fn has_typical_passive_corner(corner_name: &str, facts: &SimulatorFacts) -> bool {
    facts
        .corners
        .iter()
        .find(|corner| corner.name == corner_name)
        .is_some_and(|corner| {
            corner
                .passive_corners
                .iter()
                .any(|p| p == TYPICAL_PASSIVE_CORNER)
        })
}

/// Equivalence-group key for `condition` given the circuit's `kinds` and the
/// simulator's `facts`:
/// - `!kinds.any()`: every passive corner shares one group (`Some("")`).
/// - `kinds == PassiveKinds::ALL`: no grouping (`None`).
/// - Resistor-only or capacitor-only: looks up `condition.passive_corner` in
///   `resistor_only_groups` / `capacitor_only_groups`, returning the group's
///   first member name when `len >= 2` and all group members are listed in
///   `corner.passive_corners`.
fn passive_group_of<'f>(
    condition: &Condition,
    kinds: PassiveKinds,
    facts: &'f SimulatorFacts,
) -> Option<&'f str> {
    if !kinds.any() {
        return Some("");
    }
    if kinds == PassiveKinds::ALL {
        return None;
    }
    let corner = facts
        .corners
        .iter()
        .find(|corner| corner.name == condition.corner)?;
    let groups = if kinds.resistors {
        &corner.resistor_only_groups
    } else {
        &corner.capacitor_only_groups
    };
    groups.iter().find_map(|group| {
        (group.passive_corners.len() >= 2
            && group.passive_corners.contains(&condition.passive_corner)
            && group
                .passive_corners
                .iter()
                .all(|member| corner.passive_corners.contains(member)))
        .then(|| group.passive_corners[0].as_str())
    })
}

/// `logical`, a pool's logical entries in their order, grouped
/// (`GROUPING`): logical entries that differ only in their condition's
/// passive corner share the stored entry of the first of them where those
/// passive corners give the same devices, as the kinds of the PDK's passives
/// that its stage 0 places, `first`, show (the deck compiler's decks are then
/// identical, but for the sections of an extraction's deck, which nothing in
/// it uses):
/// - All passive corners share one stored entry when stage 0 places no PDK
///   passive (`PassiveKinds::NONE`).
/// - Passive corners in the same `SimulatorFacts` `resistor_only_groups` or
///   `capacitor_only_groups` entry share one stored entry when stage 0 places
///   only PDK resistors or only PDK capacitors (and no SPICE cards).
/// - Each logical entry stays its own stored entry when stage 0 places both
///   resistors and capacitors (or SPICE cards), when any member of the
///   `(measure, corner, temperature, supply)` set is not held to `facts` or
///   the corner lacks `"tt"`, or when building stage 0 fails.
///
/// Grouping reports nothing: any refusal or build failure falls back to
/// singleton entries so planning and compilation meet errors in their own
/// order and words. A singleton `(measure, corner, temperature, supply)` set
/// does not build stage 0 here.
pub fn pooled(
    logical: Vec<Entry>,
    mut first: impl FnMut(&Entry) -> Result<PassiveKinds, Fault>,
    facts: &SimulatorFacts,
) -> Pooled {
    let keys: Vec<Grouped> = logical.iter().map(grouped_by).collect();
    let mut members: HashMap<&Grouped, Vec<usize>> = HashMap::new();
    for (index, key) in keys.iter().enumerate() {
        members.entry(key).or_default().push(index);
    }
    // Stage-0 passive kinds for each multi-entry `(measure, corner, temp, supply)`
    // set whose conditions are all held to `facts` and whose corner has `"tt"`.
    let mut key_kinds: HashMap<&Grouped, Option<PassiveKinds>> = HashMap::new();
    // Of each `(base_key, passive_group_rep)` seen, the stored entry shared by
    // later logical entries in the same equivalence class.
    let mut open: HashMap<(&Grouped, &str), usize> = HashMap::new();
    let mut of = Vec::with_capacity(logical.len());
    let mut stored: Vec<Vec<usize>> = Vec::new();
    let mut kinds: Vec<PassiveKinds> = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let resolved_kinds = *key_kinds.entry(key).or_insert_with(|| {
            let found = &members[key];
            if found.len() <= 1 {
                return None;
            }
            if !has_typical_passive_corner(&logical[index].condition.corner, facts)
                || !found
                    .iter()
                    .all(|&member| held_to_pdk(&logical[member].condition, facts))
            {
                return None;
            }
            first(&logical[index]).ok()
        });
        if let Some(entry_kinds) = resolved_kinds
            && let Some(rep) = passive_group_of(&logical[index].condition, entry_kinds, facts)
        {
            if let Some(&group) = open.get(&(key, rep)) {
                stored[group].push(index);
                of.push(group);
                continue;
            }
            let own = stored.len();
            stored.push(vec![index]);
            kinds.push(entry_kinds);
            of.push(own);
            open.insert((key, rep), own);
            continue;
        }
        let own = stored.len();
        stored.push(vec![index]);
        kinds.push(PassiveKinds::ALL);
        of.push(own);
    }
    // Any stored entry that ended up holding only one logical entry (e.g.
    // under `--max-conditions`) is a singleton and places no group constraint
    // on later stages.
    for (entry, allowed) in stored.iter().zip(kinds.iter_mut()) {
        if entry.len() <= 1 {
            *allowed = PassiveKinds::ALL;
        }
    }
    Pooled {
        logical,
        of,
        stored,
        kinds,
    }
}

/// A pool's measurements of its entries, each a measurement of the
/// catalog's: its first stage (`prepare`), and its next after a stage that
/// ended in `state`, of its sessions' analyses (`advance`); and what its
/// first round publishes of `pooled`, its catalog, the bytes of its file
/// (`published`), refused of a pool that publishes nothing.
pub trait Measuring {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault>;

    fn advance(
        &self,
        entry: &Entry,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault>;

    /// The PDK passive kinds that `simulations`, of one of its stages, place.
    fn passives(&self, simulations: &[Simulation]) -> PassiveKinds {
        passive_kinds_of(simulations, pdk_passive_kinds)
    }

    fn published(&self, _pooled: &Pooled) -> Result<Vec<u8>, Fault> {
        Err(value_error("the pool publishes nothing of its entries"))
    }
}

/// A pool's catalog of the stages' (`signoff_prepared::Measurement`): its
/// stored entries, in their order, by their ids, each measured as its own
/// logical entry, which `measuring` measures and whose id names it in
/// words, its workflows' states each a message of `type_name`. A stage of
/// a stored entry that holds a group's logical entries is refused where a
/// package that it submits places a PDK passive kind its group doesn't
/// allow, as the group would then simulate apart (`pooled`).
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
    /// group: a group's stored entry may submit only PDK passive kinds
    /// allowed by the group (`PassiveKinds::subset_of`).
    fn submitted(&self, k: usize, simulations: &[Simulation]) -> Result<(), Fault> {
        if self.pooled.stored[k].len() > 1
            && !self
                .measuring
                .passives(simulations)
                .subset_of(self.pooled.kinds[k])
        {
            return Err(value_error(format!(
                "{}: a stage of its group places a PDK passive kind its group doesn't allow, so \
                 that its conditions, which differ only in their passive corner, would simulate \
                 apart",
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
            facts: PathBuf::from(self.required("facts")?),
            circuit: PathBuf::from(self.required("circuit")?),
            spec: path("spec-file")?,
            parameters: PathBuf::from(self.required("parameters-file")?),
            requirements: path("requirements-file")?,
            answers: PathBuf::from(self.required(answers)?),
            max_conditions,
            circuit_only: self.given("circuit-only"),
            block_under_test: path("block-under-test")?,
        })
    }
}

/// What a pool's files and its readings' action take of a pool's files:
/// the flags of `Flags::paths`, but its answers'.
pub const POOL_FLAGS: [&str; 10] = [
    "block",
    "block-under-test",
    "pdk",
    "descriptor",
    "facts",
    "circuit",
    "spec-file",
    "parameters-file",
    "requirements-file",
    "max-conditions",
];

/// Switch flags shared by the pool planner and its readings action.
pub const POOL_SWITCHES: [&str; 1] = ["circuit-only"];

/// What a planner takes beside a pool's files, `POOL_FLAGS`: where it
/// writes its plan and its simulations, and of its first round where it
/// publishes what its measurements say of its entries, the plan of the
/// stage before, the stage's number and how many stages the pool has, and
/// of the stages so far each index and file of simulations and each set's
/// results.
const STAGE_FLAGS: [&str; 9] = [
    "simulation-plan-out",
    "simulation-simulations-out",
    "simulation-entries-out",
    "simulation-previous",
    "simulation-stage",
    "simulation-stages",
    "simulation-compiled",
    "simulation-simulations",
    "simulation-results",
];

/// A planner's run, of its command line: the pool's files, and its stage's.
pub struct Planning {
    pub paths: Paths,
    pub plan: PathBuf,
    pub simulations: PathBuf,
    /// Where it publishes what its measurements say of its entries
    /// (`Measuring::published`), of its first round alone.
    pub entries: Option<PathBuf>,
    pub previous: Option<PathBuf>,
    pub stage: u32,
    pub stages: u32,
    pub last: bool,
    /// Each earlier stage's index and file of simulations, in order, and
    /// each set's results directories, the sets in the simulator's order,
    /// each set's in the stages', by its name.
    pub compiled: Vec<PathBuf>,
    pub stage_simulations: Vec<PathBuf>,
    pub results: Vec<(String, PathBuf)>,
}

/// Each `<set>=<directory>` of `given`, by the set's name, in order; the
/// usage's words where one isn't.
pub fn set_directories(flag: &str, given: &[String]) -> Result<Vec<(String, PathBuf)>, String> {
    given
        .iter()
        .map(|value| {
            let (set, directory) = value.split_once('=').ok_or_else(|| {
                format!(
                    "argument --{flag}: {} isn't <set>=<directory>",
                    quoted(value)
                )
            })?;
            let named = set.starts_with(|c: char| c.is_ascii_lowercase())
                && set
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
            if !named || directory.is_empty() {
                return Err(format!(
                    "argument --{flag}: {} isn't <set>=<directory>, a set named by lower-case \
                     letters and digits",
                    quoted(value)
                ));
            }
            Ok((set.to_string(), PathBuf::from(directory)))
        })
        .collect()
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
        let mut switches: Vec<&str> = POOL_SWITCHES.to_vec();
        switches.push("simulation-final");
        let flags = Flags::parse(argv, &takes, &switches)?;
        let stages = match flags.one("simulation-stages")? {
            None => stages,
            Some(text) => text.parse().map_err(|_| {
                format!(
                    "argument --simulation-stages: invalid int value: {}",
                    quoted(text)
                )
            })?,
        };
        let stage = match flags.one("simulation-stage")? {
            None => 0,
            Some(text) => text.parse().map_err(|_| {
                format!(
                    "argument --simulation-stage: invalid int value: {}",
                    quoted(text)
                )
            })?,
        };
        Ok(Planning {
            paths: flags.paths(answers)?,
            plan: PathBuf::from(flags.required("simulation-plan-out")?),
            simulations: PathBuf::from(flags.required("simulation-simulations-out")?),
            entries: flags.one("simulation-entries-out")?.map(PathBuf::from),
            previous: flags.one("simulation-previous")?.map(PathBuf::from),
            stage,
            stages,
            last: flags.given("simulation-final"),
            compiled: flags
                .all("simulation-compiled")
                .iter()
                .map(PathBuf::from)
                .collect(),
            stage_simulations: flags
                .all("simulation-simulations")
                .iter()
                .map(PathBuf::from)
                .collect(),
            results: set_directories("simulation-results", flags.all("simulation-results"))?,
        })
    }
}

/// Plans a stage of a pool whose run is `run`, of the stored entries of
/// the catalog that `catalog` gives of the pool's files, which its
/// measurements measure, of states of `type_name`, bound to the pool's
/// identity of that catalog (`Given::identity`), and writes the plan and
/// the simulations: in the last stage, refused, in `exceeded`'s words,
/// where a measurement isn't complete or a simulation is planned (the
/// planners' `main`). Where the run names a file of its entries, of the
/// first round, it writes there what the measurements publish of the
/// catalog (`Measuring::published`), once the stage is planned, which
/// changes neither the plan nor the simulations; refused at a later stage,
/// which a copied round, which runs no planner, would not write.
///
/// # Safety
///
/// No file under `run`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_decode::stages`' account).
pub unsafe fn planned(
    run: &Planning,
    kind: pool_identity::Kind,
    type_name: &str,
    catalog: impl FnOnce(&Given) -> Result<(Box<dyn Measuring + '_>, Pooled), Fault>,
    exceeded: &str,
) -> Result<(), Fault> {
    if run.entries.is_some() && run.stage != 0 {
        return Err(value_error(format!(
            "a pool publishes its entries in its first round, not at stage {}",
            run.stage
        )));
    }
    let given = Given::read(&run.paths)?;
    let (measuring, pooled) = catalog(&given)?;
    let identity = given.identity(kind, &pooled);
    let previous = match &run.previous {
        Some(path) => Some(decoded::<Preparation>(&read(path)?)?),
        None => None,
    };
    // SAFETY: this function's own contract, of `run`'s results'
    // directories; the stages and all that is read of them are gone before
    // it returns.
    let stages = unsafe { run.read() }?;
    // A layout pool's samples deal no estimate of the block's.
    let stage = plan_stage(
        &Catalog::new(&pooled, measuring.as_ref(), type_name),
        &identity,
        &[],
        previous.as_ref(),
        &stages,
        run.stages,
        run.stage,
    )?;
    if run.last {
        last_stage(&stage, exceeded)?;
    }
    let published = match &run.entries {
        Some(path) => Some((path, measuring.published(&pooled)?)),
        None => None,
    };
    write_simulations(&stage.simulations, &run.simulations)?;
    std::fs::write(&run.plan, stage.plan.encode_to_vec())
        .map_err(|e| Fault::Io(format!("{}: {e}", run.plan.display())))?;
    if let Some((path, bytes)) = published {
        std::fs::write(path, bytes).map_err(|e| Fault::Io(format!("{}: {e}", path.display())))?;
    }
    Ok(())
}

/// What a pool's readers couldn't read of its stages, as a fault: what the
/// filesystem failed to give, the machine's, an `OSError`; else a
/// ValueError, as a plan held to stages that don't place its simulations
/// is refused; and a simulation that failed, which a reader that reaches it
/// unasked fails with (`signoff_prepared::unread`).
pub fn unread_stages(why: Unread) -> Fault {
    match why {
        Unread::Io(words) => Fault::Io(words),
        Unread::Data(words) => value_error(words),
        Unread::Failed(words) => Fault::Simulation(words),
    }
}

impl Planning {
    /// The stages so far of the run, each index and file of simulations and
    /// each set's results.
    ///
    /// # Safety
    ///
    /// As `Stages::new`'s, of the run's results' directories.
    pub unsafe fn read(&self) -> Result<Stages, Fault> {
        // SAFETY: this function's own contract.
        unsafe {
            Stages::read(
                &self.compiled,
                &self.stage_simulations,
                self.results.clone(),
            )
        }
        .map_err(unread_stages)
    }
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
