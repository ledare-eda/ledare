// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The runner of benches and specs as data, as a spec check's actions run it
//! (ledare/spec/simulation.bzl and report.bzl). Its commands, each a kind of
//! action:
//!
//!     spec_runner plan --bench=<ota.bench> --spec=<ota.spec>
//!         --descriptors=<FileDescriptorSet> --parameters-type=<full name>
//!         --requirements-type=<full name> --block=<BlockUnderTest>
//!         --stages=<n> [--unsimulated=<kind>]... [--defer-layout]
//!         [--test=test_<name>]... (--type=<name>=<description>... --requests=<name>=<path>...
//!          --inputs=<name>=<path>...
//!          | --checked=<path>)
//!
//! reads the bench and the spec, checks them against the descriptors of the
//! block's messages and the condition's, the types' descriptions and the
//! ports of the block under test, and writes each type's calls that plan
//! the spec's tests, those that `--test` names, as a report names them, or
//! all where it names none, but those that `--unsimulated` leaves out and,
//! with `--defer-layout`, those that need the block's drawn layout, which a
//! check before layout of a block with a layout leaves to the check after
//! layout: a binary `Requests` (to `--requests`), and its compile
//! inputs, a binary `CompileInputs` (to `--inputs`), which the deck compiler,
//! decoder and spec view read. A spec that measures nothing, whose bench
//! instantiates no type, plans no call: given no `--type`, it writes an
//! empty file to `--checked` once the files check, so that its action has
//! an output.
//!
//!     spec_runner advance --previous=<plan> --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         --plans=<stage>=<plans>... --block=<BlockUnderTest>
//!         [--results=<dir>]... [--mismatch-results=<dir>]...
//!         --requests=<name>=<path>...
//!
//! writes each type's advances of a search's last stage, after the round
//! that `--previous` merged, from the first round's calls (`--first`),
//! compile inputs (`--first-inputs`), the stage's plans (`--plans`) and the
//! pool's results, or an empty file where it has none. Each analysis's
//! result names its plot, and each series its vector there, holding no
//! value: the type's program reads them of the same results' directories,
//! given in the same order (ledare/spec/simulation.bzl, `_answered`).
//!
//!     spec_runner gather --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         --type=<name>=<description>... --responses=<name>=<path>...
//!         [--simulation-previous=<plan>] --simulation-plan-out=<plan>
//!         --simulation-requests-out=<dir> [--simulation-final]
//!
//! writes the round's plan and requests from its calls' responses, as a
//! Python pool's planning writes them, so that the planning tool
//! (preparation_plan) copies a round whose previous plan is complete
//! without starting it.
//!
//!     spec_runner extract --plan=<plan> --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         --plans=<stage>=<plans>... --block=<BlockUnderTest>
//!         [--results=<dir>]... [--mismatch-results=<dir>]...
//!         --requests=<name>=<path>... --refused=<path>
//!
//! writes each type's extractions from the pool's last plan, each simulated
//! stage's plans (`--plans`) and results, each result naming its plot as an
//! advance's does, and the calls refused, with why, as `Responses`.
//!
//!     spec_runner collect --responses=<path>... --out=<path>
//!
//! writes every call's extraction, by its id.
//!
//!     spec_runner report --bench=<ota.bench> --spec=<ota.spec>
//!         --descriptors=<FileDescriptorSet> --parameters-type=<full name>
//!         --requirements-type=<full name> --block=<BlockUnderTest>
//!         [--unsimulated=<kind>]... [--defer-layout] [--test=test_<name>]...
//!         --type=<name>=<description>...
//!         --plan=<plan> [--results=<dir>]... [--mismatch-results=<dir>]...
//!         --extracted=<Responses> [--shard-index=<i> --shard-count=<n>]
//!         --out=<path>
//!
//! reads the bench and the spec, checks them as `plan` does, evaluates the
//! expectations of the spec's tests that `--test` names, as `plan` planned
//! them, on every call's extraction (`--extracted`), naming each test that
//! `--defer-layout` leaves to the check after layout, and
//! writes the check's report, in protobuf's text format: of its shard
//! `--shard-index` of `--shard-count`, its cases dealt round-robin
//! (`Shard`), or of the whole check.
//!
//! A file that doesn't check, or a call that can't be made, fails it, each
//! reason on a line of its own; Bazel caches no failed action. So does a
//! file that would be more than one protobuf message holds, naming what and
//! its size.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{MAX_MESSAGE_BYTES, Message, SizeCache};
use preparation_rust_proto::ledare::spec::Preparation;
use spec_format::MeasurementType;
use spec_runner::figures::Extracted;
use spec_runner::load::{Block, Loaded, Text, loaded};
use spec_runner::lookup::StagePlans;
use spec_runner::plan::{Check, plan};
use spec_runner::readback::coefficients as cells;
use spec_runner::report::{Shard, report};
use spec_runner::results::{Form, Results};
use spec_runner::rounds::{First, advances, collected, extractions, gathered};
use spec_runner::{BlockUnderTest, protocol};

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
    build_decode::decode(&read(path)?).map_err(|error| format!("{path}: {error}"))
}

