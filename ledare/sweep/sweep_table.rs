// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table of a sweep of Bazel targets (`ledare_sweep`): a `SweepReport`
//! assembled of its variants' reports (`record`), rendered as the in-process
//! sweep's `table` rendered a sweep's (`render`), with the same columns,
//! legends and lists, to the byte, as sweep_table.py wrote them before this
//! crate (proposals/done/bazel_sweeps.md, step 3).
//!
//! Two programs run it. `<name>_all`'s action gives it each entry's report
//! (`--report`), where every report built. The reader, `<name>_table`,
//! reads a build's event file (`--events`) by the sweep's manifest
//! (`--manifest`), the reports that built and each failure, as `events`
//! attributes them: a report's failure is its own check's, in its column,
//! as its record's field for it holds it, the variant's other columns
//! standing; the failure of one of a variant's own targets is the
//! variant's error, once.
//!
//! ```text
//! bazel build --keep_going --build_event_json_file=/tmp/widths.json \
//!   //scratch/sweeps/inverter:widths
//! bazel run //scratch/sweeps/inverter:widths_table -- --events=/tmp/widths.json
//! ```

pub mod events;
pub mod record;
pub mod render;
pub mod textproto;

#[cfg(test)]
#[path = "events_tests.rs"]
mod events_tests;

#[cfg(test)]
#[path = "sweep_table_tests.rs"]
mod sweep_table_tests;

#[cfg(test)]
#[path = "in_process_tests.rs"]
mod in_process_tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, Message};
use exceptions_rust_proto::ledare::{TakenEstimates, TransientFigures};
use runfiles::Runfiles;
use shortfalls_rust_proto::ledare::{BlockTransientFigure, BlockTransientFigures};
use sweep_rust_proto::ledare::SweepManifest;

use crate::render::{Counting, Error, PoolCheck};

/// The sweep's own entry, of no variant's, of its estimates: its
/// extraction's files of what its exceptions file declines and overrides,
/// which its record names (`ledare_sweep`'s `exceptions`).
const ESTIMATES: (&str, &str) = ("", "estimates");

/// The sweep's own entry, of no variant's, of its PDK: its file of what the
/// PDK gives (`SweepPdk`), its own, and the block's figures for its
/// transients, its report.
const PDK: (&str, &str) = ("", events::PDK);

/// The tests' programs that count a check's shortfalls, by their paths in
/// the runfiles, in Ledare's repository by its module's name.
const READING: &str = "ledare/ledare/signoff/reading_tests/reading";
const ANSWERS: &str = "ledare/ledare/signoff/answers_tests/answers_reading";

const USAGE: &str = "usage: sweep_table [-h] --block BLOCK --pdk PDK [--pool-check POOL_CHECKS] \
[--no-layout] [--transient-figures TRANSIENT_FIGURES] [--transient-figures-file \
TRANSIENT_FIGURES_FILE] [--variant VARIANTS] [--report REPORTS] [--entry ENTRIES] [--events \
EVENTS] [--manifest MANIFEST] [--child CHILDREN] [--target TARGETS] [--sweep-estimates-file SWEEP_ESTIMATES_FILE] \
[--table TABLE] [--record RECORD]";

const HELP: &str = "Writes the table of a sweep of Bazel targets (ledare_sweep).

