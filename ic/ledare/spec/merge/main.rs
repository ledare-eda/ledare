//! Merges a stage's planning batches into one plan and its solver sessions
//! (`preparation_merge::merge`), as simulation.bzl's `LedareMerge` actions
//! and `preparation.merge` run it:
//!
//!     preparation_merge --manifest=<plan> ... --requests=<directory> ...
//!         --output=<plan> --requests-output=<directory>
//!         [--mismatch-requests-output=<directory>]
//!
//! It prints why it fails on stderr, and exits with status 1.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use prost::Message;

#[derive(Default)]
struct Arguments {
    manifests: Vec<PathBuf>,
    requests: Vec<PathBuf>,
    output: Option<PathBuf>,
    requests_output: Option<PathBuf>,
    mismatch_requests_output: Option<PathBuf>,
}

fn arguments(mut given: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut found = Arguments::default();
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
        match flag.as_str() {
            "--manifest" => found.manifests.push(value),
            "--requests" => found.requests.push(value),
            "--output" => found.output = Some(value),
            "--requests-output" => found.requests_output = Some(value),
            "--mismatch-requests-output" => {
                // As an empty one is none.
                found.mismatch_requests_output =
                    Some(value).filter(|path| !path.as_os_str().is_empty());
            }
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    Ok(found)
}

fn run() -> Result<(), String> {
    let given = arguments(std::env::args().skip(1))?;
    let output = given.output.ok_or("--output is required")?;
    let requests_output = given
        .requests_output
        .ok_or("--requests-output is required")?;
    let plan = preparation_merge::merge(
        &given.manifests,
        &given.requests,
        &requests_output,
        given.mismatch_requests_output.as_deref(),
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