/// The types that `named` describe, each `<name>=<description>`, in their
/// names' order.
fn types(named: &BTreeMap<String, String>) -> Result<Vec<MeasurementType>, String> {
    named
        .iter()
        .map(|(name, path)| MeasurementType::from_description(name, &read(path)?))
        .collect()
}

/// Reads and checks the bench and the spec that `flags` name, against the
/// descriptors of the block's messages and the condition's, the types'
/// descriptions and the ports of the block under test.
fn read_checked(flags: &Flags) -> Result<Loaded, Vec<String>> {
    let one = |why: String| vec![why];
    let (bench_file, spec_file) = (
        flags.one("--bench").map_err(one)?,
        flags.one("--spec").map_err(one)?,
    );
    let (bench_text, spec_text) = (
        text(bench_file).map_err(one)?,
        text(spec_file).map_err(one)?,
    );
    let block_file = flags.one("--block").map_err(one)?;
    let block = Block {
        block: decoded(block_file).map_err(one)?,
        descriptors: decoded(flags.one("--descriptors").map_err(one)?).map_err(one)?,
        parameters_type: flags.one("--parameters-type").map_err(one)?.to_string(),
        requirements_type: flags.one("--requirements-type").map_err(one)?.to_string(),
        types: types(&flags.named("--type").map_err(one)?).map_err(one)?,
    };
    loaded(
        Text {
            path: bench_file,
            text: &bench_text,
        },
        Text {
            path: spec_file,
            text: &spec_text,
        },
        block,
    )
}

/// The spec's tests that `--test` names, each as a report names it,
/// `test_<name>`, which `plan` plans and `report` reports alone, or every
/// test where it names none: a sweep's variant's check's, whose sweep states
/// its `tests` (ledare/spec/simulation.bzl). Refused where it names a test
/// that the spec doesn't have, as `ledare.spec._runner`'s constructor
/// refuses it, whose selection this is; here, not in the crate, which
/// sign-off's planners and readers link, so that it changes none of them.
fn selected(loaded: &mut Loaded, flags: &Flags) -> Result<(), String> {
    let tests = flags.all("--test");
    if tests.is_empty() {
        return Ok(());
    }
    let known: Vec<String> = loaded
        .spec
        .tests
        .iter()
        .map(|test| format!("test_{}", test.name))
        .collect();
    let unknown: Vec<&str> = tests
        .iter()
        .copied()
        .filter(|name| !known.iter().any(|found| found == name))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "{} has no test {}: its tests are {}",
            loaded.spec_file,
            unknown.join(", "),
            known.join(", ")
        ));
    }
    loaded
        .spec
        .tests
        .retain(|test| tests.contains(&format!("test_{}", test.name).as_str()));
    Ok(())
}

/// The kinds of simulation that the target's checks leave out.
fn unsimulated(flags: &Flags) -> Vec<String> {
    flags
        .all("--unsimulated")
        .iter()
        .map(|kind| kind.to_string())
        .collect()
}

/// The switch of a check before layout of a block with a layout, which
/// leaves the tests that need the drawn layout to the check after layout
/// (`plan::needs_layout`), as the rules give it (ledare/spec/simulation.bzl).
const DEFER_LAYOUT: &str = "--defer-layout";