options:
  -h, --help            show this help message and exit
  --block BLOCK         the swept block's label
  --pdk PDK
  --pool-check POOL_CHECKS
                        check|program module|[cells], each check that `volts` counts
  --no-layout           the sweep draws no layout (layout = False): no column of a layout's
                        checks
  --transient-figures TRANSIENT_FIGURES
                        the block's figures for its devices' transients on the PDK, by its
                        path in the runfiles
  --transient-figures-file TRANSIENT_FIGURES_FILE
                        the same, by its path, of the table's action
  --variant VARIANTS    the sweep's variants, in its order, of the table's action
  --report REPORTS      variant|check|path, each file of each report, of the table's action
  --entry ENTRIES       variant|check|path, each entry's own file, of a key's entry or the
                        PDK's, of the table's action
  --events EVENTS       a build's event file (--build_event_json_file), which the reader reads
                        by the manifest
  --manifest MANIFEST   the sweep's manifest, `<name>_manifest.txtpb`, by its path in the
                        runfiles, or absolute
  --child CHILDREN      variant|field|label, each variant's child variant
  --target TARGETS      variant|label, each variant's own target, which its spec reports name
  --sweep-estimates-file SWEEP_ESTIMATES_FILE
                        what the sweep's own file declines and overrides of the PDK package's
                        estimates of a kind, a TakenEstimates, by its path, of the table's action;
                        the reader reads them by the build's events
  --table TABLE         where to write the table
  --record RECORD       where to write the record, a SweepReport";

/// The options that take a value, and the one that takes none.
const VALUED: [&str; 16] = [
    "--block",
    "--pdk",
    "--pool-check",
    "--transient-figures",
    "--transient-figures-file",
    "--variant",
    "--report",
    "--entry",
    "--events",
    "--manifest",
    "--child",
    "--target",
    "--sweep-estimates-file",
    "--table",
    "--record",
    "--help",
];

/// The table program's command line, as sweep_table.py's `parser` reads
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    pub block: String,
    pub pdk: String,
    pub pool_checks: Vec<String>,
    pub layout: bool,
    pub transient_figures: Option<String>,
    pub transient_figures_file: Option<String>,
    pub variants: Vec<String>,
    pub reports: Vec<String>,
    pub entries: Vec<String>,
    pub events: Option<String>,
    pub manifest: Option<String>,
    pub children: Vec<String>,
    pub targets: Vec<String>,
    pub sweep_estimates_files: Vec<String>,
    pub table: Option<String>,
    pub record: Option<String>,
}

/// How the program ends without writing a table: argparse's usage error,
/// its help, or an error.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Usage(String),
    Help,
    Failed(String),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Stop::Failed(error.0)
    }
}

fn runfiles() -> Result<Runfiles, Stop> {
    Runfiles::create().map_err(|error| Stop::Failed(format!("no runfiles: {error}")))
}

/// A file of Ledare's own runfiles, by its path there through Ledare's
/// repository's name, `ledare/...`, which the repository mapping resolves,
/// made absolute, as a tests' program runs in a directory of its own.
fn own_runfile(path: &str) -> Option<PathBuf> {
    let files = Runfiles::create().ok()?;
    let found = runfiles::rlocation!(files, path).filter(|found| found.exists())?;
    std::path::absolute(found).ok()
}

/// A file of the runfiles by its path there, as a rule writes it
/// (`rlocationpath`), or the error that it isn't.
fn runfile(path: &str) -> Result<PathBuf, Stop> {
    let files = runfiles()?;
    match files.rlocation(path) {
        Some(found) if found.exists() => Ok(found),
        _ => Err(Stop::Failed(format!("{path} is not in the runfiles"))),
    }
}

/// `argv` with each `@<rlocation>` in it read as a file of arguments, one
/// a line, named by its path in the runfiles, as ledare/arguments.py's
/// `parse` reads them, a file's own `@` lines too.
fn expanded(argv: &[String]) -> Result<Vec<String>, Stop> {
    if argv.iter().any(|arg| arg == "@") {
        return Err(Stop::Usage(
            "@ names no file of arguments: give its path, @<rlocation>".to_owned(),
        ));
    }
    let mut out = Vec::new();
    for arg in argv {
        match arg.strip_prefix('@') {
            Some(rlocation) => {
                let path = runfile(rlocation)?;
                out.extend(lines_of(&path)?);
            }
            None => out.push(arg.clone()),
        }
    }
    Ok(out)
}

/// A file of arguments' lines, and those of the files that its own `@`
/// lines name, by their paths, as argparse reads them.
fn lines_of(path: &Path) -> Result<Vec<String>, Stop> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| Stop::Failed(format!("{}: {error}", path.display())))?;
    let mut out = Vec::new();
    for line in python_format::splitlines(&text) {
        match line.strip_prefix('@') {
            Some(nested) => out.extend(lines_of(Path::new(nested))?),
            None => out.push(line.to_owned()),
        }
    }
    Ok(out)
}

