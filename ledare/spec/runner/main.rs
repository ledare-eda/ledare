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
//!         [--test=test_<name>]...
//!         [--look=<name.look> [--look-postlayout] [--look-spliced]]
//!         (--type=<name>=<description>... --requests=<name>=<path>...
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
//! Given a look, `--look=<name.look>`, it plans a pool of the look's own
//! (proposals/done/looks.md, step 8): it reads and checks the bench and the spec
//! as above, then the look against them as the look's check does
//! (`spec_format::check_look`), which types the bench by what each query's
//! measures reach and holds that its conditions sweep the axes that they
//! read; it lowers each query that states `simulate` to a test with no
//! expectations (`spec_lowered`), and plans those tests by the planner's
//! code, each call `<query>/<index>/<measure>/<sample>`, in place of the
//! spec's, of a query that states `seeds` only the samples that they keep,
//! each by its place in the whole population (`plan::plan_kept`). The lowered tests are never read or checked as a spec's. It takes
//! none of a check's filters, `--test`, `--unsimulated` and `--defer-layout`.
//! `--look-postlayout` says that the look's target reads the extracted
//! netlist, and `--look-spliced` that its block's pools splice its children's
//! forms, of the pool on the schematic too, which the look's check plans of
//! a look after layout: either lets a query read an extracted net.
//!
//!     spec_runner breaks <as plan, without --requests, --inputs, --checked>
//!         --out=<path>
//!
//! plans the same calls, and writes the nets that their loop breaks cut in
//! the block extracted from its layout, a binary `BrokenNets`, which a
//! reduction of the block's wiring keeps whole (`//ledare/spec/dut:reduce`).
//!
//!     spec_runner advance --previous=<plan> --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         [--compiled=<index>]... [--simulations=<simulations>]...
//!         [--results=<set>=<dir>]... --requests=<name>=<path>...
//!         --failed=<path>
//!
//! writes each type's advances of a search's last stage, after the round
//! that `--previous` merged, from the first round's calls (`--first`),
//! compile inputs (`--first-inputs`) and the pool's stages: each stage's
//! index (`--compiled`) and simulations (`--simulations`), in the stages'
//! order, and each set's results (`--results`), each set's in the stages'
//! order (`Stages`); or an empty file where it has none. Each analysis's
//! result names its plot, and each series its vector there, holding no
//! value: the type's program reads them of the same results' directories,
//! given in the same order (ledare/spec/simulation.bzl, `answered_calls`).
//! A call whose last stage's simulation failed has no advance: it is
//! written, with its error in ngspice's words, to `--failed`, a
//! `Responses`, and the round's other calls go on (proposals/done/looks.md, step
//! 11).
//!
//!     spec_runner gather --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         --type=<name>=<description>... --responses=<name>=<path>...
//!         [--failed=<path>]
//!         [--simulation-previous=<plan>] --simulation-plan-out=<plan>
//!         --simulation-simulations-out=<path> --simulation-stage=<n>
//!         [--simulation-final]
//!
//! writes the round's plan and its stage's simulations, which the PDK's
//! compile program compiles, from its calls' responses, the types'
//! programs' plans, and the first round's compile inputs, as a sign-off
//! pool's planning writes them, so that the planning tool
//! (preparation_plan) copies a round whose previous plan is complete
//! without starting it. Each call that the advance wrote to `--failed`
//! ends failed in the plan, its history kept. Of stage 0, it writes to
//! stderr a line of what the stage plans, its distinct simulations by kind
//! and its Monte Carlo samples (`planned_words`).
//!
//!     spec_runner extract --plan=<plan> --first=<name>=<requests>...
//!         --first-inputs=<name>=<compile_inputs>...
//!         [--compiled=<index>]... [--simulations=<simulations>]...
//!         [--results=<set>=<dir>]... --requests=<name>=<path>...
//!         --refused=<path>
//!
//! writes each type's extractions from the pool's last plan, of the pool's
//! stages, as `advance` reads them, each result naming its plot as an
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
//!         --plan=<plan> [--compiled=<index>]... [--simulations=<simulations>]...
//!         [--results=<set>=<dir>]... --extracted=<Responses>
//!         [--shard-index=<i> --shard-count=<n>] --out=<path>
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

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use dut_rust_proto::ledare::dut::{BrokenNet, BrokenNets};
use preparation_rust_proto::ledare::spec::Preparation;
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_format::model::{Bench, query};
use spec_format::{At, Diagnostic, File, MeasurementType, Sources, check_look, read_look};
use spec_look_paths::{schematic_of, walked};
use spec_lowered::Lowered;
use spec_runner::encode::{calls_bytes, encoded};
use spec_runner::figures::{ExpectedResults, Extracted};
use spec_runner::load::{Block, Loaded, Text, loaded};
use spec_runner::plan::{Check, Own, broken_nets, plan_kept, validate_block_pdks};
use spec_runner::protocol;
use spec_runner::report::{Shard, report};
use spec_runner::rounds::{First, advances, collected, extractions, gathered};
use spec_runner::stages::Stages;
use spec_wiring_cases::{Cases, Given, cases};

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