/// `plan`: the first round's calls.
fn plan_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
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
    let inputs = flags.named("--inputs").map_err(one)?;
    if described.keys().ne(inputs.keys()) {
        return Err(one(
            "--inputs names each --type's compile inputs once".to_string()
        ));
    }
    // A spec that measures nothing marks its checked files, and only it.
    let checked = flags.optional("--checked").map_err(one)?;
    if checked.is_some() != described.is_empty() {
        return Err(one(
            "--checked marks the plan of a spec that measures nothing: give it where no --type is, and only there".to_string(),
        ));
    }
    let mut loaded = read_checked(flags)?;
    selected(&mut loaded, flags).map_err(one)?;
    let planned = plan(&Check {
        bench: &loaded.bench,
        spec: &loaded.spec,
        bench_file: &loaded.bench_file,
        spec_file: &loaded.spec_file,
        pool: loaded.pool.clone(),
        types: &loaded.types,
        block: &loaded.block,
        messages: &loaded.messages,
        stages,
        unsimulated: &unsimulated(flags),
        defers_layout: flags.switch(DEFER_LAYOUT),
    })?;
    for (name, planned_type) in planned {
        let requests = calls_bytes(&name, &planned_type.requests).map_err(one)?;
        write(&requested[&name], &requests).map_err(one)?;
        let compile_inputs = encoded(
            &format!("{name}'s compile inputs"),
            &planned_type.compile_inputs,
        )
        .map_err(one)?;
        write(&inputs[&name], &compile_inputs).map_err(one)?;
    }
    if let Some(path) = checked {
        write(path, &[]).map_err(one)?;
    }
    Ok(())
}

/// The first round's calls (`--first`) and compile inputs (`--first-inputs`),
/// each type's.
fn first(flags: &Flags) -> Result<First, String> {
    let mut calls = BTreeMap::new();
    for (name, path) in flags.named("--first")? {
        calls.insert(name, decoded::<protocol::Requests>(&path)?);
    }
    let mut compile_inputs = BTreeMap::new();
    for (name, path) in flags.named("--first-inputs")? {
        compile_inputs.insert(name, decoded::<protocol::CompileInputs>(&path)?);
    }
    First::new(calls, compile_inputs)
}

/// The pool's results that `--results` and `--mismatch-results` name, as
/// `plan` names its sessions of several.
fn results(flags: &Flags, plan: &Preparation) -> Results {
    let paths = |flag: &str| flags.all(flag).into_iter().map(PathBuf::from).collect();
    // SAFETY: the directories that the runner's command line names are its
    // action's inputs, the solver target's outputs, which no build modifies
    // or truncates while the action runs.
    unsafe {
        Results::new(
            paths("--results"),
            paths("--mismatch-results"),
            &plan.combined,
        )
    }
}

/// A message's encoded size: its bytes, or, where buffa's count of a part
/// of it stopped at its most, `u32::MAX`, at least them.
struct Size {
    bytes: u64,
    exact: bool,
}

impl Size {
    /// The size that buffa counts of `message`, which is exact to 4 GiB
    /// and stops there.
    fn of<M: Message>(message: &M) -> Size {
        let counted = message.compute_size(&mut SizeCache::new());
        Size {
            bytes: u64::from(counted),
            exact: counted < u32::MAX,
        }
    }
}

/// Why `what`, of `size` encoded, can't be written: it is more than one
/// protobuf message holds, which buffa refuses to write, as no reader would
/// read it back.
fn oversize(what: &str, size: &Size) -> String {
    format!(
        "{what}: {}{} bytes, more than one protobuf message holds ({MAX_MESSAGE_BYTES} bytes)",
        if size.exact { "" } else { "at least " },
        size.bytes
    )
}

/// The bytes of `message`, `what`, or why it can't be one protobuf
/// (`oversize`), its whole encoded size as buffa counts it: so that a
/// message that the data makes too large fails the action, saying so,
/// where `encode_to_vec` would panic.
fn encoded<M: Message>(what: &str, message: &M) -> Result<Vec<u8>, String> {
    message
        .try_encode_to_vec()
        .map_err(|_| oversize(what, &Size::of(message)))
}

/// The bytes of `value` as a varint.
fn varint(value: u64) -> u64 {
    u64::from((64 - (value | 1).leading_zeros()).div_ceil(7))
}

/// The bytes of a length-delimited field numbered `number` of `size` bytes:
/// its tag's, its length's and its own.
fn delimited(number: u64, size: u64) -> u64 {
    varint((number << 3) | 2) + varint(size) + size
}

/// The size that `calls` encode to, counted past the 4 GiB at which
/// buffa's count of a message stops: each request (`Requests.requests`, 1)
/// and each view's map entry (`views`, 2: its key, 1, and its view, 2), the
/// request's and the view's of buffa's count, which `encode_to_vec` is held
/// to (`a_types_calls_are_counted_as_they_encode`).
fn calls_size(calls: &protocol::Requests) -> Size {
    let mut size = Size {
        bytes: 0,
        exact: true,
    };
    for request in &calls.requests {
        let counted = Size::of(request);
        size.bytes += delimited(1, counted.bytes);
        size.exact &= counted.exact;
    }
    for (name, view) in &calls.views {
        let counted = Size::of(view);
        size.bytes += delimited(
            2,
            delimited(1, name.len() as u64) + delimited(2, counted.bytes),
        );
        size.exact &= counted.exact;
    }
    size
}