/// `argv` parsed as argparse parses sweep_table.py's command line: each
/// option as `--name=value` or `--name value`, by its name or a prefix of
/// it that names it alone.
pub fn parse(argv: &[String]) -> Result<Arguments, Stop> {
    let argv = expanded(argv)?;
    let options: Vec<&str> = VALUED.iter().copied().chain(["--no-layout"]).collect();
    let mut found = Arguments {
        layout: true,
        ..Default::default()
    };
    let mut block = None;
    let mut pdk = None;
    let mut at = 0;
    while at < argv.len() {
        let arg = &argv[at];
        at += 1;
        if arg == "-h" {
            return Err(Stop::Help);
        }
        let Some(_) = arg.strip_prefix("--") else {
            return Err(Stop::Usage(format!("unrecognized arguments: {arg}")));
        };
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        let name = if options.contains(&name) {
            name
        } else {
            let matching: Vec<&str> = options
                .iter()
                .copied()
                .filter(|option| option.starts_with(name))
                .collect();
            match matching.as_slice() {
                [one] => *one,
                [] => return Err(Stop::Usage(format!("unrecognized arguments: {arg}"))),
                many => {
                    return Err(Stop::Usage(format!(
                        "ambiguous option: {name} could match {}",
                        many.join(", ")
                    )));
                }
            }
        };
        if name == "--help" {
            return Err(Stop::Help);
        }
        if name == "--no-layout" {
            if inline.is_some() {
                return Err(Stop::Usage(format!(
                    "argument --no-layout: ignored explicit argument '{}'",
                    inline.unwrap_or_default()
                )));
            }
            found.layout = false;
            continue;
        }
        let value = match inline {
            Some(value) => value,
            None => {
                let Some(value) = argv
                    .get(at)
                    .filter(|value| !value.starts_with("--") || value.as_str() == "--")
                else {
                    return Err(Stop::Usage(format!(
                        "argument {name}: expected one argument"
                    )));
                };
                at += 1;
                value.clone()
            }
        };
        match name {
            "--block" => block = Some(value),
            "--pdk" => pdk = Some(value),
            "--pool-check" => found.pool_checks.push(value),
            "--transient-figures" => found.transient_figures = Some(value),
            "--transient-figures-file" => found.transient_figures_file = Some(value),
            "--variant" => found.variants.push(value),
            "--report" => found.reports.push(value),
            "--entry" => found.entries.push(value),
            "--events" => found.events = Some(value),
            "--manifest" => found.manifest = Some(value),
            "--child" => found.children.push(value),
            "--target" => found.targets.push(value),
            "--sweep-estimates-file" => found.sweep_estimates_files.push(value),
            "--table" => found.table = Some(value),
            _ => found.record = Some(value),
        }
    }
    let missing: Vec<&str> = [("--block", &block), ("--pdk", &pdk)]
        .into_iter()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name)
        .collect();
    if !missing.is_empty() {
        return Err(Stop::Usage(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    found.block = block.unwrap_or_default();
    found.pdk = pdk.unwrap_or_default();
    Ok(found)
}

/// A file that an argument names: an absolute path, as given, or one in
/// the runfiles, by its path there.
fn located(path: &str) -> Result<PathBuf, Stop> {
    if Path::new(path).is_absolute() {
        return Ok(PathBuf::from(path));
    }
    runfile(path)
}

/// `path` relative to where `bazel run` was invoked, or to the working
/// directory of an action.
fn user_path(path: &str) -> PathBuf {
    let base = std::env::var_os("BUILD_WORKING_DIRECTORY").unwrap_or_else(|| ".".into());
    PathBuf::from(base).join(path)
}

fn read(path: &Path) -> Result<Vec<u8>, Stop> {
    std::fs::read(path).map_err(|error| Stop::Failed(format!("{}: {error}", path.display())))
}

fn decoded<M: Message + Default>(bytes: &[u8], path: &Path) -> Result<M, Stop> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|error| Stop::Failed(format!("{}: {error}", path.display())))
}

