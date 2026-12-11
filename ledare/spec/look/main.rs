// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program (proposals/looks.md, steps 3 and 4): one binary of
//! commands on one loading of a look's files, apart from the runner's. Each
//! takes the look, its block's bench, spec, descriptors, messages' names,
//! types and block under test, and the sources that its target states:
//!
//! ```text
//! look <command> --look=PATH --bench=PATH --spec=PATH --descriptors=PATH
//!     --parameters-type=NAME --requirements-type=NAME --block=PATH
//!     [--type=NAME=PATH ...] [--reads=spec] [--reads=electromigration]
//!     [--plans] [--postlayout] [--test=test_<name> ...]
//!     [--unsimulated=<kind> ...] [--defer-layout] [--layout] ...
//! look check ... [--spliced] [--first-simulations=PATH] --out=PATH
//! look plan ... --first-simulations=PATH --out=PATH
//! look tables ... [--manifest=PATH --compiled=PATH... --simulations=PATH...
//!     --results=SET=DIR... --extracted=PATH]
//!     --block-label=LABEL --pdk=NAME --out=DIR
//! ```
//!
//! Each command's queries of tests read the pool that the look's target
//! names, which runs the tests that `--test`, `--unsimulated` and
//! `--defer-layout` select, as they select the runner's, where `--layout`
//! says that the block has a layout (`spec_look::Pool`), and each chooses
//! their tests and their calls alike (`spec_look::chosen`, calls.rs):
//!
//! - `check`, which a look's `<name>_check` runs (ledare/look.bzl), checks
//!   the look against the bench, the spec and the block under test of the
//!   block's spec pool before layout, before its children's forms are
//!   spliced into it, which `--spliced` says its pool does, and, given the
//!   first planning round of that pool, its stage 0's simulations, holds
//!   each test's query's terms and window to them; it writes `--out`, a line
//!   that says so and each path that it leaves to the look's tables.
//! - `plan`, `<name>_plan`'s, writes `--out`, a listing of each test's
//!   query's calls of the first planning round of the pool that it reads.
//! - `tables`, `<name>`'s, writes the tables of the look's test's queries
//!   into the directory `--out`, of the spec's pool that `--manifest`,
//!   `--compiled`, `--simulations`, `--results` and `--extracted` give,
//!   none of a look whose target reads no spec pool.
//!
//! Each writes each diagnostic to stderr where it fails, and exits 1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_fixtures::load::{Block, Text};
use spec_format::{MeasurementType, Sources};
use spec_look::PoolFiles;
use spec_look::tables::Given;

const USAGE: &str = "usage: look check|plan|tables --look=PATH --bench=PATH --spec=PATH --descriptors=PATH --parameters-type=NAME --requirements-type=NAME --block=PATH [--type=NAME=PATH ...] [--reads=spec|electromigration ...] [--plans] [--postlayout] [--test=test_<name> ...] [--unsimulated=<kind> ...] [--defer-layout] [--layout] [--spliced] [--first-simulations=PATH] [--manifest=PATH --compiled=PATH ... --simulations=PATH ... --results=SET=DIR ... --extracted=PATH --block-label=LABEL --pdk=NAME] --out=PATH";

/// The flags that every command takes.
const COMMON: &[&str] = &[
    "--look",
    "--bench",
    "--spec",
    "--descriptors",
    "--parameters-type",
    "--requirements-type",
    "--block",
    "--type",
    "--reads",
    "--test",
    "--unsimulated",
    "--out",
];

/// The switches that every command takes.
const SWITCHES: &[&str] = &["--plans", "--postlayout", "--defer-layout", "--layout"];

/// A command's flags, each `--<name>=<value>` or a switch `--<name>`.
struct Flags {
    given: Vec<(String, String)>,
    switches: Vec<String>,
}

