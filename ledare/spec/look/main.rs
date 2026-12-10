// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program (proposals/looks.md, step 3): one binary of commands
//! on one loading of a look's files, apart from the runner's. Its one
//! command is `check`, which a look's target's `<name>_check` runs
//! (ledare/look.bzl):
//!
//! ```text
//! look check --look=PATH --bench=PATH --spec=PATH --descriptors=PATH
//!     --parameters-type=NAME --requirements-type=NAME --block=PATH
//!     [--type=NAME=PATH ...] [--reads=spec] [--reads=electromigration]
//!     [--plans] [--postlayout] [--spliced] [--test=test_<name> ...]
//!     [--unsimulated=<kind> ...] [--defer-layout] [--layout] --out=PATH
//! ```
//!
//! It checks the look against the bench, the spec and the block under test
//! of the block's spec pool before layout, before its children's forms are
//! spliced into it, which `--spliced` says its pool does, its target
//! stating its sources by `--reads`, `--plans` and `--postlayout`, and its
//! queries of tests reading the pool that its target names, which runs the
//! tests that `--test`, `--unsimulated` and `--defer-layout` select, as
//! they select the runner's, where `--layout` says that the block has a
//! layout (`spec_look::Pool`); and writes `--out`, a line that says so and
//! each path that it leaves to the look's tables, where it checks; else
//! each diagnostic to stderr, and exits 1.

use std::collections::BTreeMap;
use std::process::ExitCode;

use buffa::Message;
use spec_fixtures::load::{Block, Text};
use spec_format::{MeasurementType, Sources};

const USAGE: &str = "usage: look check --look=PATH --bench=PATH --spec=PATH --descriptors=PATH --parameters-type=NAME --requirements-type=NAME --block=PATH [--type=NAME=PATH ...] [--reads=spec|electromigration ...] [--plans] [--postlayout] [--spliced] [--test=test_<name> ...] [--unsimulated=<kind> ...] [--defer-layout] [--layout] --out=PATH";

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
                Some((flag, value)) if valued.contains(&flag) => {
                    found.given.push((flag.to_string(), value.to_string()));
                }
                None if switches.contains(&argument.as_str()) => {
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

fn check_command(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let flags = Flags::parse(
        arguments,
        &[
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
        ],
        &[
            "--plans",
            "--postlayout",
            "--spliced",
            "--defer-layout",
            "--layout",
        ],
    )
    .map_err(one)?;
    let (look_file, bench_file, spec_file) = (
        flags.one("--look").map_err(one)?,
        flags.one("--bench").map_err(one)?,
        flags.one("--spec").map_err(one)?,
    );
    let (look_text, bench_text, spec_text) = (
        text(look_file).map_err(one)?,
        text(bench_file).map_err(one)?,
        text(spec_file).map_err(one)?,
    );
    let block = Block {
        block: decoded(flags.one("--block").map_err(one)?).map_err(one)?,
        descriptors: decoded(flags.one("--descriptors").map_err(one)?).map_err(one)?,
        parameters_type: flags.one("--parameters-type").map_err(one)?.to_string(),
        requirements_type: flags.one("--requirements-type").map_err(one)?.to_string(),
        types: types(&flags).map_err(one)?,
    };
    let out = flags.one("--out").map_err(one)?;
    let left = spec_look::check(
        Text {
            path: look_file,
            text: &look_text,
        },
        Text {
            path: bench_file,
            text: &bench_text,
        },
        Text {
            path: spec_file,
            text: &spec_text,
        },
        block,
        sources(&flags).map_err(one)?,
        flags.switch("--spliced"),
        &pool(&flags),
    )?;
    let mut written =
        format!("{look_file}: checked against its block's bench, spec and schematic\n");
    for note in left {
        written.push_str(&note);
        if !note.ends_with('\n') {
            written.push('\n');
        }
    }
    std::fs::write(out, written).map_err(|error| one(format!("{out}: {error}")))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, rest)) if command == "check" => check_command(rest),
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