/// The block's own figures for its devices' transients, by device class,
/// from its extraction's file of them (`TransientFigures`), its path and the
/// bytes that the reader read of it, as the tests' program reads them
/// (`BlockTransientFigures`), each class once, at its last figure, in the
/// order that first names it; none without a file.
pub fn figures_of(file: Option<(&Path, &[u8])>) -> Result<BlockTransientFigures, Stop> {
    let mut figures = BlockTransientFigures::default();
    let Some((path, bytes)) = file else {
        return Ok(figures);
    };
    let found: TransientFigures = decoded(bytes, path)?;
    for figure in &found.figures {
        let held = BlockTransientFigure {
            device_class: figure.device_class.clone(),
            peak: figure.peak,
            duty: figure.duty,
            why: figure.why.clone(),
            ..Default::default()
        };
        match figures
            .figures
            .iter_mut()
            .find(|known| known.device_class == figure.device_class)
        {
            Some(known) => *known = held,
            None => figures.figures.push(held),
        }
    }
    Ok(figures)
}

/// `words` after the lines that `into` holds, each a line of its own.
fn joined(into: &mut String, words: &str) {
    if !into.is_empty() {
        into.push('\n');
    }
    into.push_str(words);
}

/// `found` split as Python's `found.split("|", 2)` unpacked into three,
/// or the error of fewer.
fn split3(found: &str) -> Result<(String, String, String), Stop> {
    let parts: Vec<&str> = found.splitn(3, '|').collect();
    match parts.as_slice() {
        [first, second, third] => Ok((
            (*first).to_owned(),
            (*second).to_owned(),
            (*third).to_owned(),
        )),
        _ => Err(Stop::Failed(format!(
            "not enough values to unpack (expected 3, got {})",
            parts.len()
        ))),
    }
}

