// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program (proposals/done/looks.md, steps 3, 4 and 8): one binary of
//! commands on one loading of a look's files, apart from the runner's. Each
//! takes the look, its block's bench, spec, descriptors, messages' names,
//! types and block under test, and the sources that its target states:
//!
//! ```text
//! look <command> --look=PATH --bench=PATH --spec=PATH --descriptors=PATH
//!     --parameters-type=NAME --requirements-type=NAME --block=PATH
//!     [--type=NAME=PATH ...] [--reads=spec] [--reads=electromigration]
//!     [--plans] [--postlayout] [--spliced] [--test=test_<name> ...]
//!     [--unsimulated=<kind> ...] [--defer-layout] [--layout] ...
//! look check ... [--first-simulations=PATH] [--own-first-simulations=PATH]
//!     --out=PATH
//! look plan ... [--first-simulations=PATH] [--own-first-simulations=PATH
//!     --own-first-compiled=PATH --check-first-compiled=PATH --own-block=PATH]
//!     [--electromigration-entries=PATH
//!     --electromigration-first-simulations=PATH] --out=PATH
//! look tables ... [--manifest=PATH --compiled=PATH... --simulations=PATH...
//!     --results=SET=DIR... --extracted=PATH]
//!     [--own-manifest=PATH --own-compiled=PATH... --own-simulations=PATH...
//!     --own-results=SET=DIR... --own-extracted=PATH --own-block=PATH]
//!     [--electromigration-manifest=PATH --electromigration-compiled=PATH...
//!     --electromigration-simulations=PATH...
//!     --electromigration-results=SET=DIR... --electromigration-entries=PATH]
//!     --block-label=LABEL --pdk=NAME --out=DIR
//! ```
//!
//! Each command's queries of tests read the pool that the look's target
//! names, which runs the tests that `--test`, `--unsimulated` and
//! `--defer-layout` select, as they select the runner's, where `--layout`
//! says that the block has a layout (`spec_look::Pool`), and each chooses
//! their tests and their calls alike (`spec_look::chosen`, calls.rs).
//! `--spliced` says that the block's pools splice its children's forms into
//! its netlist, some of which may be extracted. Each holds the paths inside
//! the block to its schematic (`spec_look_paths`):
//!
//! - `check`, which a look's `<name>_check` runs (ledare/look.bzl), checks
//!   the look against the bench, the spec and the block under test of the
//!   block's spec pool before layout, before its children's forms are
//!   spliced into it, and, given the
//!   first planning round of that pool, its stage 0's simulations, holds
//!   each test's query's terms and window to them, and given the look's own
//!   pool's on the schematic (`--own-first-simulations`), each query's that
//!   simulates to it; it writes `--out`, a line that says so and each path
//!   that it leaves to the look's tables.
//! - `plan`, `<name>_plan`'s, writes `--out`, a listing of each query's
//!   calls of the first planning round of the pool that it reads, the
//!   spec's, the look's own or the electromigration pool, of whose first
//!   round it is given what it published of its entries
//!   (`--electromigration-entries`), and of the look's own pool's sessions
//!   of that round, by its index (`--own-first-compiled`), each with
//!   whether the index of the block's spec pool's first round of the same
//!   netlist (`--check-first-compiled`) holds it too. The look's own pool's
//!   block under test (`--own-block`) gives its wiring ablations' cases, here
//!   and in the tables.
//! - `tables`, `<name>`'s, writes the tables of the look's queries into the
//!   directory `--out`: of its test's queries, of the spec's pool that
//!   `--manifest`, `--compiled`, `--simulations`, `--results` and
//!   `--extracted` give, none of a look whose target reads no spec pool;
//!   of its queries that simulate, of its own pool, which the same flags
//!   give, each `--own-...`, none of a look that plans none; and of its
//!   activities' queries, of the electromigration pool, each
//!   `--electromigration-...`, which extracts nothing, with what its first
//!   round published of its entries, none of a look that reads no
//!   activity.
//!
//! Each writes each diagnostic to stderr where it fails, and exits 1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use entries_rust_proto::ledare::ElectromigrationEntries;
use index_rust_proto::ledare::sim::Compiled;
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_fixtures::BlockUnderTest;
use spec_fixtures::load::{Block, Text};
use spec_format::{MeasurementType, Sources};
use spec_look::tables::Given;
use spec_look::{ElectromigrationFiles, OwnFiles, PoolFiles};

