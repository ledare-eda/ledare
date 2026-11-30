// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A runner pool's action that answers a type's calls or compiles its plans
//! (ledare/spec/simulation.bzl):
//!
//!     answer <program> (--requests=<path> | --plans=<path>) --responses=<path> [args...]
//!
//! Where the trigger file (`--requests` for a type's program, or `--plans`
//! for the deck compiler, whose `--inputs` holds the first round's
//! `CompileInputs` and is non-empty even on an empty round) is empty, it
//! writes an empty file of responses, without starting the program, whose
//! Python and imports take about a second; otherwise it runs the program in
//! its place, with its arguments, as the planning tool runs a planner
//! (ledare/spec/merge, plan.rs). It depends on nothing but std, so that it
//! rarely changes: it is in every such action's key.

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

/// The trigger file (`--requests` or `--plans`, mutually exclusive) and the
/// `--responses` output path from `arguments`.
fn paths(arguments: &[OsString]) -> Result<(PathBuf, PathBuf), &'static str> {
    let trigger = match (value(arguments, "requests"), value(arguments, "plans")) {
        (Some(path), None) | (None, Some(path)) => path,
        (Some(_), Some(_)) => return Err("answer: give one of --requests or --plans, not both"),
        (None, None) => return Err("answer: --requests or --plans, and --responses, are required"),
    };
    let Some(responses) = value(arguments, "responses") else {
        return Err("answer: --requests or --plans, and --responses, are required");
    };
    Ok((trigger, responses))
}

/// Whether `trigger` is empty and an empty `responses` file has been written.
fn skip_if_empty(trigger: &PathBuf, responses: &PathBuf) -> Result<bool, String> {
    match std::fs::metadata(trigger) {
        Ok(found) if found.len() == 0 => {
            std::fs::write(responses, b"")
                .map_err(|error| format!("can't write {}: {error}", responses.display()))?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(error) => Err(format!("can't read {}: {error}", trigger.display())),
    }
}

fn main() -> ExitCode {
    let mut given = std::env::args_os().skip(1);
    let Some(program) = given.next() else {
        eprintln!(
            "usage: answer <program> (--requests=<path> | --plans=<path>) --responses=<path>"
        );
        return ExitCode::FAILURE;
    };
    let arguments: Vec<OsString> = given.collect();
    let (trigger, responses) = match paths(&arguments) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    match skip_if_empty(&trigger, &responses) {
        Ok(true) => return ExitCode::SUCCESS,
        Ok(false) => {}
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    }
    // `exec` returns only where it fails.
    let error = Command::new(&program).args(&arguments).exec();
    eprintln!("can't run {}: {error}", PathBuf::from(program).display());
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn picks_requests_or_plans_exclusively() {
        assert_eq!(
            paths(&args(&["--requests=a", "--responses=b"])),
            Ok((PathBuf::from("a"), PathBuf::from("b")))
        );
        assert_eq!(
            paths(&args(&[
                "--inputs=compile_inputs",
                "--plans=p",
                "--responses=r",
                "--read-back=show",
            ])),
            Ok((PathBuf::from("p"), PathBuf::from("r")))
        );
        assert!(paths(&args(&["--requests=a", "--plans=p", "--responses=b"])).is_err());
        assert!(paths(&args(&["--inputs=a", "--responses=b"])).is_err());
        assert!(paths(&args(&["--plans=p"])).is_err());
    }

    #[test]
    fn skips_empty_plans_even_when_inputs_are_nonempty() {
        let dir = std::env::temp_dir().join(format!("answer_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let inputs = dir.join("compile_inputs.binpb");
        let empty_plans = dir.join("empty_plans.binpb");
        let full_plans = dir.join("full_plans.binpb");
        let responses = dir.join("responses.binpb");
        std::fs::write(&inputs, b"nonempty pdk and fixtures").expect("inputs");
        std::fs::write(&empty_plans, b"").expect("empty plans");
        std::fs::write(&full_plans, b"planned").expect("full plans");

        let (trigger, out) = paths(&args(&[
            &format!("--inputs={}", inputs.display()),
            &format!("--plans={}", empty_plans.display()),
            &format!("--responses={}", responses.display()),
        ]))
        .expect("paths");
        assert_eq!(skip_if_empty(&trigger, &out), Ok(true));
        assert_eq!(std::fs::read(&responses).expect("written"), b"");

        let (trigger, out) = paths(&args(&[
            &format!("--inputs={}", inputs.display()),
            &format!("--plans={}", full_plans.display()),
            &format!("--responses={}", responses.display()),
        ]))
        .expect("paths");
        assert_eq!(skip_if_empty(&trigger, &out), Ok(false));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