/// The program, on its parsed arguments: its table and its record written
/// where they are asked for, and the table printed of an event file.
pub fn run(args: &Arguments, out: &mut dyn std::io::Write) -> Result<(), Stop> {
    // Each report's file, of the arguments or of a build's events, read when
    // it is parsed, one file at a time, and what the table needs of it kept,
    // never its bytes (`record::Loaded`), so that the reader holds one file's
    // bytes at a time, and each file once, though several entries name it; of
    // a build's events, its bytes held to the build's digest of it each time.
    // Each entry's own file, which names its runs, parsed once, as given.
    let mut figures = match (&args.transient_figures_file, &args.transient_figures) {
        (Some(file), _) if !file.is_empty() => Some(record::Loaded::given(PathBuf::from(file))),
        (_, Some(runfile)) if !runfile.is_empty() => Some(record::Loaded::given(located(runfile)?)),
        _ => None,
    };
    let pool_checks = args
        .pool_checks
        .iter()
        .map(|found| PoolCheck::parse(found))
        .collect::<Result<Vec<_>, _>>()?;
    let mut reports = Vec::new();
    for found in &args.reports {
        let (variant, check, path) = split3(found)?;
        reports.push((variant, check, record::Loaded::given(PathBuf::from(path))));
    }
    let mut owns = Vec::new();
    for found in &args.entries {
        let (variant, check, path) = split3(found)?;
        let own = record::Own::read(&variant, &check, &record::Loaded::given(path.into()))?;
        owns.push((variant, check, own));
    }
    let mut variants = args.variants.clone();
    let mut failures = BTreeMap::new();
    let mut causes = BTreeMap::new();
    let mut diagnostics = BTreeMap::new();
    let mut sweep = None;
    let mut errors = BTreeMap::new();
    let mut estimate_files: Vec<record::Loaded> = args
        .sweep_estimates_files
        .iter()
        .map(|path| record::Loaded::given(PathBuf::from(path)))
        .collect();
    let mut estimates_error = String::new();
    let mut pdk_error = String::new();
    let events = args.events.as_deref().filter(|events| !events.is_empty());
    if let Some(events) = events {
        let Some(manifest) = args
            .manifest
            .as_deref()
            .filter(|manifest| !manifest.is_empty())
        else {
            return Err(Stop::Failed(
                "--events needs the sweep's --manifest".to_owned(),
            ));
        };
        let manifest_path = located(manifest)?;
        let text = String::from_utf8(read(&manifest_path)?)
            .map_err(|_| Stop::Failed(format!("{}: not UTF-8", manifest_path.display())))?;
        let manifest: SweepManifest = record::parsed(
            "ledare.SweepManifest",
            &text,
            &manifest_path.display().to_string(),
        )?;
        let found = events::read(&user_path(events), &manifest)?;
        reports.extend(found.reports);
        owns.extend(found.entries);
        failures = found.failures;
        causes = found.causes;
        diagnostics = found.diagnostics;
        sweep = Some((manifest.sweep.clone(), manifest.pdk.clone()));
        errors = found.errors;
        // The sweep's own estimates' and its PDK's entries' failures, apart
        // from the variants' reports', so that every other check renders.
        estimates_error = failures
            .remove(&(ESTIMATES.0.to_owned(), ESTIMATES.1.to_owned()))
            .unwrap_or_default();
        pdk_error = failures
            .remove(&(PDK.0.to_owned(), PDK.1.to_owned()))
            .unwrap_or_default();
        // Each of the manifest's that the arguments don't name, as
        // sweep_table.py's comprehension of them chose them.
        let given = variants.clone();
        variants.extend(
            manifest
                .variants
                .iter()
                .filter(|name| !given.contains(name))
                .cloned(),
        );
    }
    // The sweep's own estimates, and the block's figures for its transients
    // of its PDK's entry, where they built, apart from the variants'
    // reports; and what each key's entry and the PDK's say, by which each
    // key's report and failure fill the field of the record that its run's
    // report fills.
    let mut variant_reports = Vec::new();
    for (variant, check, file) in reports {
        let place = (variant.as_str(), check.as_str());
        if place == ESTIMATES {
            estimate_files.push(file);
        } else if place == PDK {
            if figures.is_none() {
                figures = Some(file);
            }
        } else {
            variant_reports.push((variant, check, file));
        }
    }
    let mut keyed = record::Keyed::of(owns);
    if let Some((label, pdk)) = &sweep {
        keyed.of_sweep(label, pdk);
    }
    let placed = record::by_field(variant_reports, failures, &causes, &keyed);
    let children = args
        .children
        .iter()
        .map(|found| split3(found))
        .collect::<Result<Vec<_>, _>>()?;
    // Of a build's events, a file whose bytes aren't the build's when the
    // reader reads them, as a later build replaced it after the reader
    // verified it, is its entry's failure, as one that the events name that
    // didn't build.
    let mut estimates = Vec::new();
    for file in &estimate_files {
        match file.taken()? {
            Ok(bytes) => estimates.push(decoded::<TakenEstimates>(&bytes, &file.path)?),
            Err(why) => joined(&mut estimates_error, &why),
        }
    }
    let figures = match &figures {
        None => figures_of(None)?,
        Some(file) => match file.taken()? {
            Ok(bytes) => figures_of(Some((&file.path, &bytes)))?,
            Err(why) => {
                joined(&mut pdk_error, &why);
                figures_of(None)?
            }
        },
    };
    // The block's own label, which the PDK's entry states, else the one
    // that the sweep names it by.
    let block = keyed
        .pdk
        .as_ref()
        .map(|pdk| pdk.block.clone())
        .filter(|block| !block.is_empty())
        .unwrap_or_else(|| args.block.clone());
    let mut report = record::assemble(
        &block,
        &args.pdk,
        &variants,
        &placed.reports,
        &placed.failures,
        &errors,
        &children,
        &estimates,
    )?;
    record::name_failures(&mut report, &placed.named);
    record::name_diagnostics(&mut report, &diagnostics);
    record::carry_statuses(&mut report, &keyed, &args.pdk);
    record::name_targets(&mut report, &args.targets)?;
    report.estimates_error = estimates_error;
    report.pdk_error = pdk_error;
    // The tests' programs, by their paths in the runfiles, or as named
    // where they aren't, which a count then can't run, as the in-process sweep's
    // `counted` says.
    let counting = Counting {
        reading: own_runfile(READING).unwrap_or_else(|| PathBuf::from(READING)),
        answers: own_runfile(ANSWERS).unwrap_or_else(|| PathBuf::from(ANSWERS)),
        figures: figures.encode_to_vec(),
    };
    let mut lines = vec![render::table(
        &report,
        &pool_checks,
        &counting,
        args.layout,
    )?];
    lines.extend(record::child_lines(&report));
    lines.extend(record::estimates_lines(&report));
    lines.extend(record::pdk_lines(&report));
    let text = lines.join("\n");
    let write = |path: &str, bytes: &[u8]| {
        let path = user_path(path);
        std::fs::write(&path, bytes)
            .map_err(|error| Stop::Failed(format!("{}: {error}", path.display())))
    };
    if let Some(table) = args.table.as_deref().filter(|table| !table.is_empty()) {
        write(table, format!("{text}\n").as_bytes())?;
    }
    if let Some(path) = args.record.as_deref().filter(|record| !record.is_empty()) {
        write(path, record::text("ledare.SweepReport", &report).as_bytes())?;
    }
    if events.is_some() {
        writeln!(out, "{text}").map_err(|error| Stop::Failed(error.to_string()))?;
    }
    Ok(())
}

