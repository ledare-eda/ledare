// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table's command line, as table.py's `parse` and `main` read it, with
//! its files of arguments read in place (ledare/arguments.py's `expanded`,
//! the crate `argument_files`):
//! what the block is, what it takes of Ledare's estimates, and each
//! process's reports and listings, which `_signoff_table_arguments` in
//! ledare/ledare.bzl writes. The Rust table's own file adds what table.py
//! finds by itself (proposals/done/signoff_table_in_rust.md, "Dependencies"):
//!
//! ```text
//! --list=<pdk>|<rlocation>       each process's compiled `ledare.PdkList`
//!                                (`PdkInfo.list`), giving its check keys,
//!                                unfinishing entries, line order, titles,
//!                                omissions, unimplemented reasons and
//!                                spec-held guidelines
//! --estimate=<name>|<pdk>,...|<answers>|<unit>  each estimate of a check's
//!                                figures, as table.py's generated listings
//!                                give it (`_ESTIMATED`), its name, its PDKs,
//!                                the catalogue's field whose answer it
//!                                fills and its figures' unit
//! --estimate-reader=<reader>|<answers>,...
//!                                each reader of those, by the fields that
//!                                its estimates answer (`ESTIMATE_READERS`)
//! --descriptor=<rlocation>       after --process: the PDK's descriptor
//! --simulator-facts=<rlocation>  after --process: what Ledare's planning
//!                                reads of the PDK's simulator, a
//!                                SimulatorFacts, where it names a
//!                                simulator
//! --matching-config=<rlocation>  after --process: the PDK's matching
//!                                configuration, a MatchingConfig
//! --config=<family>|<rlocation>  after --process: the configuration of the
//!                                run of a report family whose lines read it
//!                                (`drc`, `signoff`, `electromigration`)
//! --self-inputs=<rlocation>      after --process: this target's reason-free
//!                                `EffectiveInputs` `.binpb`
//! --child-inputs=<field>|<target>|<rlocation>
//!                                after --process: a direct laid-out child's
//!                                reason-free `EffectiveInputs` `.binpb`
//! --child-report=<field>|<family>|<rlocation>
//!                                after --process: a direct laid-out child's
//!                                report `.binpb` for `family`
//! --data=<path>                  where to write the table's data, its
//!                                `SignoffTable`, binary, a path taken as
//!                                `--output` is
//! --only-process=<pdk>           keep only the named process(es), in the
//!                                block's order; repeatable (default: all)
//! ```
//!
//! and gives each process's spec shards compiled to binary. Each refusal is
//! table.py's ValueError's words, which its `main` prints, exiting 2.

use std::path::PathBuf;

use argument_files::expanded;

#[cfg(test)]
#[path = "arguments_tests.rs"]
mod tests;

/// How the program runs (`Options`): as `target`, its binary, printing the
/// table, or writing it to `output`; and, the Rust table's own, writing its
/// data, the `SignoffTable`, to `data`, and optionally keeping only
/// `only_processes`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub target: String,
    pub output: String,
    pub data: String,
    pub only_processes: Vec<String>,
}

/// An estimate of a check's figures (`--estimate`), as table.py's listings
/// give it (ledare/pdk/estimates.py's `Listed`): the PDKs that have it, the
/// field of the catalogue whose answer it fills, and its figures' unit, ""
/// of a rule's.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub name: String,
    pub pdks: Vec<String>,
    pub answers: String,
    pub unit: String,
}

/// What the table reads of a process (`Process`): each check's reports by
/// its key (`--report`), in the order first named, each by its path in the
/// runfiles; what the block lists there (`--listed`, `--listed-guidelines`,
/// `--transient-figures`), and what it takes of Ledare's estimates there, its
/// extraction's file of them (`--estimates`); and, the Rust table's own, the
/// PDK's descriptor, what Ledare's planning reads of its simulator
/// (`--simulator-facts`) and its matching configuration, and the
/// configurations of the runs whose lines read them, by their report
/// families (`--config`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pdk: String,
    pub reports: Vec<(String, Vec<String>)>,
    pub listed: Vec<String>,
    pub listed_guidelines: Vec<String>,
    pub transient_figures: Vec<String>,
    pub estimates: Vec<String>,
    pub descriptor: Option<String>,
    pub facts: Option<String>,
    pub matching: Option<String>,
    pub configs: Vec<(String, String)>,
    /// This target's reason-free `EffectiveInputs` `.binpb` (`--self-inputs`).
    pub self_inputs: Option<String>,
    /// Direct laid-out children's reason-free `EffectiveInputs` `.binpb`:
    /// `(field, target, path)` from `--child-inputs=<field>|<target>|<path>`.
    pub child_inputs: Vec<(String, String, String)>,
    /// Direct laid-out children's reports by family:
    /// `(field, family, path)` from `--child-report=<field>|<family>|<path>`.
    pub child_reports: Vec<(String, String, String)>,
}

