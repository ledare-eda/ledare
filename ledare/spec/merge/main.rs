// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Merges a stage's plan and makes its solver sessions
//! (`preparation_merge::merge`), as simulation.bzl's `LedareMerge` actions
//! and `preparation.merge` run it:
//!
//!     preparation_merge --manifest=<plan> --requests=<directory>
//!         --output=<plan> --requests-output=<directory>
//!         [--mismatch-requests-output=<directory>] [--plots-output=<directory>]
//!
//! `--plots-output` is where it marks each session's plots
//! (`preparation_merge::merge`), which a pool's actions give it.
//!
//! It prints why it fails on stderr, and exits with status 1.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use prost::Message;

#[derive(Default)]
struct Arguments {
    manifest: Option<PathBuf>,
    requests: Option<PathBuf>,
    output: Option<PathBuf>,
    requests_output: Option<PathBuf>,
    mismatch_requests_output: Option<PathBuf>,
    plots_output: Option<PathBuf>,
}

fn arguments(mut given: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut found = Arguments::default();
    let mut mismatch_given = false;
    while let Some(argument) = given.next() {
        let (flag, value) = match argument.split_once('=') {
            Some((flag, value)) => (flag.to_string(), value.to_string()),
            None => {
                let value = given
                    .next()
                    .ok_or_else(|| format!("{argument} needs a value"))?;
                (argument, value)
            }
        };
        let value = PathBuf::from(value);
        let into = match flag.as_str() {
            "--manifest" => &mut found.manifest,
            "--requests" => &mut found.requests,
            "--output" => &mut found.output,
            "--requests-output" => &mut found.requests_output,
            "--plots-output" => &mut found.plots_output,
            "--mismatch-requests-output" => {
                if std::mem::replace(&mut mismatch_given, true) {
                    return Err(format!("{flag} is given twice"));
                }
                // As an empty one is none.
                found.mismatch_requests_output =
                    Some(value).filter(|path| !path.as_os_str().is_empty());
                continue;
            }
            _ => return Err(format!("unknown argument {flag}")),
        };
        if into.replace(value).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    Ok(found)
}

fn run() -> Result<(), String> {
    let given = arguments(std::env::args().skip(1))?;
    let manifest = given.manifest.ok_or("--manifest is required")?;
    let requests = given.requests.ok_or("--requests is required")?;
    let output = given.output.ok_or("--output is required")?;
    let requests_output = given
        .requests_output
        .ok_or("--requests-output is required")?;
    let plan = preparation_merge::merge(
        &manifest,
        &requests,
        &requests_output,
        given.mismatch_requests_output.as_deref(),
        given.plots_output.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    write(&output, &plan.encode_to_vec())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|cause| format!("can't write {}: {cause}", path.display()))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
