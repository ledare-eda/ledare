// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program that writes a check's readings with each period that names
//! its plot's rows held whole (`signoff_readings::resolved`), as the
//! readings action would have written the file before periods named their
//! rows, for the Python that reads a file's readings: the fixtures'
//! recordings, their recorder and the tests that read their pools'
//! readings (ledare/signoff/fixture_pools.bzl), and the framework's
//! baselines (framework_tests/private/python_baselines.py):
//!
//!     resolved_readings --readings=<path> --resolved=<path> [--hot-carriers]
//!         [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!         [--channel-results=<path> ...]
//!
//! the results directories each in the order that the readings action was
//! given them, as the readings name a directory by its place among them;
//! `--hot-carriers` of the hot carrier check's file. What it fails with it
//! writes to stderr, and exits 1; a command line that it can't read, its
//! usage, and exits 2.

use std::path::PathBuf;
use std::process::ExitCode;

use signoff_readings::{Plots, resolved};

/// The program's usage.
const USAGE: &str = "usage: resolved_readings --readings=<path> --resolved=<path> \
                     [--hot-carriers] [--simulation-results=<path> ...] \
                     [--simulation-mismatch-results=<path> ...] [--channel-results=<path> ...]";

/// What the command line gives: the readings, where they go held whole,
/// whether they are the hot carrier check's, and the results directories.
#[derive(Default)]
struct Given {
    readings: Option<PathBuf>,
    resolved: Option<PathBuf>,
    hot_carriers: bool,
    results: Vec<PathBuf>,
    mismatch: Vec<PathBuf>,
    channels: Vec<PathBuf>,
}

/// The command line `argv`, the program's arguments after its name; why
/// not, in words.
fn parsed(argv: &[String]) -> Result<Given, String> {
    let mut given = Given::default();
    for argument in argv {
        if argument == "--hot-carriers" {
            given.hot_carriers = true;
            continue;
        }
        let Some((flag, value)) = argument.split_once('=') else {
            return Err(format!("{argument:?} isn't --<flag>=<value>"));
        };
        let path = PathBuf::from(value);
        match flag {
            "--readings" if given.readings.is_none() => given.readings = Some(path),
            "--resolved" if given.resolved.is_none() => given.resolved = Some(path),
            "--simulation-results" => given.results.push(path),
            "--simulation-mismatch-results" => given.mismatch.push(path),
            "--channel-results" => given.channels.push(path),
            _ => return Err(format!("{flag} isn't the program's, or is given twice")),
        }
    }
    if given.readings.is_none() || given.resolved.is_none() {
        return Err("--readings and --resolved are required".to_string());
    }
    Ok(given)
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let given = match parsed(&argv) {
        Ok(given) => given,
        Err(why) => {
            eprintln!("{USAGE}\nresolved_readings: error: {why}");
            return ExitCode::from(2);
        }
    };
    let (Some(readings), Some(path)) = (&given.readings, &given.resolved) else {
        unreachable!("required");
    };
    // SAFETY: the results directories that the action gives are its inputs,
    // which no build modifies or truncates while it runs, and what is read
    // of them is gone before it returns.
    let plots = unsafe {
        Plots::new(
            given.results.clone(),
            given.mismatch.clone(),
            given.channels.clone(),
        )
    };
    let found = std::fs::read(readings)
        .map_err(|error| format!("{}: {error}", readings.display()))
        .and_then(|bytes| {
            resolved(&bytes, given.hot_carriers, &plots).map_err(|raised| raised.to_string())
        })
        .and_then(|bytes| {
            std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
        });
    match found {
        Ok(()) => ExitCode::SUCCESS,
        Err(words) => {
            eprintln!("{words}");
            ExitCode::FAILURE
        }
    }
}
