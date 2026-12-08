// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pool's planning action (simulation.bzl's `LedarePlan`):
//!
//!     preparation_plan <planner> <the planner's arguments> ...
//!
//! Where the previous stage's plan (`--simulation-previous`) has every
//! invocation complete, it writes the plan that the planner would write
//! (`preparation_copy::copied`) and an empty file of simulations, without
//! starting the planner, whose Python and import of the block's
//! code take about a second; otherwise it runs the planner in its place,
//! with its arguments, so that the planner is the process that Bazel
//! started. In the last round (`--simulation-final`), the planner refuses
//! an invocation that isn't complete, which this never copies.
//!
//! It prints why it fails on stderr, and exits with status 1.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use preparation_copy as copy;
use preparation_proto::ledare::spec::Preparation;
use prost::Message;

/// The previous plan, or None where it can't be read, which the planner
/// then reports.
fn previous(path: &Path) -> Option<Preparation> {
    Preparation::decode(std::fs::read(path).ok()?.as_slice()).ok()
}

fn copy_through(round: &copy::Round, plan: &Preparation) -> Result<(), String> {
    // A stage of no simulation: an empty `ledare.sim.StageSimulations`.
    std::fs::write(&round.simulations, [])
        .map_err(|cause| format!("can't write {}: {cause}", round.simulations.display()))?;
    std::fs::write(&round.plan, plan.encode_to_vec())
        .map_err(|cause| format!("can't write {}: {cause}", round.plan.display()))
}

fn main() -> ExitCode {
    let mut given = std::env::args_os().skip(1);
    let Some(planner) = given.next() else {
        eprintln!("usage: preparation_plan <planner> <its arguments> ...");
        return ExitCode::FAILURE;
    };
    let arguments: Vec<OsString> = given.collect();
    let copy = copy::round(&arguments).and_then(|round| {
        let plan = previous(&round.previous).as_ref().and_then(copy::copied)?;
        Some((round, plan))
    });
    if let Some((round, plan)) = copy {
        return match copy_through(&round, &plan) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    // `exec` returns only where it fails.
    let error = Command::new(&planner).args(&arguments).exec();
    eprintln!(
        "can't run the planner {}: {error}",
        Path::new(&planner).display()
    );
    ExitCode::FAILURE
}
