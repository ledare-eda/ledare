//! The runner of benches and specs as data, as a spec check's actions run it
//! (runner.bzl). Its commands, each a kind of action:
//!
//!     spec_runner plan --bench=<ota.bench> --spec=<ota.spec>
//!         --descriptors=<FileDescriptorSet> --parameters-type=<full name>
//!         --requirements-type=<full name> --block=<BlockUnderTest>
//!         --stages=<n> [--unsimulated=<kind>]...
//!         --type=<name>=<description>... --requests=<name>=<path>...
//!
//! reads the bench and the spec, checks them against the descriptors of the
//! block's messages and the condition's, the types' descriptions and the
//! ports of the block under test, and writes each type's calls that plan
//! the spec's tests, a binary `Requests`, to the path that `--requests`
//! gives it, which the type's program answers in an action of its own.
//!
//!     spec_runner advance --previous=<plan> --first=<name>=<requests>...
//!         --block=<BlockUnderTest> [--results=<dir>]...
//!         [--mismatch-results=<dir>]... --requests=<name>=<path>...
//!
//! writes each type's advances of a search's last stage, after the round
//! that `--previous` merged, from the first round's calls (`--first`) and
//! the pool's results, or an empty file where it has none.
//!
//!     spec_runner gather --first=<name>=<requests>...
//!         --type=<name>=<description>... --responses=<name>=<path>...
//!         [--simulation-previous=<plan>] --simulation-plan-out=<plan>
//!         --simulation-requests-out=<dir> [--simulation-final]
//!
//! writes the round's plan and requests from its calls' responses, as a
//! Python pool's planning writes them, so that the planning tool
//! (preparation_plan) copies a round whose previous plan is complete
//! without starting it.
//!
//!     spec_runner fresh --requests=<dir> [--reused=<dir>]... --out=<dir>
//!
//! copies to `--out` each request of a stage's whose result no directory of
//! `--reused` holds.
//!
//!     spec_runner extract --plan=<plan> --first=<name>=<requests>...
//!         --block=<BlockUnderTest> [--results=<dir>]...
//!         [--mismatch-results=<dir>]... --requests=<name>=<path>...
//!         --refused=<path>
//!
//! writes each type's extractions from the pool's last plan and results,
//! and the calls refused, with why, as `Responses`.
//!
//!     spec_runner collect --responses=<path>... --out=<path>
//!
//! writes every call's extraction, by its id.
//!
//! A file that doesn't check, or a call that can't be made, fails it, each
//! reason on a line of its own; Bazel caches no failed action.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use preparation_rust_proto::ledare::spec::Preparation;
use spec_format::{
    Diagnostic, File, FileDescriptorSet, MeasurementType, Schema, check, read_bench, read_spec,
};
use spec_runner::plan::{Check, plan};
use spec_runner::readback::Coefficients;
use spec_runner::results::Results;
use spec_runner::rounds::{First, advances, collected, extractions, gathered};
use spec_runner::scope::Messages;
use spec_runner::{BlockUnderTest, protocol};

/// The condition's message, which a bench's and a spec's expressions read
/// (`condition.vdd`).
const CONDITION: &str = "ledare.Condition";

/// A command's flags, each `--<name>=<value>` or a switch `--<name>`, in
/// their order.
struct Flags {
    given: Vec<(String, String)>,
    switches: Vec<String>,
}

impl Flags {
    /// `arguments` as the flags `valued`, each with a value, and the
    /// switches `switches`.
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
                _ => return Err(format!("unknown argument {argument:?}")),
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

    fn optional(&self, flag: &str) -> Result<Option<&str>, String> {
        match self.all(flag).as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{flag} is given twice")),
        }
    }

    fn one(&self, flag: &str) -> Result<&str, String> {
        self.optional(flag)?
            .ok_or_else(|| format!("{flag} is required"))
    }

    /// Each `<name>=<path>` of `flag`, by its name, each name once.
    fn named(&self, flag: &str) -> Result<BTreeMap<String, String>, String> {
        let mut found = BTreeMap::new();
        for value in self.all(flag) {
            let (name, path) = value
                .split_once('=')
                .ok_or_else(|| format!("{flag}={value} isn't {flag}=<name>=<path>"))?;
            if found.insert(name.to_string(), path.to_string()).is_some() {
                return Err(format!("{flag} names {name} twice"));
            }
        }
        Ok(found)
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

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("{path}: {error}"))
}

