// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the show calls of a spec view's check, a file a type, of each
//! type that shows (`Description.shows`, of `--type`'s description; an
//! empty file of the others): of each call whose id ends with `/0`
//! (non-sample calls, plus sample 0 of a Monte Carlo or gradient population,
//! whose sessions may simulate with mismatch models), what its extraction
//! was given, from the pool's last plan and its results as the runner's
//! `extract` gives them (`spec_runner::rounds::extractions`), with each
//! analysis's result naming its plot and each series its vector there,
//! holding no value (`Form::Named`), and the result that its extraction gave
//! (`extracted.binpb`).
//!
//! ```text
//! figure_requests --plan=<plan.binpb> --block=<block_under_test.binpb>
//!     --first=<type>=<requests.binpb>...
//!     --first-inputs=<type>=<compile_inputs.binpb>...
//!     --plans=<stage>=<plans.binpb>...
//!     [--results=<dir>]... [--mismatch-results=<dir>]...
//!     --extracted=<extracted.binpb> --type=<type>=<description.binpb>...
//!     --requests=<type>=<show_requests.binpb>...
//! ```
//!
//! A spec view's rule runs it, and each type's program on its calls with the
//! same results' directories in the same order, so that no check runs them
//! (ledare/ledare.bzl, `_view_figures`). It reads only the results of the
//! calls of the types that it writes calls of.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::{Message, UnknownFieldData, UnknownFields};
use preparation_rust_proto::ledare::spec::Preparation;
use spec_runner::BlockUnderTest;
use spec_runner::encode::requests_bytes;
use spec_runner::lookup::StagePlans;
use spec_runner::protocol::request::Call;
use spec_runner::protocol::response::Outcome;
use spec_runner::protocol::{CompileInputs, Requests, Responses, Show};
use spec_runner::readback::coefficients;
use spec_runner::results::{Form, Results};
use spec_runner::rounds::{First, extractions};

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn decoded<M: Message + Default>(path: &str) -> Result<M, String> {
    build_decode::decode(&read(path)?).map_err(|error| format!("{path}: {error}"))
}

/// Whether a type's description says that it shows: its field `shows`, 8,
/// read as the checker reads a description's fields, by number
/// (spec_format's `MeasurementType::from_description`).
fn shows(description: &[u8]) -> Result<bool, String> {
    let fields = UnknownFields::decode_from_slice(description)
        .map_err(|error| format!("a description doesn't decode: {error}"))?;
    Ok(fields.into_iter().any(
        |field| matches!((field.number, field.data), (8, UnknownFieldData::Varint(v)) if v != 0),
    ))
}

fn run() -> Result<(), String> {
    let mut given: Vec<(String, String)> = Vec::new();
    for argument in std::env::args().skip(1) {
        let (flag, value) = argument
            .split_once('=')
            .ok_or_else(|| format!("{argument}: unknown argument"))?;
        given.push((flag.to_string(), value.to_string()));
    }
    let all = |flag: &str| -> Vec<&str> {
        given
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect()
    };
    let one = |flag: &str| -> Result<&str, String> {
        match all(flag).as_slice() {
            [one] => Ok(one),
            _ => Err(format!("{flag} is given once")),
        }
    };
    let named = |flag: &str| -> Result<BTreeMap<String, String>, String> {
        all(flag)
            .into_iter()
            .map(|value| {
                value
                    .split_once('=')
                    .map(|(name, path)| (name.to_string(), path.to_string()))
                    .ok_or_else(|| format!("{flag}={value} isn't {flag}=<type>=<path>"))
            })
            .collect()
    };
    let plan: Preparation = decoded(one("--plan")?)?;
    let block: BlockUnderTest = decoded(one("--block")?)?;
    let mut calls = BTreeMap::new();
    for (name, path) in named("--first")? {
        calls.insert(name, decoded::<Requests>(&path)?);
    }
    let mut compile_inputs = BTreeMap::new();
    for (name, path) in named("--first-inputs")? {
        compile_inputs.insert(name, decoded::<CompileInputs>(&path)?);
    }
    let requested = named("--requests")?;
    let mut showing = BTreeSet::new();
    for (name, path) in named("--type")? {
        if shows(&read(&path)?)? {
            showing.insert(name);
        }
    }
    // Calls of the types that show whose id ends with `/0` (non-sample
    // calls, plus sample 0 of a Monte Carlo or gradient population).
    let shown: BTreeSet<String> = calls
        .iter()
        .filter(|(name, _)| showing.contains(*name))
        .flat_map(|(_, requests)| requests.requests.iter().map(|r| r.id.clone()))
        .filter(|id| id.ends_with("/0"))
        .collect();
    let mut plans = StagePlans::new();
    for value in all("--plans") {
        let (stage, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--plans={value} isn't --plans=<stage>=<path>"))?;
        let stage: u32 = stage
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("--plans={value}: stage is a positive integer"))?;
        let responses: Responses = decoded(path)?;
        plans.add(stage, &responses)?;
    }
    let first = First::new(calls, compile_inputs)?;
    let mut own = plan.clone();
    own.invocations
        .retain(|invocation| shown.contains(&invocation.id));
    let paths = |flag: &str| all(flag).into_iter().map(PathBuf::from).collect();
    // SAFETY: the directories that the command line names are the action's
    // inputs, the solver target's outputs, which no build modifies or
    // truncates while the action runs.
    let mut results = unsafe {
        Results::new(
            paths("--results"),
            paths("--mismatch-results"),
            &plan.combined,
        )
    };
    // Each show call names its extraction's analyses' plots, holding no
    // value: the view's rule gives each type's show action the same
    // results' directories in the same order (ledare/ledare.bzl,
    // `_view_figures`).
    let (extracted_calls, _) = extractions(
        &own,
        &first,
        &plans,
        &mut results,
        &coefficients(&block),
        Form::Named,
    )?;
    let extracted: Responses = decoded(one("--extracted")?)?;
    let results_of: BTreeMap<&str, &Outcome> = extracted
        .responses
        .iter()
        .filter_map(|r| r.outcome.as_ref().map(|o| (r.id.as_str(), o)))
        .collect();
    for (name, path) in &requested {
        let mut out = Requests::default();
        if let Some(found) = extracted_calls.get(name).filter(|_| showing.contains(name)) {
            out.views = found.views.clone();
            for request in &found.requests {
                let (Some(Call::Extract(extract)), Some(Outcome::Result(result))) =
                    (&request.call, results_of.get(request.id.as_str()))
                else {
                    continue;
                };
                let mut shows = request.clone();
                shows.call = Some(Call::Show(Box::new(Show {
                    state: extract.state.clone(),
                    results: extract.results.clone(),
                    result: buffa::MessageField::some((**result).clone()),
                    ..Default::default()
                })));
                out.requests.push(shows);
            }
        }
        let bytes = requests_bytes(&format!("{name}'s show calls"), &out)?;
        std::fs::write(path, bytes).map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("figure_requests: {why}");
            ExitCode::FAILURE
        }
    }
}