/// The tests of a pool of a look's own (proposals/done/looks.md, step 8): the
/// look at `path`, read and checked against `loaded`'s bench, spec and
/// schema as the look's check does (`check_look`), which types the bench by
/// what each query's measures reach and holds that its conditions sweep the
/// axes that they read, and each of its queries that simulates lowered to a
/// test with no expectations (`spec_lowered`), beside the look's formulas
/// and the seeds that each keeps;
/// or every diagnostic, each at its place in its file. Its paths inside the
/// block are walked on the block's schematic, as its check walks them
/// (`spec_look_paths`), before a net's and a connection's are planned apart. The
/// sources that the check holds are what the look reads, of a pool of its
/// own: which pools the look's target states are its own check's to hold
/// (`<name>_check`), but whether it reads an extracted circuit, by
/// `postlayout` or `spliced`, the target says, as the block under test here
/// may be the schematic of a look after layout. Beside the tests, the bench
/// that they read, with the instances that the look alters or writes whole,
/// and, where it `ablates`, the cases of each wiring ablation of the block under
/// test (`spec_wiring_cases`), else none.
fn lowered_look(
    loaded: &Loaded,
    path: &str,
    postlayout: bool,
    spliced: bool,
    ablates: bool,
) -> Result<(Lowered, Bench, Cases), Vec<String>> {
    let one = |why: String| vec![why];
    let look_text = text(path).map_err(one)?;
    let bench_text = text(&loaded.bench_file).map_err(one)?;
    let spec_text = text(&loaded.spec_file).map_err(one)?;
    let render = |diagnostics: &[Diagnostic]| -> Vec<String> {
        diagnostics
            .iter()
            .map(|diagnostic| match diagnostic.file {
                File::Bench => diagnostic.render(&loaded.bench_file, &bench_text),
                File::Spec => diagnostic.render(&loaded.spec_file, &spec_text),
                File::Look => diagnostic.render(path, &look_text),
            })
            .collect()
    };
    let look = read_look(&look_text).map_err(|errors| render(&errors))?;
    let reads = |test: bool| {
        look.queries.iter().any(|asked| match &asked.source {
            Some(query::Source::Test(_)) => test,
            Some(query::Source::Activity(_)) => !test,
            _ => false,
        })
    };
    let sources = Sources {
        spec: reads(true),
        electromigration: reads(false),
        plans: true,
        postlayout,
        spliced,
    };
    let checked = check_look(&look, &loaded.bench, &loaded.spec, &loaded.schema, sources);
    if !checked.diagnostics.is_empty() {
        return Err(render(&checked.diagnostics));
    }
    let refusals = |refused: Vec<(Option<At>, String)>| {
        let diagnostics: Vec<Diagnostic> = refused
            .into_iter()
            .map(|(at, message)| Diagnostic {
                file: File::Look,
                at,
                message,
            })
            .collect();
        render(&diagnostics)
    };
    let schematic = schematic_of(&loaded.block)
        .ok_or_else(|| one("the block under test has no schematic".to_string()))?;
    let pdk = (loaded.block.pdk.as_option())
        .ok_or_else(|| one("the block under test names no PDK".to_string()))?;
    let walk = walked(&checked.inside, schematic, pdk, sources.extracted());
    if !walk.faults.is_empty() {
        return Err(refusals(walk.faults));
    }
    let found = spec_lowered::lowered(&look, &loaded.bench).map_err(refusals)?;
    let bench = found.bench(&loaded.bench);
    if !ablates {
        return Ok((found, bench, Cases::new()));
    }
    let given = Given {
        block: &loaded.block,
        types: &loaded.types,
        pool: &loaded.pool,
    };
    let cases = cases(&found, &bench, &given).map_err(refusals)?;
    Ok((found, bench, cases))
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

/// The switches of a look's own pool, of what its target reads
/// (ledare/look.bzl): the extracted netlist, and a netlist that its
/// children's forms are spliced into.
const LOOK_POSTLAYOUT: &str = "--look-postlayout";
const LOOK_SPLICED: &str = "--look-spliced";

/// The flags that say what `plan` plans, which `breaks` takes too.
const PLANNED: [&str; 12] = [
    "--bench",
    "--spec",
    "--descriptors",
    "--parameters-type",
    "--requirements-type",
    "--block",
    "--block-pdk",
    "--stages",
    "--unsimulated",
    "--test",
    "--type",
    "--look",
];

/// The switches that say what `plan` plans, which `breaks` takes too.
const PLANNED_SWITCHES: [&str; 3] = [DEFER_LAYOUT, LOOK_POSTLAYOUT, LOOK_SPLICED];

/// `breaks`: the nets that the first round's loop breaks cut in the block
/// extracted from its layout, which a reduction of its wiring keeps whole.
fn breaks_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let found = checked_plan(flags, false, broken_nets)?;
    let nets = found
        .into_iter()
        .flat_map(|(module, nets)| {
            nets.into_iter().map(move |net| BrokenNet {
                module: module.clone(),
                net,
                ..Default::default()
            })
        })
        .collect();
    let message = BrokenNets {
        nets,
        ..Default::default()
    };
    write(
        flags.one("--out").map_err(one)?,
        &encoded("the broken nets", &message).map_err(one)?,
    )
    .map_err(one)
}