fn decoded<M: Message>(path: &str) -> Result<M, String> {
    M::decode_from_slice(&read(path)?).map_err(|error| format!("{path}: {error}"))
}

/// Every diagnostic, rendered as a reader of `bench` and `spec` finds it.
fn rendered(
    diagnostics: &[Diagnostic],
    files: (&str, &str),
    bench: &str,
    spec: &str,
) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| match diagnostic.file {
            File::Bench => diagnostic.render(files.0, bench),
            File::Spec => diagnostic.render(files.1, spec),
        })
        .collect()
}

/// The types that `named` describe, each `<name>=<description>`, in their
/// names' order.
fn types(named: &BTreeMap<String, String>) -> Result<Vec<MeasurementType>, String> {
    named
        .iter()
        .map(|(name, path)| MeasurementType::from_description(name, &read(path)?))
        .collect()
}

/// `plan`: the first round's calls.
fn plan_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let (bench_file, spec_file) = (
        flags.one("--bench").map_err(one)?,
        flags.one("--spec").map_err(one)?,
    );
    let parameters_type = flags.one("--parameters-type").map_err(one)?;
    let requirements_type = flags.one("--requirements-type").map_err(one)?;
    let stages: u32 = flags
        .one("--stages")
        .map_err(one)?
        .parse()
        .ok()
        .filter(|&stages| stages > 0)
        .ok_or_else(|| one("--stages is a positive number of stages".to_string()))?;
    let described = flags.named("--type").map_err(one)?;
    let requested = flags.named("--requests").map_err(one)?;
    if described.keys().ne(requested.keys()) {
        return Err(one(
            "--requests names each --type's requests once".to_string()
        ));
    }
    let (bench_text, spec_text) = (
        text(bench_file).map_err(one)?,
        text(spec_file).map_err(one)?,
    );
    let (bench, spec) = match (read_bench(&bench_text), read_spec(&spec_text)) {
        (Ok(bench), Ok(spec)) => (bench, spec),
        (bench, spec) => {
            let mut all = Vec::new();
            for errors in [bench.err(), spec.err()].into_iter().flatten() {
                all.extend(rendered(
                    &errors,
                    (bench_file, spec_file),
                    &bench_text,
                    &spec_text,
                ));
            }
            return Err(all);
        }
    };
    let block_file = flags.one("--block").map_err(one)?;
    let block: BlockUnderTest = decoded(block_file).map_err(one)?;
    let package = block
        .dut
        .as_option()
        .and_then(|dut| dut.testbench.as_option())
        .ok_or_else(|| one(format!("{block_file}: the block under test has no circuit")))?;
    let ports: Vec<String> = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .map(|top| top.ports.iter().map(|port| port.name.clone()).collect())
        .unwrap_or_default();
    let descriptors_file = flags.one("--descriptors").map_err(one)?;
    let descriptors: FileDescriptorSet = decoded(descriptors_file).map_err(one)?;
    let types = types(&described).map_err(one)?;
    let schema = Schema::new(
        descriptors.clone(),
        parameters_type,
        requirements_type,
        CONDITION,
        types.clone(),
        &ports,
    )
    .map_err(one)?;
    let diagnostics = check(&bench, &spec, &schema);
    if !diagnostics.is_empty() {
        return Err(rendered(
            &diagnostics,
            (bench_file, spec_file),
            &bench_text,
            &spec_text,
        ));
    }
    let mut pool = DescriptorPool::new(descriptors)
        .map_err(|error| one(format!("the block's descriptors: {error}")))?;
    for found in &types {
        pool.add_file_descriptor_set(found.descriptors.clone())
            .map_err(|error| one(format!("{}'s descriptors: {error}", found.name)))?;
    }
    let pool = Arc::new(pool);
    let messages = Messages::decode(
        pool.clone(),
        parameters_type,
        &block.parameters,
        requirements_type,
        &block.requirements,
    )
    .map_err(one)?;
    let unsimulated: Vec<String> = flags
        .all("--unsimulated")
        .iter()
        .map(|s| s.to_string())
        .collect();
    let planned = plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file,
        pool,
        types: &types,
        block: &block,
        messages: &messages,
        stages,
        unsimulated: &unsimulated,
    })?;
    for (name, requests) in planned {
        write(&requested[&name], &requests.encode_to_vec()).map_err(one)?;
    }
    Ok(())
}

