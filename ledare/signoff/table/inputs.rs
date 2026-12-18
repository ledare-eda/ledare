// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the table reads of each process, in table.py's order (`render`, its
//! `lines(...)` call): what the block lists in its exceptions files
//! (`listing.listed`); the PDK's descriptor, and the configurations whose
//! figures and sources its lines quote, of the runs that answer its entries
//! and of the matching invariant, which the Rust table reads of the build's
//! files in place of the catalogue filled (proposals/done/pdk_packages.md,
//! "Step 2's toolbox split", "What 2.18 gives a home first"); every check's
//! report, the spec's shards and the circuit, and the
//! rules that a KLayout deck checked (`read`); then what the block takes
//! of Ledare's estimates there (`Listed`). The first refusal, in that order,
//! is the one that table.py raised, in its words, but where it let an error
//! through (a report that doesn't decode, KLayout's report that doesn't
//! parse), whose words here say the same as the Python's traceback, and the
//! Rust table's own files.
//!
//! A file is named by its path in the runfiles, which `find` locates, as
//! table.py's `_located` does: an absolute path as it is; another where the
//! runfiles have it, else as it is, from the working directory.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use drc_report_rust_proto::ledare::DrcReport;
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use exceptions_rust_proto::ledare::EffectiveInputs;
use guidelines::{Decline, GuidelineDeclines};
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use judge_config_rust_proto::ledare::DrcJudgeConfig;
use klayout_report::read_categories;
use list_rust_proto::ledare::{
    EstimateEntry, EstimateFills, PdkList, check_entry::Kind as CheckKind,
};
use listing::{Dict, Entry, Failure, Taken, TransientFigure, Unread};
use lvs_report_rust_proto::ledare::LvsReport;
use matching_config_rust_proto::ledare::MatchingConfig;
use matching_report_rust_proto::ledare::MatchingReport;
use pdk_rust_proto::ledare::{Electromigration, Pdk};
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use report_rust_proto::ledare::SignoffReport;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use signoff_rust_proto::ledare::MatchingFigures;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_report_rust_proto::ledare::SpecReport;
use symmetry_report_rust_proto::ledare::SymmetryReport;
use voltages_report_rust_proto::ledare::VoltagesReport;

use crate::arguments::{Block, Process};
use crate::spec_listing::unsimulated;

#[cfg(test)]
#[path = "inputs_tests.rs"]
mod tests;

/// A file's path by its path in the runfiles, None where they have none.
pub type Find<'a> = dyn Fn(&str) -> Option<PathBuf> + 'a;

/// The runfiles' locator of the program's files: a path by its path in the
/// runfiles, where it is there.
pub fn runfiles() -> impl Fn(&str) -> Option<PathBuf> {
    let files = runfiles::Runfiles::create().ok();
    move |rlocation: &str| {
        files
            .as_ref()?
            .rlocation(rlocation)
            .filter(|path| path.exists())
    }
}

/// Locates a path directly from the working directory (the execroot of a Bazel
/// action) where it exists, else in the runfiles. Checking the direct path
/// first ensures relative execroot paths are returned as given (rather than
/// joined under `RUNFILES_DIR`), while runfiles rlocations fall
/// through to `runfiles`. Unlike `runfiles`, this lets
/// `argument_files::expanded` open `@<path>` files given as execroot paths as
/// well as runfiles rlocations.
pub fn runfiles_or_path() -> impl Fn(&str) -> Option<PathBuf> {
    let from_runfiles = runfiles();
    move |path: &str| {
        let direct = PathBuf::from(path);
        if direct.exists() {
            return Some(direct);
        }
        from_runfiles(path)
    }
}

/// The file at `rlocation`, as table.py's `_located` takes it: an absolute
/// path as it is; another where `find` finds it, else as it is.
pub fn located(rlocation: &str, find: &Find<'_>) -> PathBuf {
    let path = Path::new(rlocation);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    find(rlocation).unwrap_or_else(|| path.to_path_buf())
}

