// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A runner pool's action that answers a type's calls
//! (ledare/spec/simulation.bzl):
//!
//!     answer <program> --requests=<path> --responses=<path>
//!
//! Where the requests' file is empty, which the runner writes for a type
//! that has no calls in a round, a later round's after every search is
//! done, it writes an empty file of responses, as a type's program answers
//! none, without starting the program, whose Python and imports take about
//! a second; otherwise it runs the program in its place, with its
//! arguments, as the planning tool runs a planner (ledare/spec/merge,
//! plan.rs). It depends on nothing but std, so that it rarely changes: it
//! is in every such action's key.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// The value of `--<flag>=` among `arguments`.
fn value(arguments: &[OsString], flag: &str) -> Option<PathBuf> {
    let prefix = format!("--{flag}=");
    arguments
        .iter()
        .find_map(|argument| argument.to_str()?.strip_prefix(&prefix).map(PathBuf::from))
}

fn main() -> ExitCode {
    let mut given = std::env::args_os().skip(1);
    let Some(program) = given.next() else {
        eprintln!("usage: answer <program> --requests=<path> --responses=<path>");
        return ExitCode::FAILURE;
    };
    let arguments: Vec<OsString> = given.collect();
    let (Some(requests), Some(responses)) = (
        value(&arguments, "requests"),
        value(&arguments, "responses"),
    ) else {
        eprintln!("answer: --requests and --responses are required");
        return ExitCode::FAILURE;
    };
    match std::fs::metadata(&requests) {
        Ok(found) if found.len() == 0 => {
            return match std::fs::write(&responses, b"") {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("can't write {}: {error}", responses.display());
                    ExitCode::FAILURE
                }
            };
        }
        Ok(_) => {}
        Err(error) => {
            eprintln!("can't read {}: {error}", requests.display());
            return ExitCode::FAILURE;
        }
    }
    // `exec` returns only where it fails.
    let error = Command::new(&program).args(&arguments).exec();
    eprintln!("can't run {}: {error}", PathBuf::from(program).display());
    ExitCode::FAILURE
}