impl Process {
    pub fn new(pdk: &str) -> Process {
        Process {
            pdk: pdk.to_string(),
            ..Process::default()
        }
    }

    /// The reports of `check`, none where it has none.
    pub fn reports(&self, check: &str) -> &[String] {
        self.reports
            .iter()
            .find(|(key, _)| key == check)
            .map_or(&[], |(_, paths)| paths.as_slice())
    }

    /// The configuration of the run of the report family `family`, if given.
    pub fn config(&self, family: &str) -> Option<&str> {
        self.configs
            .iter()
            .find(|(key, _)| key == family)
            .map(|(_, path)| path.as_str())
    }

    /// Whether `check` names any report, an empty list too.
    pub fn has(&self, check: &str) -> bool {
        self.reports.iter().any(|(key, _)| key == check)
    }

    fn report(&mut self, check: &str, path: &str) {
        match self.reports.iter_mut().find(|(key, _)| key == check) {
            Some((_, paths)) => paths.push(path.to_string()),
            None => self
                .reports
                .push((check.to_string(), vec![path.to_string()])),
        }
    }
}

/// What the table reads of a block or a variant (`Block`), and of each of
/// its processes, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub label: String,
    pub layout: bool,
    pub spec: bool,
    pub diagram: bool,
    /// Each process's compiled `ledare.PdkList`, by `(pdk, path)` from
    /// `--list=<pdk>|<path>`.
    pub lists: Vec<(String, String)>,
    pub unsimulated: Vec<String>,
    pub estimates: Vec<Estimate>,
    pub readers: Vec<(String, Vec<String>)>,
    pub processes: Vec<Process>,
}

impl Block {
    /// The `PdkList` path for `pdk`, if given via `--list`.
    pub fn list(&self, pdk: &str) -> Option<&str> {
        self.lists
            .iter()
            .find(|(name, _)| name == pdk)
            .map(|(_, path)| path.as_str())
    }
    /// The estimates that `reader` reads, in their names' order: those whose
    /// answers are of its fields, as its generated listing gives them
    /// (`<reader>_estimates_listing.ESTIMATES`).
    pub fn read_by(&self, reader: &str) -> Vec<&Estimate> {
        let Some((_, answers)) = self.readers.iter().find(|(name, _)| name == reader) else {
            return Vec::new();
        };
        self.estimates
            .iter()
            .filter(|estimate| answers.contains(&estimate.answers))
            .collect()
    }

    /// Every estimate that a reader reads, in their names' order: table.py's
    /// `_ESTIMATED`, the readers' listings together.
    pub fn read(&self) -> Vec<&Estimate> {
        self.estimates
            .iter()
            .filter(|estimate| {
                self.readers
                    .iter()
                    .any(|(_, answers)| answers.contains(&estimate.answers))
            })
            .collect()
    }

    /// Keeps only the processes named in `pdks`, in the block's order. Empty
    /// `pdks` keeps all processes. Refuses a PDK that isn't among the block's.
    pub fn only_processes(&self, pdks: &[String]) -> Result<Block, String> {
        if pdks.is_empty() {
            return Ok(self.clone());
        }
        for pdk in pdks {
            if !self.processes.iter().any(|process| process.pdk == *pdk) {
                let who = if self.label.is_empty() {
                    "the block"
                } else {
                    self.label.as_str()
                };
                let available: Vec<&str> = self
                    .processes
                    .iter()
                    .map(|process| process.pdk.as_str())
                    .collect();
                let listed = if available.is_empty() {
                    "none".to_string()
                } else {
                    available.join(", ")
                };
                return Err(format!(
                    "--only-process={pdk} names no process of {who}: {listed}"
                ));
            }
        }
        let mut kept = self.clone();
        kept.processes
            .retain(|process| pdks.iter().any(|wanted| wanted == &process.pdk));
        Ok(kept)
    }
}