/// The first round's calls that `--first` names, each type's.
fn first(flags: &Flags) -> Result<First, String> {
    let mut calls = BTreeMap::new();
    for (name, path) in flags.named("--first")? {
        calls.insert(name, decoded::<protocol::Requests>(&path)?);
    }
    First::new(calls)
}

/// The pool's results that `--results` and `--mismatch-results` name, as
/// `plan` names its sessions of several.
fn results(flags: &Flags, plan: &Preparation) -> Results {
    let paths = |flag: &str| flags.all(flag).into_iter().map(PathBuf::from).collect();
    Results::new(
        paths("--results"),
        paths("--mismatch-results"),
        &plan.combined,
    )
}

/// The coefficients of the block's estimates of a finger's stress, by cell.
fn cells(block: &BlockUnderTest) -> BTreeMap<String, Coefficients> {
    block
        .cells
        .iter()
        .map(|found| {
            (
                found.cell.clone(),
                Coefficients {
                    kvth0: found.kvth0,
                    ku0: found.ku0,
                    wkvth0: found.wkvth0,
                    wku0: found.wku0,
                    reference: found.reference,
                },
            )
        })
        .collect()
}

/// Each type's calls of `calls`, written to its path of `requested`, or an
/// empty file where it has none, which the types' answering tool answers
/// without starting the type's program.
fn write_calls(
    requested: &BTreeMap<String, String>,
    mut calls: BTreeMap<String, protocol::Requests>,
) -> Result<(), String> {
    if let Some(name) = calls.keys().find(|name| !requested.contains_key(*name)) {
        return Err(format!("--requests names no path of {name}'s calls"));
    }
    for (name, path) in requested {
        let bytes = calls
            .remove(name)
            .map(|found| found.encode_to_vec())
            .unwrap_or_default();
        write(path, &bytes)?;
    }
    Ok(())
}

/// `advance`: a round's advances of a search's last stage.
fn advance_command(flags: &Flags) -> Result<(), String> {
    let previous: Preparation = decoded(flags.one("--previous")?)?;
    let block: BlockUnderTest = decoded(flags.one("--block")?)?;
    let first = first(flags)?;
    let mut results = results(flags, &previous);
    let calls = advances(&previous, &first, &mut results, &cells(&block))?;
    write_calls(&flags.named("--requests")?, calls)
}

/// `gather`: a round's plan and its requests.
fn gather_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let first = first(flags).map_err(one)?;
    let types = types(&flags.named("--type").map_err(one)?).map_err(one)?;
    let previous: Option<Preparation> = flags
        .optional("--simulation-previous")
        .map_err(one)?
        .map(decoded)
        .transpose()
        .map_err(one)?;
    let mut responses = BTreeMap::new();
    for path in flags.named("--responses").map_err(one)?.values() {
        let given: protocol::Responses = decoded(path).map_err(one)?;
        for response in given.responses {
            let id = response.id.clone();
            if responses.insert(id.clone(), response).is_some() {
                return Err(one(format!("{id} is answered twice")));
            }
        }
    }
    let round = gathered(
        previous.as_ref(),
        &first,
        &types,
        &responses,
        flags.switch("--simulation-final"),
    )?;
    let directory = flags.one("--simulation-requests-out").map_err(one)?;
    std::fs::create_dir_all(directory).map_err(|error| one(format!("{directory}: {error}")))?;
    for (digest, bytes) in &round.requests {
        let path = Path::new(directory).join(format!("{digest}.binpb"));
        std::fs::write(&path, bytes)
            .map_err(|error| one(format!("{}: {error}", path.display())))?;
    }
    write(
        flags.one("--simulation-plan-out").map_err(one)?,
        &round.plan.encode_to_vec(),
    )
    .map_err(one)
}