const USAGE: &str = "usage: look check|plan|tables --look=PATH --bench=PATH --spec=PATH --descriptors=PATH --parameters-type=NAME --requirements-type=NAME --block=PATH [--type=NAME=PATH ...] [--reads=spec|electromigration ...] [--plans] [--postlayout] [--spliced] [--test=test_<name> ...] [--unsimulated=<kind> ...] [--defer-layout] [--layout] [--first-simulations=PATH] [--own-first-simulations=PATH] [--own-first-compiled=PATH --check-first-compiled=PATH --own-block=PATH] [--manifest=PATH --compiled=PATH ... --simulations=PATH ... --results=SET=DIR ... --extracted=PATH] [--own-manifest=PATH --own-compiled=PATH ... --own-simulations=PATH ... --own-results=SET=DIR ... --own-extracted=PATH --own-block=PATH] [--electromigration-entries=PATH --electromigration-first-simulations=PATH] [--electromigration-manifest=PATH --electromigration-compiled=PATH ... --electromigration-simulations=PATH ... --electromigration-results=SET=DIR ...] [--block-label=LABEL --pdk=NAME] --out=PATH";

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
const SWITCHES: &[&str] = &[
    "--plans",
    "--postlayout",
    "--spliced",
    "--defer-layout",
    "--layout",
];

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
/// block's that its queries read, `--plans` and `--postlayout`, and
/// `--spliced`, which its block says.
fn sources(flags: &Flags) -> Result<Sources, String> {
    let mut sources = Sources {
        plans: flags.switch("--plans"),
        postlayout: flags.switch("--postlayout"),
        spliced: flags.switch("--spliced"),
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

/// The file that `flag` names, decoded, or none where it names none.
fn optional_decoded<M: Message>(flags: &Flags, flag: &str) -> Result<Option<M>, String> {
    flags.optional(flag)?.map(decoded).transpose()
}

fn check_command(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let flags = Flags::parse(
        arguments,
        &["--first-simulations", "--own-first-simulations"],
        &[],
    )
    .map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    let round: Option<StageSimulations> =
        optional_decoded(&flags, "--first-simulations").map_err(one)?;
    let own_round: Option<StageSimulations> =
        optional_decoded(&flags, "--own-first-simulations").map_err(one)?;
    let out = flags.one("--out").map_err(one)?;
    let left = spec_look::check(
        look,
        bench,
        spec,
        block(&flags).map_err(one)?,
        sources(&flags).map_err(one)?,
        &pool(&flags),
        round.as_ref(),
        own_round.as_ref(),
    )?;
    let planned = match (round.is_some(), own_round.is_some()) {
        (true, true) => {
            ", its test's queries against the first planning round of its spec pool, and its queries that simulate against its own pool's"
        }
        (true, false) => {
            ", and its test's queries against the first planning round of its spec pool"
        }
        (false, true) => {
            ", and its queries that simulate against the first planning round of its own pool"
        }
        (false, false) => "",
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
    let flags = Flags::parse(
        arguments,
        &[
            "--first-simulations",
            "--own-first-simulations",
            "--own-first-compiled",
            "--check-first-compiled",
            "--own-block",
            "--electromigration-entries",
            "--electromigration-first-simulations",
        ],
        &[],
    )
    .map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    let round: Option<StageSimulations> =
        optional_decoded(&flags, "--first-simulations").map_err(one)?;
    // The look's own pool's first round, with its index, its block under test
    // and the block's check's index of the same netlist, all four or none.
    let own_simulations: Option<StageSimulations> =
        optional_decoded(&flags, "--own-first-simulations").map_err(one)?;
    let own_compiled: Option<Compiled> =
        optional_decoded(&flags, "--own-first-compiled").map_err(one)?;
    let checked: Option<Compiled> =
        optional_decoded(&flags, "--check-first-compiled").map_err(one)?;
    let own_block: Option<BlockUnderTest> = optional_decoded(&flags, "--own-block").map_err(one)?;
    let own = match (&own_simulations, &own_compiled, &checked, &own_block) {
        (Some(simulations), Some(compiled), Some(checked), Some(block)) => {
            Some(spec_look::OwnRound {
                simulations,
                compiled,
                checked,
                block,
            })
        }
        (None, None, None, None) => None,
        _ => {
            return Err(one(format!(
                "--own-first-simulations, --own-first-compiled, --check-first-compiled and --own-block are given together: {USAGE}"
            )));
        }
    };
    // The electromigration pool's first round, what it published of its
    // entries and its stage's simulations, both or neither.
    let entries: Option<ElectromigrationEntries> =
        optional_decoded(&flags, "--electromigration-entries").map_err(one)?;
    let em_simulations: Option<StageSimulations> =
        optional_decoded(&flags, "--electromigration-first-simulations").map_err(one)?;
    let activities = match (&entries, &em_simulations) {
        (Some(entries), Some(simulations)) => Some(spec_look::ActivityRound {
            entries,
            simulations,
        }),
        (None, None) => None,
        _ => {
            return Err(one(format!(
                "--electromigration-entries and --electromigration-first-simulations are given together: {USAGE}"
            )));
        }
    };
    let out = flags.one("--out").map_err(one)?;
    let listing = spec_look::plan(
        look,
        bench,
        spec,
        block(&flags).map_err(one)?,
        sources(&flags).map_err(one)?,
        &pool(&flags),
        round.as_ref(),
        own,
        activities,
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
            "--own-manifest",
            "--own-compiled",
            "--own-simulations",
            "--own-results",
            "--own-extracted",
            "--own-block",
            "--electromigration-manifest",
            "--electromigration-compiled",
            "--electromigration-simulations",
            "--electromigration-results",
            "--electromigration-entries",
            "--block-label",
            "--pdk",
        ],
        &[],
    )
    .map_err(one)?;
    let files = Files::of(&flags).map_err(one)?;
    let (look, bench, spec) = files.texts();
    // A look that reads no test's pool is given none, and one that plans
    // none no pool of its own.
    let stored = pool_files(&flags, "--", true).map_err(one)?;
    let own_stored = match pool_files(&flags, "--own-", true).map_err(one)? {
        Some(pool) => Some(OwnFiles {
            pool,
            block: decoded(flags.one("--own-block").map_err(one)?).map_err(one)?,
        }),
        None => None,
    };
    // The electromigration pool, which extracts nothing, of a look that
    // reads an activity.
    let electromigration = match pool_files(&flags, "--electromigration-", false).map_err(one)? {
        Some(pool) => Some(ElectromigrationFiles {
            pool,
            entries: PathBuf::from(flags.one("--electromigration-entries").map_err(one)?),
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
            own_stored,
            electromigration,
            &given,
            Path::new(out),
        )
    }
}

/// The files of a pool that `flags` give, each flag of `prefix`, `--` of the
/// spec's pool, `--own-` of the look's own and `--electromigration-` of the
/// electromigration pool: its `manifest`, each stage's `compiled` index and
/// `simulations`, its `results` by set and, where it `extracts`, its
/// `extracted` calls; none where it gives no manifest.
fn pool_files(flags: &Flags, prefix: &str, extracts: bool) -> Result<Option<PoolFiles>, String> {
    let flag = |name: &str| format!("{prefix}{name}");
    let Some(manifest) = flags.optional(&flag("manifest"))? else {
        return Ok(None);
    };
    let paths = |name: &str| {
        flags
            .all(&flag(name))
            .into_iter()
            .map(PathBuf::from)
            .collect()
    };
    let mut results = Vec::new();
    for value in flags.all(&flag("results")) {
        let (set, directory) = value.split_once('=').ok_or_else(|| {
            format!(
                "{}={value} isn't {}=<set>=<dir>",
                flag("results"),
                flag("results")
            )
        })?;
        results.push((set.to_string(), PathBuf::from(directory)));
    }
    Ok(Some(PoolFiles {
        manifest: PathBuf::from(manifest),
        compiled: paths("compiled"),
        simulations: paths("simulations"),
        results,
        extracted: if extracts {
            Some(PathBuf::from(flags.one(&flag("extracted"))?))
        } else {
            None
        },
    }))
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
