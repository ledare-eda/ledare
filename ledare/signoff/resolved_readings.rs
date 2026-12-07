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
//!         [--simulation-results=<set>=<path> ...]
//!         [--channel-results=<set>=<path> ...] [--model-set=<set> ...]
//!
//! the results directories each by its set, in the order that the readings
//! action was given them (`result_directories` in
//! ledare/spec/simulation.bzl), as the readings name a directory by its
//! place among them (`signoff_readings::set_directories`), each of a set
//! that the simulator declares, `--model-set` in its order
//! (`declared_sets`, `signoff_readings::of_declared`); `--hot-carriers`
//! of the hot carrier check's file. What it fails with it writes to stderr,
//! and exits 1; a command line that it can't read, its usage, and exits 2.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use signoff_readings::{Plots, of_declared, resolved, set_directories};

/// The program's usage.
const USAGE: &str = "usage: resolved_readings --readings=<path> --resolved=<path> \
                     [--hot-carriers] [--simulation-results=<set>=<path> ...] \
                     [--channel-results=<set>=<path> ...] [--model-set=<set> ...]";

/// What the command line gives: the readings, where they go held whole,
/// whether they are the hot carrier check's, and the results directories,
/// each by its set.
#[derive(Debug, Default, PartialEq)]
struct Given {
    readings: Option<PathBuf>,
    resolved: Option<PathBuf>,
    hot_carriers: bool,
    results: Vec<(String, PathBuf)>,
    channels: Vec<(String, PathBuf)>,
}

/// The command line `argv`, the program's arguments after its name; why
/// not, in words.
fn parsed(argv: &[String]) -> Result<Given, String> {
    let mut given = Given::default();
    let (mut results, mut channels): (Vec<OsString>, Vec<OsString>) = (Vec::new(), Vec::new());
    let mut declared: Vec<String> = Vec::new();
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
            "--simulation-results" => results.push(value.into()),
            "--channel-results" => channels.push(value.into()),
            "--model-set" => declared.push(value.to_string()),
            _ => return Err(format!("{flag} isn't the program's, or is given twice")),
        }
    }
    if given.readings.is_none() || given.resolved.is_none() {
        return Err("--readings and --resolved are required".to_string());
    }
    given.results = of_declared(
        "simulation-results",
        set_directories("simulation-results", &results)?,
        &declared,
    )?;
    given.channels = of_declared(
        "channel-results",
        set_directories("channel-results", &channels)?,
        &declared,
    )?;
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
    let plots = unsafe { Plots::new(given.results.clone(), given.channels.clone()) };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_string()).collect()
    }

    /// The results directories as Bazel gives them, each by its set
    /// (`resolved_readings` in ledare/spec/simulation.bzl); a directory
    /// without its set, a set of another form, sets not together and a set
    /// that the simulator doesn't declare refused.
    #[test]
    fn results_are_read_by_their_sets_as_bazel_gives_them() {
        let given = parsed(&argv(&[
            "--readings=r.binpb",
            "--resolved=out.binpb",
            "--simulation-results=ordinary=bazel-out/k8/bin/p/solve/ordinary_results",
            "--simulation-results=ordinary=bazel-out/k8/bin/q/solve/ordinary_results",
            "--simulation-results=mismatch=bazel-out/k8/bin/p/solve/mismatch_results",
            "--channel-results=ordinary=c0",
            "--model-set=ordinary",
            "--model-set=mismatch",
        ]))
        .expect("Bazel's arguments");
        assert_eq!(
            given.results,
            vec![
                (
                    "ordinary".to_string(),
                    PathBuf::from("bazel-out/k8/bin/p/solve/ordinary_results")
                ),
                (
                    "ordinary".to_string(),
                    PathBuf::from("bazel-out/k8/bin/q/solve/ordinary_results")
                ),
                (
                    "mismatch".to_string(),
                    PathBuf::from("bazel-out/k8/bin/p/solve/mismatch_results")
                ),
            ]
        );
        assert_eq!(
            given.channels,
            vec![("ordinary".to_string(), PathBuf::from("c0"))]
        );
        let base = [
            "--readings=r.binpb",
            "--resolved=out.binpb",
            "--model-set=ordinary",
            "--model-set=mismatch",
        ];
        for (results, words) in [
            (
                &["--simulation-results=r0"][..],
                "--simulation-results='r0' isn't <set>=<directory>",
            ),
            (
                &["--simulation-results==r0"][..],
                "--simulation-results='=r0' isn't <set>=<directory>",
            ),
            (
                &["--simulation-results=Ordinary=r0"][..],
                "isn't <set>=<directory>",
            ),
            (
                &["--simulation-results=ordinary="][..],
                "isn't <set>=<directory>",
            ),
            (
                &[
                    "--simulation-results=ordinary=r0",
                    "--simulation-results=mismatch=m0",
                    "--simulation-results=ordinary=r1",
                ][..],
                "the set ordinary's directories aren't together",
            ),
            (
                &["--simulation-results=unknown=u0"][..],
                "--simulation-results: the set unknown isn't one that the simulator declares \
                 (--model-set: ordinary, mismatch)",
            ),
            (
                &[
                    "--channel-results=ordinary=c0",
                    "--channel-results=unknown=u0",
                ][..],
                "--channel-results: the set unknown isn't one that the simulator declares",
            ),
            (
                &["--simulation-mismatch-results=m0"][..],
                "--simulation-mismatch-results isn't the program's",
            ),
        ] {
            let mut words_given = argv(&base);
            words_given.extend(argv(results));
            let refused = parsed(&words_given).expect_err("refused");
            assert!(refused.contains(words), "{refused}");
        }
    }
}