/// What a block lists and takes on a process (`Listed`): its entries and
/// opt-outs, by check, of its extracted `CheckExceptions`; the checks whose
/// listed shortfall marks it unfinished; its `--unsimulated` lines, whole;
/// why it declines or overrides each of Ledare's estimates that it does,
/// by the estimate's name; what it takes of the estimates of a check's
/// figures there; its own figures for its classes' transients there, by
/// class; and whether it, or a block that it places, draws from a stick
/// diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub unfinishing: BTreeSet<String>,
    pub figure_checks: BTreeSet<String>,
    pub unsimulated: Vec<String>,
    pub estimates: Dict<String>,
    pub estimate_entries: Vec<EstimateEntry>,
    pub taken: Taken,
    pub transient_figures: Dict<TransientFigure>,
    pub diagram: bool,
    pub listed_entries: Dict<Dict<Entry>>,
    pub listed_unchecked: Dict<String>,
}

impl Listed {
    /// The block's entries of `check`, by item, none where it lists none.
    pub fn entries(&self, check: &str) -> Dict<Entry> {
        self.listed_entries.get(check).cloned().unwrap_or_default()
    }

    /// Why the block's `unchecked` says that `check` has nothing to read;
    /// "" where it doesn't name it.
    pub fn why_unchecked(&self, check: &str) -> &str {
        self.listed_unchecked.get(check).map_or("", String::as_str)
    }

    /// What the block's spec checks leave out, by kind, with why
    /// (`left_out`), or the refusal of its `--unsimulated` lines, where the
    /// line that reads it reads it.
    pub fn left_out(&self) -> Result<Vec<(String, String)>, String> {
        unsimulated(&self.unsimulated)
    }
}

/// A process's reports (`Reports`), each as its check's action wrote it;
/// None, or none, of a check that the block doesn't have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reports {
    pub drc: Option<DrcReport>,
    /// Every rule that a deck of DRC's action checked, of KLayout's report
    /// in the action's files (`drc_files`), by which DRC's verdict tells a
    /// listed rule that no longer fails from one that names none.
    pub drc_rules: Vec<String>,
    pub lvs: Option<LvsReport>,
    pub signoff: Option<SignoffReport>,
    pub matching: Option<MatchingReport>,
    pub symmetry: Option<SymmetryReport>,
    pub electromigration: Option<ElectromigrationReport>,
    pub voltages: Option<VoltagesReport>,
    pub resistor_currents: Option<ResistorCurrentsReport>,
    pub preferred_resistor_currents: Option<ResistorCurrentsReport>,
    pub high_voltage_wells: Option<HighVoltageWellsReport>,
    pub poly_currents: Option<PolyCurrentsReport>,
    pub narrow_poly: Option<PolyCurrentsReport>,
    pub hot_carriers: Option<HotCarriersReport>,
    pub diode_bias: Option<DiodeBiasReport>,
    /// The spec's reports before and after layout, a shard each, in their
    /// order, as the build compiled them to binary.
    pub spec: Vec<SpecReport>,
    pub postlayout: Vec<SpecReport>,
    /// The circuit that the layout's action drew, by which the guidelines
    /// that a spec's limit holds tell which blocks they are of.
    pub circuit: Option<Package>,
}

/// Ledare's own invariant check keys, which no PDK list declares and which
/// every process may list exceptions for alongside its list's checks and
/// pools' opt-out keys.
pub const INVARIANT_CHECKS: [&str; 4] = ["drops", "matching", "postlayout", "symmetry"];

/// Ledare's own invariant checks whose listed shortfall marks a block
/// unfinished on every PDK.
pub const INVARIANT_UNFINISHING: [&str; 1] = ["postlayout"];