/// The flags that name a process's file, which come after `--process`.
const PROCESS_FLAGS: [&str; 12] = [
    "--report",
    "--listed",
    "--listed-guidelines",
    "--transient-figures",
    "--estimates",
    "--descriptor",
    "--simulator-facts",
    "--matching-config",
    "--config",
    "--self-inputs",
    "--child-inputs",
    "--child-report",
];

/// The options and the block that `argv` give, its files of arguments read
/// already (`parse`): the ValueError's words of an argument that it doesn't
/// take, of a process's line before any process, and of a listing of a
/// check that `--check` doesn't name.
pub fn parse(argv: &[String]) -> Result<(Options, Block), String> {
    let mut options = Options::default();
    let mut block = Block::default();
    for argument in argv {
        let (name, value) = argument.split_once('=').unwrap_or((argument, ""));
        match argument.as_str() {
            "--layout" => block.layout = true,
            "--spec" => block.spec = true,
            "--diagram" => block.diagram = true,
            _ => match name {
                "--target" => options.target = value.to_string(),
                "--output" => options.output = value.to_string(),
                "--data" => options.data = value.to_string(),
                "--only-process" => {
                    if value.is_empty() {
                        return Err(format!("{argument} names no process"));
                    }
                    options.only_processes.push(value.to_string());
                }
                "--block" => block.label = value.to_string(),
                "--list" => {
                    let (pdk, path) = value.split_once('|').unwrap_or((value, ""));
                    if !value.contains('|') || pdk.is_empty() || path.is_empty() {
                        return Err(format!("{argument} isn't --list=<pdk>|<rlocation>"));
                    }
                    if block.list(pdk).is_some() {
                        return Err(format!("{argument}: --list of {pdk} is given already"));
                    }
                    block.lists.push((pdk.to_string(), path.to_string()));
                }
                "--unsimulated" => block.unsimulated.push(value.to_string()),
                "--estimate" => block.estimates.push(estimate(argument, value)?),
                "--estimate-reader" => {
                    let (reader, answers) = value.split_once('|').ok_or_else(|| {
                        format!("{argument} isn't --estimate-reader=<reader>|<answers>")
                    })?;
                    block.readers.push((reader.to_string(), listed(answers)));
                }
                "--process" => block.processes.push(Process::new(value)),
                _ if PROCESS_FLAGS.contains(&name) => {
                    let Some(process) = block.processes.last_mut() else {
                        return Err(format!("{argument} names no process: give --process first"));
                    };
                    of_process(process, argument, name, value)?;
                }
                _ => return Err(format!("{argument}: no such argument")),
            },
        }
    }
    for process in &block.processes {
        if !process.child_inputs.is_empty() && process.self_inputs.is_none() {
            return Err(format!(
                "--child-inputs for {} requires --self-inputs",
                process.pdk
            ));
        }
        for (field, family, _) in &process.child_reports {
            if !process.child_inputs.iter().any(|(f, _, _)| f == field) {
                return Err(format!(
                    "--child-report of {field}|{family} for {} requires --child-inputs for {field}",
                    process.pdk
                ));
            }
        }
        if process.listed.is_empty() {
            continue;
        }
        if block.list(&process.pdk).is_none() {
            return Err(format!(
                "--listed for {} requires --list={}|<rlocation> to declare valid check keys",
                process.pdk, process.pdk
            ));
        }
        for item in &process.listed {
            let (_, rlocation) = item.split_once('|').unwrap_or((item, ""));
            if !item.contains('|') || rlocation.is_empty() {
                return Err(format!("--listed={item} isn't <check>|<rlocation>"));
            }
        }
    }
    Ok((options, block))
}