/// The bytes of `calls`, the calls of the type `name`, or why they can't
/// be one protobuf (`oversize`), naming the type and their whole encoded
/// size (`calls_size`).
fn calls_bytes(name: &str, calls: &protocol::Requests) -> Result<Vec<u8>, String> {
    calls
        .try_encode_to_vec()
        .map_err(|_| oversize(&format!("{name}'s calls"), &calls_size(calls)))
}

/// Each type's calls of `calls`, written to its path of `requested`, or an
/// empty file where it has none, which the types' answering tool answers
/// without starting the type's program; fails, naming the type and the
/// size, where a type's calls are more than one protobuf holds.
fn write_calls(
    requested: &BTreeMap<String, String>,
    mut calls: BTreeMap<String, protocol::Requests>,
) -> Result<(), String> {
    if let Some(name) = calls.keys().find(|name| !requested.contains_key(*name)) {
        return Err(format!("--requests names no path of {name}'s calls"));
    }
    for (name, path) in requested {
        let bytes = match calls.remove(name) {
            Some(found) => calls_bytes(name, &found)?,
            None => Vec::new(),
        };
        write(path, &bytes)?;
    }
    Ok(())
}

/// Each stage's planned responses that `--plans=<stage>=<path>` names,
/// indexed by 1-based stage (`PreparedInvocation.stages`).
fn stage_plans(flags: &Flags) -> Result<StagePlans, String> {
    let mut plans = StagePlans::new();
    for value in flags.all("--plans") {
        let (stage, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--plans={value} isn't --plans=<stage>=<path>"))?;
        let stage: u32 = stage
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("--plans={value}: stage is a positive integer"))?;
        let responses: protocol::Responses = decoded(path)?;
        plans.add(stage, &responses)?;
    }
    Ok(plans)
}

/// `advance`: a round's advances of a search's last stage.
fn advance_command(flags: &Flags) -> Result<(), String> {
    let previous: Preparation = decoded(flags.one("--previous")?)?;
    let block: BlockUnderTest = decoded(flags.one("--block")?)?;
    let first = first(flags)?;
    let plans = stage_plans(flags)?;
    let mut results = results(flags, &previous);
    // Each result names its plot and each series its vector, which the
    // type's program reads of the same results' directories, in their
    // order, which its action is given as this one's.
    let calls = advances(
        &previous,
        &first,
        &plans,
        &mut results,
        &cells(&block),
        Form::Named,
    )?;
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
        &encoded("the round's plan", &round.plan).map_err(one)?,
    )
    .map_err(one)
}

/// `extract`: each call's extraction.
fn extract_command(flags: &Flags) -> Result<(), String> {
    let plan: Preparation = decoded(flags.one("--plan")?)?;
    let block: BlockUnderTest = decoded(flags.one("--block")?)?;
    let first = first(flags)?;
    let plans = stage_plans(flags)?;
    let mut results = results(flags, &plan);
    // As `advance_command`'s: each result names its plot.
    let (calls, refused) = extractions(
        &plan,
        &first,
        &plans,
        &mut results,
        &cells(&block),
        Form::Named,
    )?;
    write_calls(&flags.named("--requests")?, calls)?;
    write(
        flags.one("--refused")?,
        &encoded("the refused calls", &refused)?,
    )
}