impl Flags {
    fn parse(arguments: &[String], valued: &[&str], switches: &[&str]) -> Result<Flags, String> {
        let mut found = Flags {
            given: Vec::new(),
            switches: Vec::new(),
        };
        for argument in arguments {
            match argument.split_once('=') {
                Some((flag, value)) if COMMON.contains(&flag) || valued.contains(&flag) => {
                    found.given.push((flag.to_string(), value.to_string()));
                }
                None if SWITCHES.contains(&argument.as_str())
                    || switches.contains(&argument.as_str()) =>
                {
                    found.switches.push(argument.clone());
                }
                _ => return Err(format!("unknown argument {argument:?}: {USAGE}")),
            }
        }
        Ok(found)
    }

    fn all(&self, flag: &str) -> Vec<&str> {
        self.given
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect()
    }

    fn one(&self, flag: &str) -> Result<&str, String> {
        match self.all(flag).as_slice() {
            [one] => Ok(one),
            [] => Err(format!("{flag} is required: {USAGE}")),
            _ => Err(format!("{flag} is given twice")),
        }
    }

    fn optional(&self, flag: &str) -> Result<Option<&str>, String> {
        match self.all(flag).as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{flag} is given twice")),
        }
    }

    fn switch(&self, flag: &str) -> bool {
        self.switches.iter().any(|found| found == flag)
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn decoded<M: Message>(path: &str) -> Result<M, String> {
    build_decode::decode(&read(path)?).map_err(|error| format!("{path}: {error}"))
}

/// The types that `--type` describes, each `<name>=<description>`, in their
/// names' order.
fn types(flags: &Flags) -> Result<Vec<MeasurementType>, String> {
    let mut named = BTreeMap::new();
    for value in flags.all("--type") {
        let (name, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--type={value} isn't --type=<name>=<path>"))?;
        if named.insert(name.to_string(), path.to_string()).is_some() {
            return Err(format!("--type names {name} twice"));
        }
    }
    named
        .iter()
        .map(|(name, path)| MeasurementType::from_description(name, &read(path)?))
        .collect()
}

/// The sources that the look's target states, `--reads` of each pool of the
/// block's that its queries read, `--plans` and `--postlayout`.
fn sources(flags: &Flags) -> Result<Sources, String> {
    let mut sources = Sources {
        plans: flags.switch("--plans"),
        postlayout: flags.switch("--postlayout"),
        ..Sources::default()
    };
    for pool in flags.all("--reads") {
        match pool {
            "spec" => sources.spec = true,
            "electromigration" => sources.electromigration = true,
            other => {
                return Err(format!(
                    "--reads={other}: a look reads the block's pools \"spec\" and \"electromigration\""
                ));
            }
        }
    }
    Ok(sources)
}

/// The pool that the look's queries of tests read, as its target gives the
/// runner its tests: `--test`, `--unsimulated` and `--defer-layout`, and
/// `--layout` of a block with a layout.
fn pool(flags: &Flags) -> spec_look::Pool {
    let owned = |flag: &str| flags.all(flag).into_iter().map(str::to_string).collect();
    spec_look::Pool {
        tests: owned("--test"),
        unsimulated: owned("--unsimulated"),
        defers_layout: flags.switch("--defer-layout"),
        layout: flags.switch("--layout"),
    }
}

/// The files that every command reads, as given: the look's, the bench's
/// and the spec's, each its path and its text.
struct Files {
    look: (String, String),
    bench: (String, String),
    spec: (String, String),
}

impl Files {
    fn of(flags: &Flags) -> Result<Files, String> {
        let named = |flag: &str| -> Result<(String, String), String> {
            let path = flags.one(flag)?;
            Ok((path.to_string(), text(path)?))
        };
        Ok(Files {
            look: named("--look")?,
            bench: named("--bench")?,
            spec: named("--spec")?,
        })
    }

    fn texts(&self) -> (Text<'_>, Text<'_>, Text<'_>) {
        fn of((path, text): &(String, String)) -> Text<'_> {
            Text { path, text }
        }
        (of(&self.look), of(&self.bench), of(&self.spec))
    }
}

/// What the block's spec check reads of it, as `--block`, `--descriptors`,
/// the messages' names and `--type` give it.
fn block(flags: &Flags) -> Result<Block, String> {
    Ok(Block {
        block: decoded(flags.one("--block")?)?,
        descriptors: decoded(flags.one("--descriptors")?)?,
        parameters_type: flags.one("--parameters-type")?.to_string(),
        requirements_type: flags.one("--requirements-type")?.to_string(),
        types: types(flags)?,
    })
}

fn write(out: &str, contents: &str) -> Result<(), Vec<String>> {
    std::fs::write(out, contents).map_err(|error| vec![format!("{out}: {error}")])
}

fn check_command(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let flags = Flags::parse(arguments, &["--first-simulations"], &["--spliced"]).map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    let round: Option<StageSimulations> = flags
        .optional("--first-simulations")
        .map_err(one)?
        .map(decoded)
        .transpose()
        .map_err(one)?;
    let out = flags.one("--out").map_err(one)?;
    let left = spec_look::check(
        look,
        bench,
        spec,
        block(&flags).map_err(one)?,
        sources(&flags).map_err(one)?,
        flags.switch("--spliced"),
        &pool(&flags),
        round.as_ref(),
    )?;
    let planned = if round.is_some() {
        ", and its test's queries against the first planning round of its spec pool"
    } else {
        ""
    };
    let mut written = format!(
        "{}: checked against its block's bench, spec and schematic{planned}\n",
        look.path
    );
    for note in left {
        written.push_str(&note);
        if !note.ends_with('\n') {
            written.push('\n');
        }
    }
    write(out, &written)
}

fn plan_command(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let flags = Flags::parse(arguments, &["--first-simulations"], &[]).map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    let round: StageSimulations =
        decoded(flags.one("--first-simulations").map_err(one)?).map_err(one)?;
    let out = flags.one("--out").map_err(one)?;
    let listing = spec_look::plan(
        look,
        bench,
        spec,
        block(&flags).map_err(one)?,
        sources(&flags).map_err(one)?,
        &pool(&flags),
        &round,
    )?;
    write(out, &listing)
}

fn tables_command(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let flags = Flags::parse(
        arguments,
        &[
            "--manifest",
            "--compiled",
            "--simulations",
            "--results",
            "--extracted",
            "--block-label",
            "--pdk",
        ],
        &[],
    )
    .map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    let paths = |flag: &str| flags.all(flag).into_iter().map(PathBuf::from).collect();
    let mut results = Vec::new();
    for value in flags.all("--results") {
        let (set, directory) = value
            .split_once('=')
            .ok_or_else(|| one(format!("--results={value} isn't --results=<set>=<dir>")))?;
        results.push((set.to_string(), PathBuf::from(directory)));
    }
    // A look that reads no test's pool is given none.
    let stored = match flags.optional("--manifest").map_err(one)? {
        Some(manifest) => Some(PoolFiles {
            manifest: PathBuf::from(manifest),
            compiled: paths("--compiled"),
            simulations: paths("--simulations"),
            results,
            extracted: PathBuf::from(flags.one("--extracted").map_err(one)?),
        }),
        None => None,
    };
    let sources = sources(&flags).map_err(one)?;
    let selection = pool(&flags);
    let given = Given {
        block: flags.one("--block-label").map_err(one)?,
        pdk: flags.one("--pdk").map_err(one)?,
        extracted: sources.postlayout,
        pool: &selection,
        look_file: look.path,
    };
    let out = flags.one("--out").map_err(one)?;
    // SAFETY: the pool's results are the action's inputs, which no build
    // changes while it runs.
    unsafe {
        spec_look::write_tables(
            look,
            bench,
            spec,
            block(&flags).map_err(one)?,
            sources,
            stored,
            &given,
            Path::new(out),
        )
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, rest)) if command == "check" => check_command(rest),
        Some((command, rest)) if command == "plan" => plan_command(rest),
        Some((command, rest)) if command == "tables" => tables_command(rest),
        _ => Err(vec![USAGE.to_string()]),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(errors) => {
            for error in errors {
                eprint!("{error}");
                if !error.ends_with('\n') {
                    eprintln!();
                }
            }
            ExitCode::FAILURE
        }
    }
}