/// Where a sweep's reader, `<name>_table`, finds its file of arguments in
/// its runfiles, by tree or by manifest, a root symlink of its own
/// (`_sweep_reader` in ledare/ledare.bzl), where `bazel run` names none in
/// `LEDARE_SWEEP_TABLE_ARGUMENTS`: run from `bazel-bin` directly.
pub const READER_ARGUMENTS: &str = "ledare_sweep_table_arguments.args";

/// The reader's file of arguments, by its path in the runfiles: the one
/// that `bazel run` names in `LEDARE_SWEEP_TABLE_ARGUMENTS`, else its own
/// in its runfiles (`READER_ARGUMENTS`), or none, as of `<name>_all`'s
/// action, whose runfiles have none.
fn reader_arguments() -> Option<String> {
    if let Ok(named) = std::env::var("LEDARE_SWEEP_TABLE_ARGUMENTS")
        && !named.is_empty()
    {
        return Some(named);
    }
    let files = Runfiles::create().ok()?;
    files
        .rlocation(READER_ARGUMENTS)
        .filter(|found| found.exists())
        .map(|_| READER_ARGUMENTS.to_owned())
}

/// The program's arguments: of a sweep's reader, first its file of
/// arguments, `@<rlocation>`, by its path in the runfiles
/// (`reader_arguments`), as no script runs it; then `argv`.
pub fn given(argv: &[String], arguments: Option<String>) -> Vec<String> {
    arguments
        .filter(|path| !path.is_empty())
        .map(|path| format!("@{path}"))
        .into_iter()
        .chain(argv.iter().cloned())
        .collect()
}

/// The program's main: its exit status, as sweep_table.py's: 0, or 2 of a
/// usage error, or 1 of an error, each said on stderr.
pub fn main(argv: &[String]) -> i32 {
    let stdout = std::io::stdout();
    let argv = given(argv, reader_arguments());
    let result = parse(&argv).and_then(|args| run(&args, &mut stdout.lock()));
    match result {
        Ok(()) => 0,
        Err(Stop::Help) => {
            println!("{USAGE}\n\n{HELP}");
            0
        }
        Err(Stop::Usage(said)) => {
            eprintln!("{USAGE}\nsweep_table: error: {said}");
            2
        }
        Err(Stop::Failed(said)) => {
            eprintln!("sweep_table: {said}");
            1
        }
    }
}