/// `report`: the check's report, in the text format.
fn report_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let mut loaded = read_checked(flags)?;
    selected(&mut loaded, flags).map_err(one)?;
    let plan: Preparation = decoded(flags.one("--plan").map_err(one)?).map_err(one)?;
    let responses: protocol::Responses =
        decoded(flags.one("--extracted").map_err(one)?).map_err(one)?;
    let extracted = Extracted::new(loaded.pool.clone(), &responses).map_err(one)?;
    let number = |flag: &str, absent: u32| -> Result<u32, String> {
        flags.optional(flag)?.map_or(Ok(absent), |given| {
            given
                .parse()
                .map_err(|_| format!("{flag} is a whole number, not {given:?}"))
        })
    };
    let shard = Shard {
        index: number("--shard-index", 0).map_err(one)?,
        count: number("--shard-count", 1).map_err(one)?,
    };
    let mut results = results(flags, &plan);
    let made = report(
        &spec_runner::report::Check {
            spec: &loaded.spec,
            spec_file: &loaded.spec_file,
            messages: &loaded.messages,
            block: &loaded.block,
            plan: &plan,
            extracted: &extracted,
            unsimulated: &unsimulated(flags),
            defers_layout: flags.switch(DEFER_LAYOUT),
            shard,
        },
        &mut results,
        &cells(&loaded.block),
    )
    .map_err(one)?;
    write(
        flags.one("--out").map_err(one)?,
        reports::text_format::spec_report(&made).as_bytes(),
    )
    .map_err(one)
}

/// `collect`: every call's extraction, by its id.
fn collect_command(flags: &Flags) -> Result<(), String> {
    let mut answered = Vec::new();
    for path in flags.all("--responses") {
        answered.push(decoded::<protocol::Responses>(path)?);
    }
    write(
        flags.one("--out")?,
        &encoded("the extractions", &collected(answered)?)?,
    )
}

fn run(arguments: &[String]) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let Some((command, rest)) = arguments.split_first() else {
        return Err(one(
            "a command is required: plan, advance, gather, extract, collect or report".to_string(),
        ));
    };
    let pools = [
        "--first",
        "--first-inputs",
        "--plans",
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
                    "--test",
                    "--type",
                    "--requests",
                    "--inputs",
                    "--checked",
                ],
                &[DEFER_LAYOUT],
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
                    "--first-inputs",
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
        "report" => report_command(
            &Flags::parse(
                rest,
                &[
                    "--bench",
                    "--spec",
                    "--descriptors",
                    "--parameters-type",
                    "--requirements-type",
                    "--block",
                    "--unsimulated",
                    "--test",
                    "--type",
                    "--plan",
                    "--results",
                    "--mismatch-results",
                    "--extracted",
                    "--shard-index",
                    "--shard-count",
                    "--out",
                ],
                &[DEFER_LAYOUT],
            )
            .map_err(one)?,
        ),
        _ => Err(one(format!(
            "no command {command:?}: the runner's commands are plan, advance, gather, extract, collect and report"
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

#[cfg(test)]
mod tests {
    use buffa::Message;

    use super::{MAX_MESSAGE_BYTES, Size, calls_size, oversize};
    use spec_runner::protocol;

    /// A type's calls are counted as buffa encodes them, its views' map
    /// entries among them, an empty name's too, and requests of lengths
    /// whose varints take one, two and three bytes.
    #[test]
    fn a_types_calls_are_counted_as_they_encode() {
        let request = |id: &str, payload: usize| protocol::Request {
            id: id.to_string(),
            parameters: buffa::MessageField::some(protocol::Packed {
                type_name: "test.parameters".to_string(),
                payload: vec![7; payload],
                ..Default::default()
            }),
            fixture: "bench".to_string(),
            ..Default::default()
        };
        let view = |nets: usize| protocol::FixtureView {
            nets: (0..nets).map(|net| format!("n{net}")).collect(),
            ground: "gnd".to_string(),
            ..Default::default()
        };
        let calls = protocol::Requests {
            requests: vec![request("a", 3), request("b", 200), request("c", 20_000)],
            views: [
                ("bench".to_string(), view(3)),
                (String::new(), view(0)),
                ("wide".to_string(), view(5_000)),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let size = calls_size(&calls);
        assert!(size.exact);
        assert_eq!(size.bytes, calls.encode_to_vec().len() as u64);
        assert_eq!(calls_size(&protocol::Requests::default()).bytes, 0);
    }

    /// The words of a refusal name the size, of a count that stopped as
    /// at least it.
    #[test]
    fn an_oversize_message_is_named_with_its_size() {
        let past = u64::from(MAX_MESSAGE_BYTES) + 1;
        assert_eq!(
            oversize(
                "t's calls",
                &Size {
                    bytes: past,
                    exact: true
                }
            ),
            "t's calls: 2147483648 bytes, more than one protobuf message holds (2147483647 bytes)"
        );
        assert_eq!(
            oversize(
                "t's calls",
                &Size {
                    bytes: u64::from(u32::MAX),
                    exact: false
                }
            ),
            "t's calls: at least 4294967295 bytes, more than one protobuf message holds \
             (2147483647 bytes)"
        );
    }
}