/// The files of `directory`, by their names.
fn files(directory: &str) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|error| format!("{directory}: {error}"))? {
        let entry = entry.map_err(|error| format!("{directory}: {error}"))?;
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    found.sort();
    Ok(found)
}

/// `fresh`: the requests of a stage whose results no reused pool holds.
fn fresh_command(flags: &Flags) -> Result<(), String> {
    let requests = flags.one("--requests")?;
    let out = flags.one("--out")?;
    std::fs::create_dir_all(out).map_err(|error| format!("{out}: {error}"))?;
    let reused = flags.all("--reused");
    for name in files(requests)? {
        let mut held = false;
        for directory in &reused {
            let path = Path::new(directory).join(&name);
            // Where the filesystem says anything else of it, as a directory
            // in its place, the action fails, so that no session simulates
            // again for a fault of the machine's.
            match std::fs::metadata(&path) {
                Ok(found) if found.is_file() => held = true,
                Ok(_) => return Err(format!("{} isn't a file", path.display())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
        if held {
            continue;
        }
        let from = Path::new(requests).join(&name);
        let to = Path::new(out).join(&name);
        std::fs::copy(&from, &to).map_err(|error| format!("{}: {error}", from.display()))?;
    }
    Ok(())
}

/// `extract`: each call's extraction.
fn extract_command(flags: &Flags) -> Result<(), String> {
    let plan: Preparation = decoded(flags.one("--plan")?)?;
    let block: BlockUnderTest = decoded(flags.one("--block")?)?;
    let first = first(flags)?;
    let mut results = results(flags, &plan);
    let (calls, refused) = extractions(&plan, &first, &mut results, &cells(&block))?;
    write_calls(&flags.named("--requests")?, calls)?;
    write(flags.one("--refused")?, &refused.encode_to_vec())
}

/// `collect`: every call's extraction, by its id.
fn collect_command(flags: &Flags) -> Result<(), String> {
    let mut answered = Vec::new();
    for path in flags.all("--responses") {
        answered.push(decoded::<protocol::Responses>(path)?);
    }
    write(flags.one("--out")?, &collected(answered)?.encode_to_vec())
}

fn run(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let Some((command, rest)) = arguments.split_first() else {
        return Err(one(
            "a command is required: plan, advance, gather, fresh, extract or collect".to_string(),
        ));
    };
    let pools = [
        "--first",
        "--block",
        "--results",
        "--mismatch-results",
        "--requests",
    ];
    match command.as_str() {
        "plan" => plan_command(
            &Flags::parse(
                rest,
                &[
                    "--bench",
                    "--spec",
                    "--descriptors",
                    "--parameters-type",
                    "--requirements-type",
                    "--block",
                    "--stages",
                    "--unsimulated",
                    "--type",
                    "--requests",
                ],
                &[],
            )
            .map_err(one)?,
        ),
        "advance" => {
            let valued: Vec<&str> = pools.iter().copied().chain(["--previous"]).collect();
            advance_command(&Flags::parse(rest, &valued, &[]).map_err(one)?).map_err(one)
        }
        "gather" => gather_command(
            &Flags::parse(
                rest,
                &[
                    "--first",
                    "--type",
                    "--responses",
                    "--simulation-previous",
                    "--simulation-plan-out",
                    "--simulation-requests-out",
                ],
                &["--simulation-final"],
            )
            .map_err(one)?,
        ),
        "fresh" => fresh_command(
            &Flags::parse(rest, &["--requests", "--reused", "--out"], &[]).map_err(one)?,
        )
        .map_err(one),
        "extract" => {
            let valued: Vec<&str> = pools
                .iter()
                .copied()
                .chain(["--plan", "--refused"])
                .collect();
            extract_command(&Flags::parse(rest, &valued, &[]).map_err(one)?).map_err(one)
        }
        "collect" => {
            collect_command(&Flags::parse(rest, &["--responses", "--out"], &[]).map_err(one)?)
                .map_err(one)
        }
        _ => Err(one(format!(
            "no command {command:?}: the runner's commands are plan, advance, gather, fresh, extract and collect"
        ))),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(errors) => {
            for error in errors {
                eprintln!("{}", error.trim_end());
            }
            ExitCode::FAILURE
        }
    }
}