/// Every check key a block may list exceptions for on a process whose PDK list
/// is `list`: Ledare's invariants, every non-spec-held entry of `list.checks`,
/// and every declared pool's non-empty `opt_out_key`.
pub fn valid_check_keys(list: &PdkList) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = INVARIANT_CHECKS.iter().map(|s| (*s).to_string()).collect();
    for entry in &list.checks {
        if !matches!(entry.kind, Some(CheckKind::SpecHeld(_))) {
            keys.insert(entry.key.clone());
        }
    }
    for pool in &list.pools {
        if !pool.opt_out_key.is_empty() {
            keys.insert(pool.opt_out_key.clone());
        }
    }
    keys
}

/// Every check key whose listed shortfall marks a block unfinished on a
/// process whose PDK list is `list`: Ledare's unfinishing invariants plus
/// every entry in `list.checks` with `unfinished = true`.
pub fn unfinishing_keys(list: &PdkList) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = INVARIANT_UNFINISHING
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for entry in &list.checks {
        if entry.unfinished {
            keys.insert(entry.key.clone());
        }
    }
    keys
}

/// Every check key whose accepted shortfalls state a ratio to a PDK figure on
/// a process whose PDK list is `list`: every entry in `list.checks` with
/// `shortfall_uses_figure = true`.
pub fn figure_check_keys(list: &PdkList) -> BTreeSet<String> {
    list.checks
        .iter()
        .filter(|entry| entry.shortfall_uses_figure)
        .map(|entry| entry.key.clone())
        .collect()
}

/// One direct laid-out child's decoded baseline on a process: its declared
/// field, Bazel target, reason-free `EffectiveInputs`, DRC report, sign-off
/// report, and pool-check reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChildBaselineInputs {
    pub field: String,
    pub target: String,
    pub inputs: EffectiveInputs,
    pub drc: Option<DrcReport>,
    pub signoff: Option<SignoffReport>,
    pub electromigration: Option<ElectromigrationReport>,
    pub voltages: Option<VoltagesReport>,
    pub hot_carriers: Option<HotCarriersReport>,
    pub resistor_currents: Option<ResistorCurrentsReport>,
    pub preferred_resistor_currents: Option<ResistorCurrentsReport>,
    pub poly_currents: Option<PolyCurrentsReport>,
    pub narrow_poly: Option<PolyCurrentsReport>,
    pub high_voltage_wells: Option<HighVoltageWellsReport>,
}

/// What the table reads of one process.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessInputs {
    pub pdk: String,
    /// The PDK's descriptor.
    pub descriptor: Pdk,
    /// What Ledare's planning reads of the PDK's simulator, empty where it
    /// names none.
    pub facts: SimulatorFacts,
    /// The PDK's compiled check and pool list (`PdkInfo.list`).
    pub list: PdkList,
    /// The configurations whose figures and sources the lines quote, each
    /// none where its run, or the PDK, gives none: the sign-off tool's,
    /// filled from the PDK's estimates as no block takes one, of the hazards
    /// that the sign-off program checks (`--config=signoff|...`); the DRC
    /// tool's judge configuration, which of a deck's rules report which
    /// hazard and the package's guidelines that Ledare's checks judge
    /// (`--config=drc|...`); the electromigration tool's limits, whose
    /// source its line names (`--config=electromigration|...`); and the
    /// matching invariant's figures, filled (`--matching-config`).
    pub signoff_tool: SignoffToolConfig,
    pub drc_judge: DrcJudgeConfig,
    pub electromigration: Electromigration,
    pub matching: MatchingFigures,
    pub reports: Reports,
    pub listed: Listed,
    /// The block's guideline declines there, by guideline ID, of its
    /// `--listed-guidelines` files, or the refusal of them, which the lines
    /// give where table.py reads them (`guidelines.listed_declines`).
    pub declines: Result<Vec<Decline>, String>,
    /// This target's reason-free `EffectiveInputs` on this process
    /// (`--self-inputs`), where provided.
    pub self_inputs: Option<EffectiveInputs>,
    /// Direct laid-out children's decoded baselines (`--child-inputs` and
    /// `--child-report`), in argument order.
    pub child_baselines: Vec<ChildBaselineInputs>,
}