/// `plan`: the first round's calls.
fn plan_command(flags: &Flags) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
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
    for (name, planned_type) in checked_plan(flags, true, plan_kept)? {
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

/// What `made` makes of the check that `flags` name, read and checked, of
/// the spec's tests or of a look's queries (`plan`, `breaks`), each wiring
/// ablation in all its cases where `ablates`, else in one, which has the loop
/// breaks of them all.
fn checked_plan<T>(
    flags: &Flags,
    ablates: bool,
    made: impl FnOnce(&Check, &Own) -> Result<T, Vec<String>>,
) -> Result<T, Vec<String>> {
    let one = |why: String| vec![why];
    let stages: u32 = flags
        .one("--stages")
        .map_err(one)?
        .parse()
        .ok()
        .filter(|&stages| stages > 0)
        .ok_or_else(|| one("--stages is a positive number of stages".to_string()))?;
    let mut loaded = read_checked(flags)?;
    // A pool of a look's own plans the look's queries that simulate, in
    // place of the spec's tests, and takes none of a check's filters.
    let look = flags.optional("--look").map_err(one)?;
    let lowered = match look {
        Some(path) => {
            if !flags.all("--test").is_empty()
                || !flags.all("--unsimulated").is_empty()
                || flags.switch(DEFER_LAYOUT)
            {
                return Err(one(
                    "--look plans a pool of the look's own, which takes none of a check's filters: give no --test, --unsimulated or --defer-layout".to_string(),
                ));
            }
            let found = lowered_look(
                &loaded,
                path,
                flags.switch(LOOK_POSTLAYOUT),
                flags.switch(LOOK_SPLICED),
                ablates,
            )?;
            Some((found, path))
        }
        None => {
            if flags.switch(LOOK_POSTLAYOUT) || flags.switch(LOOK_SPLICED) {
                return Err(one(format!(
                    "{LOOK_POSTLAYOUT} and {LOOK_SPLICED} say what a look's target reads: give them with --look"
                )));
            }
            selected(&mut loaded, flags).map_err(one)?;
            None
        }
    };
    let block_pdks: Vec<String> = flags
        .all("--block-pdk")
        .into_iter()
        .map(str::to_string)
        .collect();
    validate_block_pdks(&loaded.spec, &block_pdks)?;
    // A look's queries' tests, each of the samples that its seeds keep, each
    // call saving the nets, metering the terminals and reading the voltages
    // at the connections that its query's columns read, and each measure
    // of an instance that the look alters or writes whole of the bench held
    // in memory beside the bench's own; and the cases of each wiring ablation.
    let (bench, spec, spec_file, own) = match &lowered {
        Some(((found, held, cases), path)) => {
            let own = Own {
                seeds: found.seeds.clone(),
                saves: found.saves.clone(),
                meters: found.meters.clone(),
                readings: found.readings.clone(),
                owned: found.owned.clone(),
                ablated: (cases.iter())
                    .map(|(measure, found)| (measure.clone(), found.ablations()))
                    .collect(),
            };
            (held, &found.spec, *path, own)
        }
        None => (
            &loaded.bench,
            &loaded.spec,
            loaded.spec_file.as_str(),
            Own::default(),
        ),
    };
    made(
        &Check {
            bench,
            spec,
            bench_file: &loaded.bench_file,
            spec_file,
            pool: loaded.pool.clone(),
            types: &loaded.types,
            block: &loaded.block,
            messages: &loaded.messages,
            stages,
            unsimulated: &unsimulated(flags),
            defers_layout: flags.switch(DEFER_LAYOUT),
        },
        &own,
    )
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

/// The pool's stages that `--compiled`, `--simulations` and `--results`
/// name, each `--results=<set>=<directory>`.
fn stages(flags: &Flags) -> Result<Stages, String> {
    let paths =
        |flag: &str| -> Vec<PathBuf> { flags.all(flag).into_iter().map(PathBuf::from).collect() };
    let mut results = Vec::new();
    for value in flags.all("--results") {
        let (set, directory) = value
            .split_once('=')
            .ok_or_else(|| format!("--results={value} isn't --results=<set>=<directory>"))?;
        results.push((set.to_string(), PathBuf::from(directory)));
    }
    // SAFETY: the directories that the runner's command line names are its
    // action's inputs, the solve actions' outputs, which no build modifies
    // or truncates while the action runs.
    unsafe { Stages::read(&paths("--compiled"), &paths("--simulations"), results) }
        .map_err(|why| why.to_string())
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

/// `advance`: a round's advances of a search's last stage.
fn advance_command(flags: &Flags) -> Result<(), String> {
    let previous: Preparation = decoded(flags.one("--previous")?)?;
    let first = first(flags)?;
    // Each result names its plot and each series its vector, which the
    // type's program reads of the same results' directories, in their
    // order, which its action is given as this one's.
    let advanced = advances(&previous, &first, &stages(flags)?)?;
    write_calls(&flags.named("--requests")?, advanced.calls)?;
    write(
        flags.one("--failed")?,
        &encoded("the calls that ended failed", &advanced.failed)?,
    )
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
    let mut failed = BTreeSet::new();
    for path in flags.all("--failed") {
        let given: protocol::Responses = decoded(path).map_err(one)?;
        for response in given.responses {
            if !failed.insert(response.id.clone()) {
                return Err(one(format!("{} ended failed twice", response.id)));
            }
        }
    }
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
    let stage: u32 = flags
        .one("--simulation-stage")
        .map_err(one)?
        .parse()
        .map_err(|_| one("--simulation-stage is a stage's number".to_string()))?;
    let round = gathered(
        previous.as_ref(),
        &first,
        &types,
        &responses,
        &failed,
        flags.switch("--simulation-final"),
        stage,
    )?;
    // What the pool's first stage plans, which Bazel shows where the action
    // runs or is fetched from a cache, before any session solves: that a
    // run's size is seen from its start.
    if stage == 0
        && let Some(planned) = planned_words(&round.simulations)
    {
        eprintln!("{planned}");
    }
    write(
        flags.one("--simulation-simulations-out").map_err(one)?,
        &encoded("the stage's simulations", &round.simulations).map_err(one)?,
    )
    .map_err(one)?;
    write(
        flags.one("--simulation-plan-out").map_err(one)?,
        &encoded("the round's plan", &round.plan).map_err(one)?,
    )
    .map_err(one)
}

/// What a stage of simulations plans, by what costs: "The pool's first stage
/// plans 314 distinct simulations: 314 transients; 176 of them are Monte
/// Carlo samples". Each simulation is counted once, however many calls plan
/// it, as two that are one request are one session; one of several analyses
/// by its costliest, a transient, then a DC sweep, then a noise analysis,
/// the rest being of operating points and AC analyses alone. It says
/// nothing of sessions, which the PDK's simulator makes of them (a Monte
/// Carlo chunk's samples share one, and so may operating points and AC
/// analyses whose sources' DC values alone differ). None of a stage that
/// plans none.
fn planned_words(simulations: &StageSimulations) -> Option<String> {
    use spec_runner::compile::analysis::Kind;

    let (mut all, mut transients, mut sweeps, mut noise, mut samples) = (0, 0, 0, 0, 0);
    let mut seen = BTreeSet::new();
    for found in &simulations.simulations {
        // A simulation by what it simulates alone, not by the call that
        // plans it, nor by its condition's labels, its supply and the
        // block's own axes, which its fixture holds the values of and no
        // request carries.
        let mut simulated = found.clone();
        simulated.invocation.clear();
        simulated.position = 0;
        simulated.name.clear();
        if let Some(condition) = simulated.condition.as_option_mut() {
            condition.swept.clear();
            condition.supply_scale = buffa::MessageField::none();
            condition.supply_class.clear();
        }
        if !seen.insert(simulated.encode_to_vec()) {
            continue;
        }
        all += 1;
        let kinds: Vec<&Kind> = found
            .simulation
            .analyses
            .iter()
            .filter_map(|analysis| analysis.kind.as_ref())
            .collect();
        if kinds.iter().any(|kind| matches!(kind, Kind::Tran(_))) {
            transients += 1;
        } else if kinds.iter().any(|kind| matches!(kind, Kind::Dc(_))) {
            sweeps += 1;
        } else if kinds.iter().any(|kind| matches!(kind, Kind::Noise(_))) {
            noise += 1;
        }
        if found.condition.sample > 0 {
            samples += 1;
        }
    }
    if all == 0 {
        return None;
    }
    let rest = all - transients - sweeps - noise;
    let counted = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let mut parts: Vec<String> = [
        (transients, "transient", "transients"),
        (sweeps, "DC sweep", "DC sweeps"),
        (noise, "noise analysis", "noise analyses"),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, one, many)| counted(count, one, many))
    .collect();
    if rest > 0 {
        parts.push(format!("{rest} of operating points and AC analyses alone"));
    }
    let mut said = format!(
        "The pool's first stage plans {}: {}",
        counted(all, "distinct simulation", "distinct simulations"),
        joined(&parts)
    );
    if samples > 0 {
        said.push_str(&if samples == 1 {
            "; 1 of them is a Monte Carlo sample".to_string()
        } else {
            format!("; {samples} of them are Monte Carlo samples")
        });
    }
    Some(said)
}

/// "a", "a and b", "a, b and c".
fn joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// `extract`: each call's extraction.
fn extract_command(flags: &Flags) -> Result<(), String> {
    let plan: Preparation = decoded(flags.one("--plan")?)?;
    let first = first(flags)?;
    // As `advance_command`'s: each result names its plot.
    let (calls, refused) = extractions(&plan, &first, &stages(flags)?)?;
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
    // Build expected results before `--test` selection so a replayed
    // `--extracted` file covering the full spec validates cleanly too.
    let expected = ExpectedResults::from_loaded(&loaded);
    selected(&mut loaded, flags).map_err(one)?;
    let plan: Preparation = decoded(flags.one("--plan").map_err(one)?).map_err(one)?;
    let responses: protocol::Responses =
        decoded(flags.one("--extracted").map_err(one)?).map_err(one)?;
    let extracted = Extracted::new(loaded.pool.clone(), &expected, &responses).map_err(one)?;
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
    let stages = stages(flags).map_err(one)?;
    let made = report(
        &spec_runner::report::Check {
            bench: &loaded.bench,
            spec: &loaded.spec,
            spec_file: &loaded.spec_file,
            messages: &loaded.messages,
            block: &loaded.block,
            plan: &plan,
            extracted: &extracted,
            unsimulated: &unsimulated(flags),
            defers_layout: flags.switch(DEFER_LAYOUT),
            shard,
            typed: &loaded.typed,
        },
        &stages,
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
            "a command is required: plan, breaks, advance, gather, extract, collect or report"
                .to_string(),
        ));
    };
    let pools = [
        "--first",
        "--first-inputs",
        "--compiled",
        "--simulations",
        "--results",
        "--requests",
    ];
    match command.as_str() {
        "plan" => {
            let valued: Vec<&str> = PLANNED
                .into_iter()
                .chain(["--requests", "--inputs", "--checked"])
                .collect();
            plan_command(&Flags::parse(rest, &valued, &PLANNED_SWITCHES).map_err(one)?)
        }
        "breaks" => {
            let valued: Vec<&str> = PLANNED.into_iter().chain(["--out"]).collect();
            breaks_command(&Flags::parse(rest, &valued, &PLANNED_SWITCHES).map_err(one)?)
        }
        "advance" => {
            let valued: Vec<&str> = pools
                .iter()
                .copied()
                .chain(["--previous", "--failed"])
                .collect();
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
                    "--failed",
                    "--simulation-previous",
                    "--simulation-plan-out",
                    "--simulation-simulations-out",
                    "--simulation-stage",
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
                    "--compiled",
                    "--simulations",
                    "--results",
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
            "no command {command:?}: the runner's commands are plan, breaks, advance, gather, extract, collect and report"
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
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use buffa::{EnumValue, Message, MessageField, UnknownField, UnknownFieldData, UnknownFields};
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::reflect::{
        DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
    };
    use circuit_rust_proto::ledare::{Module, Netlist, Package, Port, module, port};
    use pdk_rust_proto::ledare::{DeviceClass, Pdk};
    use preparation_rust_proto::ledare::spec::Preparation;
    use quantity_rust_proto::ledare::Quantity;
    use spec_format::FileDescriptorSet;
    use spec_report_rust_proto::ledare::SpecReport;
    use spec_runner::{BlockUnderTest, compile, protocol};

    use super::{LOOK_POSTLAYOUT, LOOK_SPLICED, planned_words, run, write_calls};

    /// A stage's simulations, each of `analyses`, of a Monte Carlo sample
    /// where `sample` is above 0, each planned by a call of its own.
    fn stage(simulations: &[(&[compile::analysis::Kind], u32)]) -> super::StageSimulations {
        super::StageSimulations {
            simulations: simulations
                .iter()
                .enumerate()
                .map(|(at, (analyses, sample))| {
                    simulations_rust_proto::ledare::sim::StageSimulation {
                        invocation: format!("test/{at}/measure/0"),
                        position: u32::try_from(at).expect("few"),
                        simulation: MessageField::some(compile::Simulation {
                            analyses: analyses
                                .iter()
                                .map(|kind| compile::Analysis {
                                    kind: Some(kind.clone()),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        }),
                        condition: MessageField::some(compile::Condition {
                            sample: *sample,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The first stage's line counts its distinct simulations by what
    /// costs, a simulation of several analyses by its costliest, each
    /// counted once however many calls plan it, and its Monte Carlo
    /// samples, claiming no sessions. A stage that plans none says nothing.
    #[test]
    fn planned_words_count_a_stages_distinct_simulations_by_what_costs() {
        use compile::analysis::Kind;
        let op = || Kind::Op(Box::default());
        let ac = || Kind::Ac(Box::default());
        let tran = || Kind::Tran(Box::default());
        let dc = || Kind::Dc(Box::default());
        let noise = || Kind::Noise(Box::default());
        assert_eq!(planned_words(&stage(&[])), None);
        // Two calls of one transient are one simulation; samples of a
        // transient are each their own, and counted as samples too.
        assert_eq!(
            planned_words(&stage(&[
                (&[op(), tran()], 0),
                (&[op(), tran()], 0),
                (&[tran()], 1),
                (&[tran()], 2),
                (&[dc()], 0),
                (&[op(), ac()], 3),
                (&[op()], 0),
            ]))
            .as_deref(),
            Some(
                "The pool's first stage plans 6 distinct simulations: 3 transients, 1 DC sweep \
                 and 2 of operating points and AC analyses alone; 3 of them are Monte Carlo \
                 samples"
            )
        );
        // Two calls of one request that differ in their conditions' labels
        // alone, the block's own axes and the supply, which their fixture
        // holds, are one simulation.
        let mut labelled = stage(&[(&[op()], 0), (&[op()], 0)]);
        let condition = labelled.simulations[1].condition.get_or_insert_default();
        condition.swept.push(compile::Swept {
            name: "iin".to_string(),
            ..Default::default()
        });
        condition.supply_class = "core".to_string();
        assert_eq!(
            planned_words(&labelled).as_deref(),
            Some(
                "The pool's first stage plans 1 distinct simulation: 1 of operating points and \
                 AC analyses alone"
            )
        );
        // A noise analysis below a DC sweep, beside a transient.
        assert_eq!(
            planned_words(&stage(&[
                (&[tran()], 0),
                (&[dc(), noise()], 0),
                (&[noise()], 0),
            ]))
            .as_deref(),
            Some(
                "The pool's first stage plans 3 distinct simulations: 1 transient, 1 DC sweep \
                 and 1 noise analysis"
            )
        );
        assert_eq!(
            planned_words(&stage(&[(&[op()], 1)])).as_deref(),
            Some(
                "The pool's first stage plans 1 distinct simulation: 1 of operating points and \
                 AC analyses alone; 1 of them is a Monte Carlo sample"
            )
        );
    }

    /// `write_calls` encodes each requested type's calls, writes an empty file
    /// for a requested type with no calls, and refuses an unrequested type.
    #[test]
    fn write_calls_writes_empty_for_absent_type_and_refuses_unknown() {
        let dir = std::env::temp_dir().join(format!(
            "ledare_spec_runner_write_calls_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let a_path = dir.join("a.binpb").to_string_lossy().into_owned();
        let b_path = dir.join("b.binpb").to_string_lossy().into_owned();
        let requested = BTreeMap::from([
            ("a".to_string(), a_path.clone()),
            ("b".to_string(), b_path.clone()),
        ]);
        let call = protocol::Requests {
            requests: vec![protocol::Request {
                id: "t/0/m/0".to_string(),
                fixture: "bench".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let calls = BTreeMap::from([("a".to_string(), call.clone())]);
        write_calls(&requested, calls).expect("writes calls");
        assert_eq!(std::fs::read(&a_path).expect("a"), call.encode_to_vec());
        assert_eq!(std::fs::read(&b_path).expect("b"), Vec::<u8>::new());

        let unknown = BTreeMap::from([("c".to_string(), protocol::Requests::default())]);
        let err = write_calls(&requested, unknown).expect_err("unknown type refused");
        assert!(err.contains("c"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn encode_unknown(fields: UnknownFields) -> Vec<u8> {
        let mut out = Vec::new();
        fields.write_to(&mut out);
        out
    }

    fn description_bytes(descriptors_bytes: &[u8]) -> Vec<u8> {
        let role = |field: &str, reference: &str, repeated: bool| {
            let mut f = UnknownFields::new();
            f.push(UnknownField {
                number: 1,
                data: UnknownFieldData::LengthDelimited(field.as_bytes().to_vec()),
            });
            f.push(UnknownField {
                number: 2,
                data: UnknownFieldData::LengthDelimited(reference.as_bytes().to_vec()),
            });
            if repeated {
                f.push(UnknownField {
                    number: 3,
                    data: UnknownFieldData::Varint(1),
                });
            }
            encode_unknown(f)
        };
        let mut fields = UnknownFields::new();
        fields.push(UnknownField {
            number: 2,
            data: UnknownFieldData::LengthDelimited(b"ledare.runner_test.ProbeParameters".to_vec()),
        });
        fields.push(UnknownField {
            number: 3,
            data: UnknownFieldData::LengthDelimited(b"ledare.runner_test.ProbeResult".to_vec()),
        });
        fields.push(UnknownField {
            number: 4,
            data: UnknownFieldData::LengthDelimited(descriptors_bytes.to_vec()),
        });
        for encoded_role in [
            role("output", "ledare.Net", false),
            role("sources", "ledare.Source", true),
            role("probes", "ledare.Probe", true),
            role("terminals", "ledare.Terminal", true),
        ] {
            fields.push(UnknownField {
                number: 7,
                data: UnknownFieldData::LengthDelimited(encoded_role),
            });
        }
        encode_unknown(fields)
    }

    fn dyn_message(
        pool: &Arc<DescriptorPool>,
        name: &str,
        fields: Vec<(&str, Field)>,
    ) -> DynamicMessage {
        let mut message = DynamicMessage::new_by_name(pool.clone(), name).expect("message");
        let desc = pool.message(message.message_index());
        for (field_name, value) in fields {
            let field = desc.field_by_name(field_name).expect("field");
            message.try_set(field, value).expect("set field");
        }
        message
    }

    fn dyn_quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
        Field::Message(dyn_message(
            pool,
            "ledare.Quantity",
            vec![
                ("value", Field::F64(value)),
                ("unit", Field::String(unit.to_string())),
            ],
        ))
    }

    /// The tests' spec: a test at the nominal condition and one at two
    /// corners, each of the bench's one instance.
    const SPEC: &str = r#"
spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "good": test(
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("2 V/V"), label = "gain")],
        ),
        "bad": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("2 V/V"), label = "gain")],
        ),
    },
)
"#;

    /// What a check's command reads of its block, written into a directory
    /// of its own, `name`'s: the bench, `spec`, the descriptors, the probe
    /// type's description and the block under test; and the descriptors'
    /// pool.
    struct Written {
        dir: std::path::PathBuf,
        pool: Arc<DescriptorPool>,
        bench_path: std::path::PathBuf,
        spec_path: std::path::PathBuf,
        desc_out: std::path::PathBuf,
        type_out: std::path::PathBuf,
        block_out: std::path::PathBuf,
    }

    impl Written {
        /// The arguments that name them, of `plan` and `report` alike.
        fn arguments(&self) -> Vec<String> {
            vec![
                format!("--bench={}", self.bench_path.display()),
                format!("--spec={}", self.spec_path.display()),
                format!("--descriptors={}", self.desc_out.display()),
                "--parameters-type=ledare.runner_test.TestParameters".to_string(),
                "--requirements-type=ledare.runner_test.TestRequirements".to_string(),
                format!("--block={}", self.block_out.display()),
                format!("--type=probe={}", self.type_out.display()),
            ]
        }
    }

    fn written(name: &str, spec: &str) -> Written {
        let runfiles = runfiles::Runfiles::create().expect("runfiles");
        let desc_path = runfiles
            .rlocation(std::env::var("RUNNER_TEST_DESCRIPTORS").expect("descriptors env"))
            .expect("descriptors file");
        let descriptors_bytes = std::fs::read(desc_path).expect("read descriptors");
        let fds = FileDescriptorSet::decode_from_slice(&descriptors_bytes).expect("decode fds");
        let pool = Arc::new(DescriptorPool::new(fds).expect("pool"));

        let dir =
            std::env::temp_dir().join(format!("ledare_spec_runner_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");

        let bench_path = dir.join("test.bench");
        let spec_path = dir.join("test.spec");
        let desc_out = dir.join("descriptors.binpb");
        let type_out = dir.join("probe.description.binpb");
        let block_out = dir.join("block.binpb");

        std::fs::write(
            &bench_path,
            r#"
follower = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
    },
    labels = [
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {
        "gain": probe(follower, output = net("out")),
    },
)
"#,
        )
        .expect("bench");
        std::fs::write(&spec_path, spec).expect("spec");
        std::fs::write(&desc_out, &descriptors_bytes).expect("descriptors");
        std::fs::write(&type_out, description_bytes(&descriptors_bytes)).expect("description");

        let make_port = |name: &str, dir: port::Direction, role: port::Role| Port {
            name: name.to_string(),
            direction: EnumValue::from(dir),
            role: EnumValue::from(role),
            ..Default::default()
        };
        let dut_pkg = Package {
            top: "amp".to_string(),
            modules: vec![Module {
                name: "amp".to_string(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![
                    make_port("out", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                    make_port("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["mid", "out", "vdd", "vss"].map(String::from).to_vec(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let parameters = dyn_message(
            &pool,
            "ledare.runner_test.TestParameters",
            vec![("bias_current", dyn_quantity(&pool, 10e-6, "A"))],
        )
        .encode_to_vec();
        let requirements = dyn_message(
            &pool,
            "ledare.runner_test.TestRequirements",
            vec![("load", dyn_quantity(&pool, 1e-12, "F"))],
        )
        .encode_to_vec();
        let block = BlockUnderTest {
            pdk: MessageField::some(Pdk {
                name: "test".to_string(),
                device_classes: vec![DeviceClass {
                    name: "core".to_string(),
                    nominal_supply: MessageField::some(Quantity {
                        value: Some(1.8),
                        unit: Some("V".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            dut: MessageField::some(compile::Fixture {
                testbench: MessageField::some(dut_pkg),
                ..Default::default()
            }),
            parameters,
            requirements,
            report: MessageField::some(SpecReport {
                block: "//test:block".to_string(),
                pdk: "test".to_string(),
                module: "amp_0".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        std::fs::write(&block_out, block.encode_to_vec()).expect("block");
        Written {
            dir,
            pool,
            bench_path,
            spec_path,
            desc_out,
            type_out,
            block_out,
        }
    }

    /// `spec_runner report --extracted=<replayed.binpb>` validates every
    /// replayed extraction against its call's declared result type and its
    /// fields' stated units, both on the full spec and under `--test`.
    #[test]
    fn report_command_validates_replayed_extractions() {
        let written = written("replay", SPEC);
        let (dir, pool) = (written.dir.clone(), written.pool.clone());
        let plan_out = dir.join("plan.binpb");
        let extracted_out = dir.join("extracted.binpb");
        let report_all_out = dir.join("report_all.txtpb");
        let report_one_out = dir.join("report_one.txtpb");
        std::fs::write(&plan_out, Preparation::default().encode_to_vec()).expect("plan");

        let replayed = protocol::Responses {
            responses: vec![
                // Valid call, including `"any"` field holding a level (`dBm`).
                protocol::Response {
                    id: "good/0/gain/0".to_string(),
                    outcome: Some(protocol::response::Outcome::Result(Box::new(
                        protocol::Packed {
                            type_name: "ledare.runner_test.ProbeResult".to_string(),
                            payload: dyn_message(
                                &pool,
                                "ledare.runner_test.ProbeResult",
                                vec![
                                    ("gain", dyn_quantity(&pool, 5.0, "V/V")),
                                    ("anything", dyn_quantity(&pool, -10.0, "dBm")),
                                ],
                            )
                            .encode_to_vec(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                // Same-dimension mismatch (`mV` in `"V"` field `levels`).
                protocol::Response {
                    id: "bad/0/gain/0".to_string(),
                    outcome: Some(protocol::response::Outcome::Result(Box::new(
                        protocol::Packed {
                            type_name: "ledare.runner_test.ProbeResult".to_string(),
                            payload: dyn_message(
                                &pool,
                                "ledare.runner_test.ProbeResult",
                                vec![
                                    ("gain", dyn_quantity(&pool, 5.0, "V/V")),
                                    (
                                        "levels",
                                        Field::Map(MapValue::from_entries(vec![(
                                            MapKey::String("tail".to_string()),
                                            dyn_quantity(&pool, 900.0, "mV"),
                                        )])),
                                    ),
                                ],
                            )
                            .encode_to_vec(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                // Wrong declared message type (`ProbeParameters` instead of `ProbeResult`).
                protocol::Response {
                    id: "bad/1/gain/0".to_string(),
                    outcome: Some(protocol::response::Outcome::Result(Box::new(
                        protocol::Packed {
                            type_name: "ledare.runner_test.ProbeParameters".to_string(),
                            payload: dyn_message(
                                &pool,
                                "ledare.runner_test.ProbeParameters",
                                vec![("per_decade", Field::I32(10))],
                            )
                            .encode_to_vec(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        std::fs::write(&extracted_out, replayed.encode_to_vec()).expect("extracted");

        let base_args = |out: &std::path::Path| -> Vec<String> {
            let mut given = vec!["report".to_string()];
            given.extend(written.arguments());
            given.extend([
                format!("--plan={}", plan_out.display()),
                format!("--extracted={}", extracted_out.display()),
                format!("--out={}", out.display()),
            ]);
            given
        };

        run(&base_args(&report_all_out)).expect("report succeeds with errors recorded");
        let report_text = std::fs::read_to_string(&report_all_out).expect("read report");
        assert!(report_text.contains("test: \"test_good\""), "{report_text}");
        assert!(
            report_text.contains(
                r#"bad/0/gain/0: gain (probe): levels[\"tail\"] is in \"mV\", where its field states \"V\": return it in \"V\", or state [(ledare.dimension) = \"mV\"] on the field"#
            ),
            "{report_text}"
        );
        assert!(
            report_text.contains(
                "bad/1/gain/0: gain (probe): extracted a ledare.runner_test.ProbeParameters, not its declared result ledare.runner_test.ProbeResult"
            ),
            "{report_text}"
        );

        // Selecting only `--test=test_good` against the full replayed file
        // records `test_good` cleanly with no errors.
        let mut selected_args = base_args(&report_one_out);
        selected_args.push("--test=test_good".to_string());
        run(&selected_args).expect("selected report succeeds");
        let selected_text = std::fs::read_to_string(&report_one_out).expect("read selected report");
        assert!(
            selected_text.contains("test: \"test_good\""),
            "{selected_text}"
        );
        assert!(!selected_text.contains("errors {"), "{selected_text}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `spec_runner plan` of `look`'s pool of its own, of `written`'s check,
    /// with `extra` arguments: the calls that it plans, by their ids, or
    /// every error.
    fn planned_look(written: &Written, look: &str, extra: &[&str]) -> Result<Vec<String>, String> {
        let path = written.dir.join("own.look");
        std::fs::write(&path, look).expect("look");
        let requests = written.dir.join("requests.binpb");
        let inputs = written.dir.join("inputs.binpb");
        let mut given = vec!["plan".to_string()];
        given.extend(written.arguments());
        given.extend([
            "--stages=1".to_string(),
            format!("--look={}", path.display()),
            format!("--requests=probe={}", requests.display()),
            format!("--inputs=probe={}", inputs.display()),
        ]);
        given.extend(extra.iter().map(|found| found.to_string()));
        run(&given).map_err(|errors| errors.join("\n"))?;
        let bytes = std::fs::read(&requests).expect("requests");
        let planned = protocol::Requests::decode_from_slice(&bytes).expect("decode");
        Ok(planned.requests.into_iter().map(|found| found.id).collect())
    }

    /// Given a look, `plan` plans a pool of the look's own
    /// (proposals/done/looks.md, steps 8 and 9): each query that simulates
    /// lowered to a test of its measures at its conditions, each call
    /// `<query>/<index>/<measure>/<sample>`, a population's samples among
    /// them, of a query's `seeds` those that they keep alone, an instance
    /// that it alters or writes whole among its measures, each call's
    /// compile inputs naming the nets inside the block that its columns
    /// read, and none of the spec's tests or of the look's query of one.
    #[test]
    fn plan_of_a_look_plans_its_queries_that_simulate() {
        let written = written("look", SPEC);
        let look = r#"
look(
    queries = {
        "read": query(test = "good", columns = [v(net("out"))]),
        "warm": query(
            simulate = [bench().gain, spread := monte_carlo(bench().gain, samples = 2)],
            conditions = temperatures(-40, 125),
            columns = [v(net("out"))],
        ),
        "nominal": query(simulate = [bench().gain]),
        "kept": query(
            simulate = [bench().gain, spread := monte_carlo(bench().gain, samples = 3)],
            conditions = temperatures(-40, 125),
            seeds = [2],
        ),
        "low": query(simulate = [low := altered(bench().gain, output = net("vdd"))]),
        "whole": query(
            simulate = [own := probe(bench().follower, output = net("vdd"))],
            columns = [v(net("DUT/mid")), v(net("out"))],
        ),
    },
)
"#;
        // Of a query that keeps a seed, that sample alone of the
        // population, by its place in it, and its call of no population.
        assert_eq!(
            planned_look(&written, look, &[]).expect("plans"),
            [
                "warm/0/gain/0",
                "warm/0/spread/0",
                "warm/0/spread/1",
                "warm/1/gain/0",
                "warm/1/spread/0",
                "warm/1/spread/1",
                "nominal/0/gain/0",
                "kept/0/gain/0",
                "kept/0/spread/1",
                "kept/1/gain/0",
                "kept/1/spread/1",
                "low/0/low/0",
                "whole/0/own/0",
            ]
        );
        // Each call's compile inputs name the nets inside the block that its
        // query's columns read, which `gather` saves beside its probes.
        let bytes = std::fs::read(written.dir.join("inputs.binpb")).expect("inputs");
        let inputs = protocol::CompileInputs::decode_from_slice(&bytes).expect("decode");
        let saves: Vec<(&str, Vec<&str>)> = inputs
            .calls
            .iter()
            .filter(|call| !call.saves.is_empty())
            .map(|call| {
                (
                    call.id.as_str(),
                    call.saves.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(saves, [("whole/0/own/0", vec!["DUT/mid"])]);
        let _ = std::fs::remove_dir_all(&written.dir);
    }

    /// A look after layout plans on the schematic too, for its check, and says
    /// so, as the circuit there doesn't: a net that only the extracted circuit
    /// names is saved in that round, by the kind that the look writes and
    /// never by the path's form, and refused of a look before layout. The
    /// block's paths are walked on its schematic in either.
    #[test]
    fn plan_of_a_look_reads_an_extracted_net_where_its_target_reads_one() {
        let written = written("look_extracted", SPEC);
        let look = |column: &str| {
            format!(
                "look(queries = {{\"q\": query(simulate = [bench().gain], columns = [{column}])}})"
            )
        };
        let node = look("v(extracted_net(\"DUT/XX1.mid\"))");
        for switch in [LOOK_POSTLAYOUT, LOOK_SPLICED] {
            planned_look(&written, &node, &[switch]).expect("plans");
            let bytes = std::fs::read(written.dir.join("inputs.binpb")).expect("inputs");
            let inputs = protocol::CompileInputs::decode_from_slice(&bytes).expect("decode");
            assert_eq!(inputs.calls[0].saves, ["DUT/XX1.mid"]);
            assert!(inputs.calls[0].readings.is_empty());
        }
        let refused = planned_look(&written, &node, &[]).expect_err("refused");
        assert!(
            refused.contains("own.look:1:")
                && refused.contains("names a net of an extracted circuit, and the look reads none"),
            "{refused}"
        );
        for (column, why) in [
            ("v(extracted_net(\"DUT/mid\"))", "write v(net(\"DUT/mid\"))"),
            (
                "v(port(\"DUT/XX1.mid\"))",
                "v(port(\"DUT/XX1.mid\")) names nothing of the block's schematic",
            ),
        ] {
            let refused =
                planned_look(&written, &look(column), &[LOOK_POSTLAYOUT]).expect_err("refused");
            assert!(refused.contains(why), "{refused}");
        }
        // A check's pool, of no look, takes neither switch.
        let mut check = vec!["plan".to_string()];
        check.extend(written.arguments());
        check.extend([
            "--stages=1".to_string(),
            format!("--requests=probe={}", written.dir.join("r.binpb").display()),
            format!("--inputs=probe={}", written.dir.join("i.binpb").display()),
            LOOK_SPLICED.to_string(),
        ]);
        let refused = run(&check).expect_err("refused").join("\n");
        assert!(refused.contains("give them with --look"), "{refused}");
        let _ = std::fs::remove_dir_all(&written.dir);
    }

    /// The look is checked as its check checks it before it is lowered, an
    /// instance that the bench lacks refused, altered or not, and so are a
    /// seed that no population has and a check's filter.
    #[test]
    fn plan_of_a_look_refuses_what_it_cant_plan() {
        let written = written("look_refused", SPEC);
        let refused =
            |look: &str, extra: &[&str]| planned_look(&written, look, extra).expect_err("refused");
        let unknown = refused(
            r#"look(queries = {"q": query(simulate = [bench().missing])})"#,
            &[],
        );
        assert!(
            unknown.contains("the bench has no measurement missing: its measurements are gain"),
            "{unknown}"
        );
        let altered = refused(
            r#"look(queries = {"q": query(simulate = [low := altered(bench().missing, output = net("vdd"))])})"#,
            &[],
        );
        assert!(
            altered.contains("own.look:1:")
                && altered
                    .contains("the bench has no measurement missing: its measurements are gain"),
            "{altered}"
        );
        // A seed that no population has, which the look's check refuses
        // alike, before anything plans.
        let unmatched = refused(
            r#"look(queries = {"q": query(simulate = [spread := monte_carlo(bench().gain, samples = 3)], seeds = [2, 9])})"#,
            &[],
        );
        assert!(
            unmatched.contains("own.look:1:")
                && unmatched.contains(
                    "query q's seeds keep sample 9, which no population of its calls has"
                )
                && !unmatched.contains("sample 2,"),
            "{unmatched}"
        );
        let filtered = refused(
            r#"look(queries = {"q": query(simulate = [bench().gain])})"#,
            &["--test=test_good"],
        );
        assert!(
            filtered.contains(
                "--look plans a pool of the look's own, which takes none of a check's filters"
            ),
            "{filtered}"
        );
        let _ = std::fs::remove_dir_all(&written.dir);
    }

    /// `spec_runner gather` reports both first-stage `plan` errors and
    /// later-stage `advance` errors as one message naming the test, measure,
    /// sample, condition values and stage, with the exception as headline and
    /// the traceback indented below.
    #[test]
    fn gather_command_reports_condition_and_stage_for_planning_and_advancing_errors() {
        let dir = std::env::temp_dir().join(format!(
            "ledare_spec_runner_gather_errors_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");

        let runfiles = runfiles::Runfiles::create().expect("runfiles");
        let desc_path = runfiles
            .rlocation(std::env::var("RUNNER_TEST_DESCRIPTORS").expect("descriptors env"))
            .expect("descriptors file");
        let descriptors_bytes = std::fs::read(desc_path).expect("read descriptors");

        // A search type of at most 2 stages (`search = true`, `max_stages = 2`).
        let search_desc = {
            let mut fields = UnknownFields::new();
            fields.push(UnknownField {
                number: 2,
                data: UnknownFieldData::LengthDelimited(
                    b"ledare.runner_test.ProbeParameters".to_vec(),
                ),
            });
            fields.push(UnknownField {
                number: 3,
                data: UnknownFieldData::LengthDelimited(b"ledare.runner_test.ProbeResult".to_vec()),
            });
            fields.push(UnknownField {
                number: 4,
                data: UnknownFieldData::LengthDelimited(descriptors_bytes),
            });
            fields.push(UnknownField {
                number: 5,
                data: UnknownFieldData::Varint(1),
            });
            fields.push(UnknownField {
                number: 6,
                data: UnknownFieldData::Varint(2),
            });
            encode_unknown(fields)
        };
        let type_path = dir.join("scan.description.binpb");
        std::fs::write(&type_path, search_desc).expect("type");

        let id = "threshold/1/thresh/0";
        let first_req = protocol::Requests {
            requests: vec![protocol::Request {
                id: id.to_string(),
                fixture: "bench".to_string(),
                call: Some(protocol::request::Call::Plan(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        };
        let first_inputs = protocol::CompileInputs {
            fixtures: BTreeMap::from([("bench".to_string(), compile::Fixture::default())]),
            calls: vec![protocol::CompileCall {
                id: id.to_string(),
                fixture: "bench".to_string(),
                condition: MessageField::some(compile::Condition {
                    corner: "fs".to_string(),
                    passive_corner: "tt".to_string(),
                    temperature: MessageField::some(Quantity {
                        value: Some(125.0),
                        unit: Some("degC".to_string()),
                        ..Default::default()
                    }),
                    supply_scale: MessageField::some(Quantity {
                        value: Some(0.9),
                        unit: Some("1".to_string()),
                        ..Default::default()
                    }),
                    supply_class: "core".to_string(),
                    swept: vec![compile::Swept {
                        name: "common_mode".to_string(),
                        quantity: MessageField::some(Quantity {
                            value: Some(0.8),
                            unit: Some("1".to_string()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let first_path = dir.join("first.binpb");
        let inputs_path = dir.join("inputs.binpb");
        std::fs::write(&first_path, first_req.encode_to_vec()).expect("first");
        std::fs::write(&inputs_path, first_inputs.encode_to_vec()).expect("inputs");

        let gather_args =
            |responses: &std::path::Path, previous: Option<&std::path::Path>, stage: u32| {
                let mut args = vec![
                    "gather".to_string(),
                    format!("--first=scan={}", first_path.display()),
                    format!("--first-inputs=scan={}", inputs_path.display()),
                    format!("--type=scan={}", type_path.display()),
                    format!("--responses=scan={}", responses.display()),
                    format!(
                        "--simulation-plan-out={}",
                        dir.join(format!("plan_{stage}.binpb")).display()
                    ),
                    format!(
                        "--simulation-simulations-out={}",
                        dir.join(format!("sims_{stage}.binpb")).display()
                    ),
                    format!("--simulation-stage={stage}"),
                ];
                if let Some(prev) = previous {
                    args.push(format!("--simulation-previous={}", prev.display()));
                }
                args
            };

        // Round 0: plan raises.
        let plan_err_path = dir.join("plan_err.binpb");
        let plan_err = protocol::Responses {
            responses: vec![protocol::Response {
                id: id.to_string(),
                outcome: Some(protocol::response::Outcome::Error(
                    "Traceback (most recent call last):\n  File \"m.py\", line 8, in plan\n    raise ValueError(\"bad plan\")\nValueError: bad plan\n"
                        .to_string(),
                )),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&plan_err_path, plan_err.encode_to_vec()).expect("plan_err");
        let errors = run(&gather_args(&plan_err_path, None, 0)).expect_err("plan error");
        assert_eq!(errors.len(), 1);
        assert_eq!(
            errors[0].lines().next(),
            Some(
                "test threshold, measure thresh [threshold/1/thresh/0] (fs, 125 °C, supply 0.9x, common_mode=0.8), plan (stage 1): ValueError: bad plan"
            )
        );
        assert!(errors[0].contains("\n  Traceback (most recent call last):"));

        // Succeed round 0, then fail round 1 (advance from stage 1).
        let plan_ok_path = dir.join("plan_ok.binpb");
        let plan_ok = protocol::Responses {
            responses: vec![protocol::Response {
                id: id.to_string(),
                outcome: Some(protocol::response::Outcome::Planned(Box::new(
                    protocol::Planned {
                        plans: vec![compile::Simulation {
                            analyses: vec![compile::Analysis {
                                kind: Some(compile::analysis::Kind::Op(Box::default())),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        state: MessageField::some(
                            preparation_rust_proto::ledare::spec::WorkflowState {
                                type_name: "test.State".to_string(),
                                ..Default::default()
                            },
                        ),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&plan_ok_path, plan_ok.encode_to_vec()).expect("plan_ok");
        run(&gather_args(&plan_ok_path, None, 0)).expect("round 0 gathers");

        let adv_err_path = dir.join("adv_err.binpb");
        let adv_err = protocol::Responses {
            responses: vec![protocol::Response {
                id: id.to_string(),
                outcome: Some(protocol::response::Outcome::Error(
                    "Traceback (most recent call last):\n  File \"m.py\", line 20, in advance\n    raise ValueError(\"threshold scan has no resolved negative-to-positive transition\")\nValueError: threshold scan has no resolved negative-to-positive transition\n"
                        .to_string(),
                )),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&adv_err_path, adv_err.encode_to_vec()).expect("adv_err");
        let prev_plan = dir.join("plan_0.binpb");
        let errors =
            run(&gather_args(&adv_err_path, Some(&prev_plan), 1)).expect_err("advance error");
        assert_eq!(errors.len(), 1);
        assert_eq!(
            errors[0].lines().next(),
            Some(
                "test threshold, measure thresh [threshold/1/thresh/0] (fs, 125 °C, supply 0.9x, common_mode=0.8), advance from stage 1: ValueError: threshold scan has no resolved negative-to-positive transition"
            )
        );
        assert!(errors[0].contains("\n  Traceback (most recent call last):"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
