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
//!   advance (`Measuring`), as a catalog of the stages' (`Catalog`);
//! - a planner's command line (`Planning`, `Flags`) and its run
//!   (`planned`, `main_of`).

use std::collections::HashMap;
use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use data_spec_rust_proto::ledare::spec::DataSpec;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimate_part_rust_proto::ledare::EstimatePart;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{Preparation, WorkflowState};
use python_format::repr;
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::{DataSpecHooks, HooksSource};
use signoff_measure::identity::{PoolIdentity, digest, pool_identity};
use signoff_prepared::{
    Cells, Fault, Measurement, Next, Start, cells, decoded, last_stage, plan_stage, read,
    value_error, write_requests,
};
use signoff_readings::{Class, Condition, Failure, Raised};
use spec_decode::results::Results;
use std::collections::BTreeMap;
use tech::Tech;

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
/// the block's target, as errors name it; the PDK's descriptor, compiled;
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
    pub pdk: Pdk,
    pub pdk_bytes: Vec<u8>,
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
            return Err(Fault::Io(format!(
                "_main/ledare/pdk/{}.binpb is not in the runfiles; is the PDK a dependency?",
                paths.pdk
            )));
        }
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
            pdk,
            pdk_bytes,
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

    /// The identity of the pool of `kind` that is planned of this
    /// (identity.proto's `PoolIdentity`), which its every stage's plan
    /// carries, an empty pool's too.
    pub fn identity(&self, kind: pool_identity::Kind) -> String {
        digest(&PoolIdentity {
            kind: buffa::EnumValue::from(kind),
            block: self.block.clone(),
            pdk: self.pdk_bytes.clone(),
            circuit: self.circuit_bytes.clone(),
            spec: self.spec.as_ref().map(|(_, bytes)| bytes.clone()),
            parameters: self.parameters.clone(),
            requirements: self.requirements.clone(),
            answers: Some(self.answers_bytes.clone()),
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
#[derive(Clone, Debug, PartialEq, Eq)]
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

    /// The most stages that it simulates in.
    pub fn max_stages(&self) -> u32 {
        match self {
            Measure::Terminals(_) => 2,
            Measure::Period(_) | Measure::Channels(_) => 1,
        }
    }
}

/// A measurement of a pool, as `Catalog.for_bench` numbers its benches'
/// calls: its id, `bench/<k>`, the condition of its bench, and what it
/// measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub condition: Condition,
    pub measure: Measure,
}

/// The entries of a pool's benches, each bench at a condition with the
/// calls that it makes, in their order: `bench/0`, `bench/1`, ... across
/// them (`Catalog.for_bench`).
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
/// entries, in their order, which `measuring` measures, its workflows'
/// states each a message of `type_name`.
pub struct Catalog<'c> {
    entries: &'c [Entry],
    by_id: HashMap<&'c str, &'c Entry>,
    measuring: &'c dyn Measuring,
    type_name: &'c str,
}

impl<'c> Catalog<'c> {
    pub fn new(entries: &'c [Entry], measuring: &'c dyn Measuring, type_name: &'c str) -> Self {
        Catalog {
            entries,
            by_id: entries.iter().map(|e| (e.id.as_str(), e)).collect(),
            measuring,
            type_name,
        }
    }

    fn entry(&self, id: &str) -> Result<&'c Entry, Fault> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| value_error(format!("{id} is no entry of the pool's")))
    }
}

impl Measurement for Catalog<'_> {
    fn ids(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.id.clone()).collect()
    }

    fn max_stages(&self, id: &str) -> u32 {
        self.by_id.get(id).map_or(1, |e| e.measure.max_stages())
    }

    fn type_name(&self) -> &str {
        self.type_name
    }

    fn start(&self, id: &str) -> Result<Start, Fault> {
        self.measuring.prepare(self.entry(id)?)
    }

    fn advance(
        &self,
        id: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        self.measuring.advance(self.entry(id)?, state, sessions)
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
                    repr(text)
                )
            })?),
        };
        Ok(Paths {
            block: self.required("block")?.to_string(),
            pdk: self.required("pdk")?.to_string(),
            descriptor: PathBuf::from(self.required("descriptor")?),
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
pub const POOL_FLAGS: [&str; 9] = [
    "block",
    "pdk",
    "descriptor",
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
    /// otherwise. `--input-paths`, which simulation.bzl gives every planner,
    /// is taken and changes nothing.
    pub fn parse(argv: &[String], answers: &str, stages: u32) -> Result<Planning, String> {
        let mut takes: Vec<&str> = POOL_FLAGS.to_vec();
        takes.extend(STAGE_FLAGS);
        takes.push(answers);
        let flags = Flags::parse(argv, &takes, &["simulation-final", "input-paths"])?;
        let stages = match flags.one("simulation-stages")? {
            None => stages,
            Some(text) => text.parse().map_err(|_| {
                format!(
                    "argument --simulation-stages: invalid int value: {}",
                    repr(text)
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

/// Plans a stage of a pool whose run is `run`, of the entries that
/// `catalog` gives of the pool's files, which its measurements measure, of
/// states of `type_name`, and writes the plan and the requests: in the last
/// stage, refused, in `exceeded`'s words, where a measurement isn't complete
/// or a request is written (the planners' `main`).
pub fn planned(
    run: &Planning,
    kind: pool_identity::Kind,
    type_name: &str,
    catalog: impl FnOnce(&Given) -> Result<(Box<dyn Measuring + '_>, Vec<Entry>), Fault>,
    exceeded: &str,
) -> Result<(), Fault> {
    let given = Given::read(&run.paths)?;
    let identity = given.identity(kind);
    let (measuring, entries) = catalog(&given)?;
    let previous = match &run.previous {
        Some(path) => Some(decoded::<Preparation>(&read(path)?)?),
        None => None,
    };
    let mut results = Results::new(
        run.results.clone(),
        run.mismatch_results.clone(),
        previous
            .as_ref()
            .map_or(&[][..], |plan| plan.combined.as_slice()),
    );
    let stage = plan_stage(
        &Catalog::new(&entries, measuring.as_ref(), type_name),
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