impl Default for ProcessInputs {
    fn default() -> Self {
        ProcessInputs {
            pdk: String::new(),
            descriptor: Pdk::default(),
            facts: SimulatorFacts::default(),
            list: PdkList::default(),
            signoff_tool: SignoffToolConfig::default(),
            drc_judge: DrcJudgeConfig::default(),
            electromigration: Electromigration::default(),
            matching: MatchingFigures::default(),
            reports: Reports::default(),
            listed: Listed::default(),
            declines: Ok(Vec::new()),
            self_inputs: None,
            child_baselines: Vec::new(),
        }
    }
}

/// `bytes` decoded as a `T`, as Python's protobuf reads them: within
/// protobuf's 2 GiB, without buffa's budget of the memory that repeated
/// fields expand into, which a report of every net can pass.
fn decoded<T: Message>(bytes: &[u8]) -> Result<T, buffa::DecodeError> {
    build_decode::decode(bytes)
}

/// The bytes of the file at `path`, or Rust's `<path>: <io::Error>`.
fn bytes_of(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The report of `name` at `rlocations`, one, as its action wrote it,
/// binary; None for none (`_binary`). Refuses one that names no cell, as
/// the tests do.
fn binary<T: Message>(
    name: &str,
    rlocations: &[String],
    cell: impl Fn(&T) -> &str,
    find: &Find<'_>,
) -> Result<Option<T>, String> {
    let Some(rlocation) = rlocations.first() else {
        return Ok(None);
    };
    if rlocations.len() != 1 {
        return Err(format!(
            "{} reports where a check writes one",
            rlocations.len()
        ));
    }
    let report: T = decoded(&bytes_of(&located(rlocation, find))?)
        .map_err(|error| format!("{rlocation} is no {name}: {error}"))?;
    if cell(&report).is_empty() {
        return Err(format!("{rlocation} is no {name}: it names no cell"));
    }
    Ok(Some(report))
}

/// The spec's reports of `check`, each shard's binary, in their order.
fn spec_reports(
    process: &Process,
    check: &str,
    find: &Find<'_>,
) -> Result<Vec<SpecReport>, String> {
    process
        .reports(check)
        .iter()
        .map(|rlocation| {
            let path = located(rlocation, find);
            reports::decoded(&bytes_of(&path)?)
                .map_err(|error| format!("{}: {error}", path.display()))
        })
        .collect()
}

/// The circuit at `rlocations`, one, as the layout's action wrote it,
/// binary; None for none (`_package`). Refuses one that names no top
/// module.
fn package(rlocations: &[String], find: &Find<'_>) -> Result<Option<Package>, String> {
    let Some(rlocation) = rlocations.first() else {
        return Ok(None);
    };
    if rlocations.len() != 1 {
        return Err(format!(
            "{} circuits where a layout writes one",
            rlocations.len()
        ));
    }
    let package: Package = decoded(&bytes_of(&located(rlocation, find))?)
        .map_err(|error| format!("{rlocation} is no Package: {error}"))?;
    if package.top.is_empty() {
        return Err(format!("{rlocation} is no Package: it names no top module"));
    }
    Ok(Some(package))
}

/// The reports that `process` names (`read`), in table.py's order: DRC's,
/// the rules of each KLayout report in DRC's files that is there, LVS's,
/// the sign-off checks', matching's, symmetry's, electromigration's, the
/// voltages', the resistor currents' and their guideline's, the poly
/// currents' and narrow poly's, the hot carriers', the diode bias's, the
/// high-voltage wells', the spec's before and after layout, and the
/// circuit.
pub fn read(process: &Process, find: &Find<'_>) -> Result<Reports, String> {
    let paths = |check: &str| process.reports(check);
    let lyrdbs: Vec<PathBuf> = paths("drc_files")
        .iter()
        .map(|rlocation| located(rlocation, find).join("drc.lyrdb"))
        .collect();
    let drc = binary::<DrcReport>("DrcReport", paths("drc"), |r| &r.cell, find)?;
    let mut drc_rules = Vec::new();
    for lyrdb in lyrdbs.iter().filter(|path| path.exists()) {
        drc_rules.extend(read_categories(lyrdb)?);
    }
    Ok(Reports {
        drc,
        drc_rules,
        lvs: binary("LvsReport", paths("lvs"), |r: &LvsReport| &r.cell, find)?,
        signoff: binary(
            "SignoffReport",
            paths("signoff"),
            |r: &SignoffReport| &r.cell,
            find,
        )?,
        matching: binary(
            "MatchingReport",
            paths("matching"),
            |r: &MatchingReport| &r.cell,
            find,
        )?,
        symmetry: binary(
            "SymmetryReport",
            paths("symmetry"),
            |r: &SymmetryReport| &r.cell,
            find,
        )?,
        electromigration: binary(
            "ElectromigrationReport",
            paths("electromigration"),
            |r: &ElectromigrationReport| &r.cell,
            find,
        )?,
        voltages: binary(
            "VoltagesReport",
            paths("voltages"),
            |r: &VoltagesReport| &r.cell,
            find,
        )?,
        resistor_currents: binary(
            "ResistorCurrentsReport",
            paths("resistor_currents"),
            |r: &ResistorCurrentsReport| &r.cell,
            find,
        )?,
        preferred_resistor_currents: binary(
            "ResistorCurrentsReport",
            paths("preferred_resistor_currents"),
            |r: &ResistorCurrentsReport| &r.cell,
            find,
        )?,
        poly_currents: binary(
            "PolyCurrentsReport",
            paths("poly_currents"),
            |r: &PolyCurrentsReport| &r.cell,
            find,
        )?,
        narrow_poly: binary(
            "PolyCurrentsReport",
            paths("narrow_poly"),
            |r: &PolyCurrentsReport| &r.cell,
            find,
        )?,
        hot_carriers: binary(
            "HotCarriersReport",
            paths("hot_carriers"),
            |r: &HotCarriersReport| &r.cell,
            find,
        )?,
        diode_bias: binary(
            "DiodeBiasReport",
            paths("diode_bias"),
            |r: &DiodeBiasReport| &r.cell,
            find,
        )?,
        high_voltage_wells: binary(
            "HighVoltageWellsReport",
            paths("high_voltage_wells"),
            |r: &HighVoltageWellsReport| &r.cell,
            find,
        )?,
        spec: spec_reports(process, "spec", find)?,
        postlayout: spec_reports(process, "postlayout", find)?,
        circuit: package(paths("circuit"), find)?,
    })
}

/// A listing's refusal in the words that listing.py raised.
fn failure_words(failure: Failure<String>) -> String {
    match failure {
        Failure::Value(words)
        | Failure::Unreadable { words, .. }
        | Failure::Corrupt { words, .. }
        | Failure::Raised(words) => words,
    }
}

/// What the block lists on `process`, by check, and why it opts out of
/// each check that it does (`listing.listed`, `locate=_located`), validated
/// against `valid_checks` derived from the process's `PdkList` and Ledare's
/// invariants.
fn listed(
    valid_checks: &BTreeSet<String>,
    process: &Process,
    find: &Find<'_>,
) -> Result<(Dict<Dict<Entry>>, Dict<String>), String> {
    if process.listed.is_empty() {
        return Ok((Dict::new(), Dict::new()));
    }
    let arguments: Vec<&str> = process.listed.iter().map(String::as_str).collect();
    let checks: Vec<&str> = valid_checks.iter().map(String::as_str).collect();
    let mut reader = |rlocation: &str| {
        let path = located(rlocation, find);
        let words = path.display().to_string();
        std::fs::read(&path)
            .map(|bytes| (words, bytes))
            .map_err(|error| Unread {
                cause: String::new(),
                words: Some(format!("{}: {error}", path.display())),
            })
    };
    listing::listed(&arguments, &checks, &mut reader).map_err(failure_words)
}

/// The block's guideline declines of `process`, by guideline ID, each with
/// its outputs' counts and why, file after file (`guidelines.
/// listed_declines`, `locate=_located`), or the words of its ValueError: of
/// a file that can't be read, or doesn't decode, or whose declines
/// `guidelines::declines` refuses.
pub fn declines(process: &Process, find: &Find<'_>) -> Result<Vec<Decline>, String> {
    let mut found: Vec<Decline> = Vec::new();
    for rlocation in &process.listed_guidelines {
        let resolved = located(rlocation, find);
        let raw = std::fs::read(&resolved).map_err(|error| {
            format!(
                "cannot read GuidelineDeclines from {rlocation}: {}: {error}",
                resolved.display()
            )
        })?;
        let message: GuidelineDeclines = decoded(&raw).map_err(|_| {
            format!(
                "corrupt GuidelineDeclines in {}: Error parsing message with type \
                 'ledare.GuidelineDeclines'",
                resolved.display()
            )
        })?;
        let earlier: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
        let read = guidelines::declines(rlocation, &message.declines, &earlier)?;
        found.extend(read);
    }
    Ok(found)
}

/// The block's own figures for its devices' transients on `process`, by device
/// class, from its `--transient-figures` files (`listing::transient_figures`).
fn transient_figures(process: &Process, find: &Find<'_>) -> Result<Dict<TransientFigure>, String> {
    if process.transient_figures.is_empty() {
        return Ok(Dict::new());
    }
    let arguments: Vec<&str> = process
        .transient_figures
        .iter()
        .map(String::as_str)
        .collect();
    let mut reader = |rlocation: &str| {
        let path = located(rlocation, find);
        let words = path.display().to_string();
        std::fs::read(&path)
            .map(|bytes| (words, bytes))
            .map_err(|error| Unread {
                cause: String::new(),
                words: Some(format!("{}: {error}", path.display())),
            })
    };
    listing::transient_figures(&arguments, &mut reader).map_err(failure_words)
}

/// What the block takes of Ledare's estimates on `process`, with why, from
/// its extraction's file of every estimate there (`--estimates`,
/// `listing::taken`); none where it names none, of a block without an
/// exceptions file.
fn estimates_taken(process: &Process, find: &Find<'_>) -> Result<listing::Taken, String> {
    let arguments: Vec<String> = process
        .estimates
        .iter()
        .map(|rlocation| format!("{}|{rlocation}", process.pdk))
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let mut reader = |rlocation: &str| {
        let path = located(rlocation, find);
        let words = path.display().to_string();
        std::fs::read(&path)
            .map(|bytes| (words, bytes))
            .map_err(|error| Unread {
                cause: String::new(),
                words: Some(format!("{}: {error}", path.display())),
            })
    };
    listing::taken(&arguments, &process.pdk, &mut reader).map_err(failure_words)
}

/// The message of the file at `rlocation`, a `name`, or none where the
/// arguments name none.
fn configuration<T: Message + Default>(
    rlocation: Option<&str>,
    name: &str,
    find: &Find<'_>,
) -> Result<T, String> {
    let Some(rlocation) = rlocation else {
        return Ok(T::default());
    };
    decoded(&bytes_of(&located(rlocation, find))?)
        .map_err(|error| format!("{rlocation} is no {name}: {error}"))
}

/// The Rust table's file of `process` given by `flag`, by its path.
fn given<'a>(
    process: &'a Process,
    file: &'a Option<String>,
    flag: &str,
) -> Result<&'a str, String> {
    file.as_deref().ok_or_else(|| {
        format!(
            "--process={} has no {flag}: the Rust table's file of arguments gives it",
            process.pdk
        )
    })
}

