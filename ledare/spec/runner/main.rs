//! The runner of benches and specs as data, as a spec check's actions run it
//! (runner.bzl). One command so far:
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
//! gives it, which the type's program answers in an action of its own. A
//! file that doesn't check, or a call that can't be made, fails it, each
//! reason on a line of its own; Bazel caches no failed action.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use spec_format::{
    Diagnostic, File, FileDescriptorSet, MeasurementType, Schema, check, read_bench, read_spec,
};
use spec_runner::BlockUnderTest;
use spec_runner::plan::{Check, plan};
use spec_runner::scope::Messages;

/// The condition's message, which a bench's and a spec's expressions read
/// (`condition.vdd`).
const CONDITION: &str = "ledare.Condition";

#[derive(Default)]
struct Args {
    bench: String,
    spec: String,
    descriptors: String,
    parameters_type: String,
    requirements_type: String,
    block: String,
    stages: u32,
    unsimulated: Vec<String>,
    /// Each type's name and its description's path, in their order.
    types: Vec<(String, String)>,
    /// Each type's name and the path of its requests.
    requests: BTreeMap<String, String>,
}

fn parse_args(arguments: &[String]) -> Result<Args, String> {
    let Some((command, rest)) = arguments.split_first() else {
        return Err("a command is required: plan".to_string());
    };
    if command != "plan" {
        return Err(format!(
            "no command {command:?}: the runner's command is plan"
        ));
    }
    let mut args = Args::default();
    for argument in rest {
        let (flag, value) = argument
            .split_once('=')
            .ok_or_else(|| format!("{argument:?} isn't --<flag>=<value>"))?;
        let pair = || {
            value
                .split_once('=')
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .ok_or_else(|| format!("{argument} isn't {flag}=<name>=<path>"))
        };
        match flag {
            "--bench" => args.bench = value.to_string(),
            "--spec" => args.spec = value.to_string(),
            "--descriptors" => args.descriptors = value.to_string(),
            "--parameters-type" => args.parameters_type = value.to_string(),
            "--requirements-type" => args.requirements_type = value.to_string(),
            "--block" => args.block = value.to_string(),
            "--stages" => {
                args.stages = value
                    .parse()
                    .map_err(|_| format!("--stages={value} isn't a number of stages"))?;
            }
            "--unsimulated" => args.unsimulated.push(value.to_string()),
            "--type" => args.types.push(pair()?),
            "--requests" => {
                let (name, path) = pair()?;
                if args.requests.insert(name.clone(), path).is_some() {
                    return Err(format!("--requests names {name} twice"));
                }
            }
            _ => return Err(format!("unknown argument {argument:?}")),
        }
    }
    for (name, value) in [
        ("--bench", &args.bench),
        ("--spec", &args.spec),
        ("--descriptors", &args.descriptors),
        ("--parameters-type", &args.parameters_type),
        ("--requirements-type", &args.requirements_type),
        ("--block", &args.block),
    ] {
        if value.is_empty() {
            return Err(format!("{name} is required"));
        }
    }
    if args.stages == 0 {
        return Err("--stages is required, a positive number".to_string());
    }
    let named: Vec<&String> = args.types.iter().map(|(name, _)| name).collect();
    let requested: Vec<&String> = args.requests.keys().collect();
    let mut sorted = named.clone();
    sorted.sort();
    if sorted != requested {
        return Err("--requests names each --type's requests once".to_string());
    }
    Ok(args)
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

/// Every diagnostic, rendered as a reader of `bench` and `spec` finds it.
fn rendered(diagnostics: &[Diagnostic], args: &Args, bench: &str, spec: &str) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| match diagnostic.file {
            File::Bench => diagnostic.render(&args.bench, bench),
            File::Spec => diagnostic.render(&args.spec, spec),
        })
        .collect()
}

fn run(args: &Args) -> Result<(), Vec<String>> {
    let one = |why: String| vec![why];
    let (bench_text, spec_text) = (
        text(&args.bench).map_err(one)?,
        text(&args.spec).map_err(one)?,
    );
    let (bench, spec) = match (read_bench(&bench_text), read_spec(&spec_text)) {
        (Ok(bench), Ok(spec)) => (bench, spec),
        (bench, spec) => {
            let mut all = Vec::new();
            for errors in [bench.err(), spec.err()].into_iter().flatten() {
                all.extend(rendered(&errors, args, &bench_text, &spec_text));
            }
            return Err(all);
        }
    };
    let block = BlockUnderTest::decode_from_slice(&read(&args.block).map_err(one)?)
        .map_err(|error| vec![format!("{}: {error}", args.block)])?;
    let package = block
        .dut
        .as_option()
        .and_then(|dut| dut.testbench.as_option())
        .ok_or_else(|| {
            one(format!(
                "{}: the block under test has no circuit",
                args.block
            ))
        })?;
    let ports: Vec<String> = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .map(|top| top.ports.iter().map(|port| port.name.clone()).collect())
        .unwrap_or_default();
    let descriptors = FileDescriptorSet::decode_from_slice(&read(&args.descriptors).map_err(one)?)
        .map_err(|error| vec![format!("{}: {error}", args.descriptors)])?;
    let mut types = Vec::new();
    for (name, path) in &args.types {
        types
            .push(MeasurementType::from_description(name, &read(path).map_err(one)?).map_err(one)?);
    }
    let schema = Schema::new(
        descriptors.clone(),
        &args.parameters_type,
        &args.requirements_type,
        CONDITION,
        types.clone(),
        &ports,
    )
    .map_err(one)?;
    let diagnostics = check(&bench, &spec, &schema);
    if !diagnostics.is_empty() {
        return Err(rendered(&diagnostics, args, &bench_text, &spec_text));
    }
    let mut pool = DescriptorPool::new(descriptors)
        .map_err(|error| vec![format!("the block's descriptors: {error}")])?;
    for found in &types {
        pool.add_file_descriptor_set(found.descriptors.clone())
            .map_err(|error| vec![format!("{}'s descriptors: {error}", found.name)])?;
    }
    let pool = Arc::new(pool);
    let messages = Messages::decode(
        pool.clone(),
        &args.parameters_type,
        &block.parameters,
        &args.requirements_type,
        &block.requirements,
    )
    .map_err(one)?;
    let planned = plan(&Check {
        bench: &bench,
        spec: &spec,
        bench_file: &args.bench,
        pool,
        types: &types,
        block: &block,
        messages: &messages,
        stages: args.stages,
        unsimulated: &args.unsimulated,
    })?;
    for (name, requests) in planned {
        let path = &args.requests[&name];
        std::fs::write(path, requests.encode_to_vec())
            .map_err(|error| vec![format!("{path}: {error}")])?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&arguments) {
        Ok(args) => args,
        Err(why) => {
            eprintln!("spec_runner: {why}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(errors) => {
            for error in errors {
                eprintln!("{}", error.trim_end());
            }
            ExitCode::FAILURE
        }
    }
}