/// A process's file, of one of `PROCESS_FLAGS`.
fn of_process(
    process: &mut Process,
    argument: &str,
    name: &str,
    value: &str,
) -> Result<(), String> {
    match name {
        "--report" => {
            let (check, path) = value.split_once('|').unwrap_or((value, ""));
            if !value.contains('|') || path.is_empty() {
                return Err(format!("{argument} isn't --report=<check>|<rlocation>"));
            }
            process.report(check, path);
        }
        "--listed" => process.listed.push(value.to_string()),
        "--listed-guidelines" => process.listed_guidelines.push(value.to_string()),
        "--transient-figures" => process.transient_figures.push(value.to_string()),
        "--estimates" => process.estimates.push(value.to_string()),
        "--config" => {
            let (family, path) = value.split_once('|').unwrap_or((value, ""));
            if !value.contains('|') || family.is_empty() || path.is_empty() {
                return Err(format!("{argument} isn't --config=<family>|<rlocation>"));
            }
            if process.config(family).is_some() {
                return Err(format!(
                    "{argument}: --config of {family} of {} is given already",
                    process.pdk
                ));
            }
            process.configs.push((family.to_string(), path.to_string()));
        }
        "--self-inputs" => {
            if value.is_empty() {
                return Err(format!("{argument} isn't --self-inputs=<rlocation>"));
            }
            if process.self_inputs.is_some() {
                return Err(format!(
                    "{argument}: --self-inputs of {} is given already",
                    process.pdk
                ));
            }
            process.self_inputs = Some(value.to_string());
        }
        "--child-inputs" => {
            let parts: Vec<&str> = value.split('|').collect();
            let [field, target, path] = parts.as_slice() else {
                return Err(format!(
                    "{argument} isn't --child-inputs=<field>|<target>|<rlocation>"
                ));
            };
            if field.is_empty() || target.is_empty() || path.is_empty() {
                return Err(format!(
                    "{argument} isn't --child-inputs=<field>|<target>|<rlocation>"
                ));
            }
            if process.child_inputs.iter().any(|(f, _, _)| f == field) {
                return Err(format!(
                    "{argument}: --child-inputs of {field} of {} is given already",
                    process.pdk
                ));
            }
            process.child_inputs.push((
                (*field).to_string(),
                (*target).to_string(),
                (*path).to_string(),
            ));
        }
        "--child-report" => {
            let parts: Vec<&str> = value.split('|').collect();
            let [field, family, path] = parts.as_slice() else {
                return Err(format!(
                    "{argument} isn't --child-report=<field>|<family>|<rlocation>"
                ));
            };
            if field.is_empty() || family.is_empty() || path.is_empty() {
                return Err(format!(
                    "{argument} isn't --child-report=<field>|<family>|<rlocation>"
                ));
            }
            if process
                .child_reports
                .iter()
                .any(|(f, fam, _)| f == field && fam == family)
            {
                return Err(format!(
                    "{argument}: --child-report of {field}|{family} of {} is given already",
                    process.pdk
                ));
            }
            process.child_reports.push((
                (*field).to_string(),
                (*family).to_string(),
                (*path).to_string(),
            ));
        }
        _ => {
            let given = match name {
                "--simulator-facts" => &mut process.facts,
                "--matching-config" => &mut process.matching,
                _ => &mut process.descriptor,
            };
            if given.is_some() {
                return Err(format!(
                    "{argument}: {name} of {} is given already",
                    process.pdk
                ));
            }
            *given = Some(value.to_string());
        }
    }
    Ok(())
}

/// An estimate of `--estimate=<name>|<pdk>,...|<answers>|<unit>`.
fn estimate(argument: &str, value: &str) -> Result<Estimate, String> {
    let parts: Vec<&str> = value.splitn(4, '|').collect();
    let [name, pdks, answers, unit] = parts.as_slice() else {
        return Err(format!(
            "{argument} isn't --estimate=<name>|<pdk>,...|<answers>|<unit>"
        ));
    };
    if name.is_empty() {
        return Err(format!("{argument} names no estimate"));
    }
    Ok(Estimate {
        name: name.to_string(),
        pdks: listed(pdks),
        answers: answers.to_string(),
        unit: unit.to_string(),
    })
}

/// The names of a comma-separated list, none of an empty one.
fn listed(names: &str) -> Vec<String> {
    names
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// The options and the block of the program's command line, as table.py's
/// `main` reads them before it renders: `argv` expanded (`expanded`) and
/// parsed (`parse`), and refused without `--target`, each refusal the words
/// that it prints, exiting 2.
pub fn read_command(
    argv: &[String],
    find: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<(Options, Block), String> {
    let (options, block) = parse(&expanded(argv, find)?)?;
    if options.target.is_empty() {
        return Err("give --target".into());
    }
    Ok((options, block))
}