/// What the table reads of `process` (`render`'s loop, up to its lines):
/// the PDK's list (`--list`), what the block lists there, the PDK's
/// descriptor and the configurations that its lines quote, every report,
/// and what the block takes of Ledare's estimates, refused in that order.
pub fn read_process(
    block: &Block,
    process: &Process,
    find: &Find<'_>,
) -> Result<ProcessInputs, String> {
    let list_rlocation = block.list(&process.pdk).ok_or_else(|| {
        format!(
            "--process={} has no --list: the Rust table's file of arguments gives it",
            process.pdk
        )
    })?;
    let list: PdkList = decoded(&bytes_of(&located(list_rlocation, find))?)
        .map_err(|error| format!("{list_rlocation} is no PdkList: {error}"))?;
    if list.name != process.pdk {
        return Err(format!(
            "{list_rlocation} is {}'s list, not {}'s",
            list.name, process.pdk
        ));
    }
    let valid_checks = valid_check_keys(&list);
    let unfinishing = unfinishing_keys(&list);
    let figure_checks = figure_check_keys(&list);

    let (listed_entries, listed_unchecked) = listed(&valid_checks, process, find)?;

    let rlocation = given(process, &process.descriptor, "--descriptor")?;
    let descriptor: Pdk = decoded(&bytes_of(&located(rlocation, find))?)
        .map_err(|error| format!("{rlocation} is no Pdk: {error}"))?;
    if descriptor.name != process.pdk {
        return Err(format!(
            "{rlocation} is {}'s descriptor, not {}'s",
            descriptor.name, process.pdk
        ));
    }
    let facts: SimulatorFacts = match &process.facts {
        Some(rlocation) => decoded(&bytes_of(&located(rlocation, find))?)
            .map_err(|error| format!("{rlocation} is no SimulatorFacts: {error}"))?,
        None => SimulatorFacts::default(),
    };
    let signoff_tool: SignoffToolConfig =
        configuration(process.config("signoff"), "SignoffToolConfig", find)?;
    let drc_judge: DrcJudgeConfig = configuration(process.config("drc"), "DrcJudgeConfig", find)?;
    let electromigration: Electromigration =
        configuration(process.config("electromigration"), "Electromigration", find)?;
    let matching_config: MatchingConfig =
        configuration(process.matching.as_deref(), "MatchingConfig", find)?;
    let matching = matching_config
        .matching
        .as_option()
        .cloned()
        .unwrap_or_default();

    let reports = read(process, find)?;

    let all = estimates_taken(process, find)?;
    let mut estimates = all.declined.clone();
    for (name, why) in &all.overridden.items {
        estimates.set(name, why.clone());
    }
    let names: HashSet<String> = if !list.estimates.is_empty() {
        list.estimates
            .iter()
            .filter(|e| e.fills.as_known() == Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF))
            .map(|e| e.name.clone())
            .collect()
    } else {
        block
            .read()
            .into_iter()
            .filter(|estimate| estimate.pdks.contains(&process.pdk))
            .map(|estimate| estimate.name.clone())
            .collect()
    };
    let taken = all.of(&names);
    let estimate_entries = list.estimates.clone();
    let transient_figures = transient_figures(process, find)?;
    let declines = declines(process, find);
    let self_inputs: Option<EffectiveInputs> = match &process.self_inputs {
        Some(rlocation) => Some(
            decoded(&bytes_of(&located(rlocation, find))?)
                .map_err(|error| format!("{rlocation} is no EffectiveInputs: {error}"))?,
        ),
        None => None,
    };
    let mut child_baselines: Vec<ChildBaselineInputs> =
        Vec::with_capacity(process.child_inputs.len());
    for (field, target, inputs_rloc) in &process.child_inputs {
        let inputs: EffectiveInputs = decoded(&bytes_of(&located(inputs_rloc, find))?)
            .map_err(|error| format!("{inputs_rloc} is no EffectiveInputs: {error}"))?;
        let child_paths = |family: &str| -> Vec<String> {
            process
                .child_reports
                .iter()
                .filter(|(f, fam, _)| f == field && fam == family)
                .map(|(_, _, path)| path.clone())
                .collect()
        };
        let check_child_pdk = |label: &str, rep_pdk: &str| -> Result<(), String> {
            if rep_pdk != process.pdk {
                return Err(format!(
                    "child {label} report for {field} ({target}) is for {rep_pdk}, not {}",
                    process.pdk
                ));
            }
            Ok(())
        };
        let drc: Option<DrcReport> = binary(
            "DrcReport",
            &child_paths("drc"),
            |r: &DrcReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = drc {
            check_child_pdk("drc", &rep.pdk)?;
        }
        let signoff: Option<SignoffReport> = binary(
            "SignoffReport",
            &child_paths("signoff"),
            |r: &SignoffReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = signoff {
            check_child_pdk("sign-off", &rep.pdk)?;
        }
        let electromigration: Option<ElectromigrationReport> = binary(
            "ElectromigrationReport",
            &child_paths("electromigration"),
            |r: &ElectromigrationReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = electromigration {
            check_child_pdk("electromigration", &rep.pdk)?;
        }
        let voltages: Option<VoltagesReport> = binary(
            "VoltagesReport",
            &child_paths("voltages"),
            |r: &VoltagesReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = voltages {
            check_child_pdk("voltages", &rep.pdk)?;
        }
        let hot_carriers: Option<HotCarriersReport> = binary(
            "HotCarriersReport",
            &child_paths("hot_carriers"),
            |r: &HotCarriersReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = hot_carriers {
            check_child_pdk("hot_carriers", &rep.pdk)?;
        }
        let resistor_currents: Option<ResistorCurrentsReport> = binary(
            "ResistorCurrentsReport",
            &child_paths("resistor_currents"),
            |r: &ResistorCurrentsReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = resistor_currents {
            check_child_pdk("resistor_currents", &rep.pdk)?;
        }
        let preferred_resistor_currents: Option<ResistorCurrentsReport> = binary(
            "ResistorCurrentsReport",
            &child_paths("preferred_resistor_currents"),
            |r: &ResistorCurrentsReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = preferred_resistor_currents {
            check_child_pdk("preferred_resistor_currents", &rep.pdk)?;
        }
        let poly_currents: Option<PolyCurrentsReport> = binary(
            "PolyCurrentsReport",
            &child_paths("poly_currents"),
            |r: &PolyCurrentsReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = poly_currents {
            check_child_pdk("poly_currents", &rep.pdk)?;
        }
        let narrow_poly: Option<PolyCurrentsReport> = binary(
            "PolyCurrentsReport",
            &child_paths("narrow_poly"),
            |r: &PolyCurrentsReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = narrow_poly {
            check_child_pdk("narrow_poly", &rep.pdk)?;
        }
        let high_voltage_wells: Option<HighVoltageWellsReport> = binary(
            "HighVoltageWellsReport",
            &child_paths("high_voltage_wells"),
            |r: &HighVoltageWellsReport| &r.cell,
            find,
        )?;
        if let Some(ref rep) = high_voltage_wells {
            check_child_pdk("high_voltage_wells", &rep.pdk)?;
        }
        child_baselines.push(ChildBaselineInputs {
            field: field.clone(),
            target: target.clone(),
            inputs,
            drc,
            signoff,
            electromigration,
            voltages,
            hot_carriers,
            resistor_currents,
            preferred_resistor_currents,
            poly_currents,
            narrow_poly,
            high_voltage_wells,
        });
    }
    Ok(ProcessInputs {
        declines,
        pdk: process.pdk.clone(),
        descriptor,
        facts,
        list,
        signoff_tool,
        drc_judge,
        electromigration,
        matching,
        reports,
        listed: Listed {
            unfinishing,
            figure_checks,
            unsimulated: block.unsimulated.clone(),
            estimates,
            estimate_entries,
            taken,
            transient_figures,
            diagram: block.diagram,
            listed_entries,
            listed_unchecked,
        },
        self_inputs,
        child_baselines,
    })
}
