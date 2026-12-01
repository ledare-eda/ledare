// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The planning round that only copies: where every invocation of the
//! previous stage's plan is complete, a planner plans nothing, and writes
//! the plan that `plan_stage` (signoff/measure/prepared.rs) writes then,
//! which `copied` makes without starting Python or importing the block's
//! code (simulation.bzl's `LedarePlan`, preparation_plan).
//!
//! It skips the planner's check that the previous plan is its catalog's
//! (`Catalog.validate`): Bazel's graph gives a round the plan that the same
//! planner, with the same arguments, planned and merged in the same build.

use std::ffi::OsString;
use std::path::PathBuf;

use preparation_proto::ledare::spec::Preparation;

#[cfg(test)]
#[path = "copy_tests.rs"]
mod tests;

/// The plan that the planner writes after `previous`, the merged plan of
/// the stage before, where every invocation of it is complete, byte for
/// byte as Python's deterministic encoding writes it: its identity, the
/// requests that the stages so far simulated, sorted, each once, its
/// sessions of several and its invocations, sorted by their ids, which
/// the planner copies; None where an invocation isn't complete, whose
/// measurement the planner advances.
pub fn copied(previous: &Preparation) -> Option<Preparation> {
    if !previous
        .invocations
        .iter()
        .all(|invocation| invocation.complete)
    {
        return None;
    }
    let mut invocations = previous.invocations.clone();
    invocations.sort_by(|a, b| a.id.cmp(&b.id));
    let sorted = |digests: &[String]| {
        let mut found = digests.to_vec();
        found.sort();
        found.dedup();
        found
    };
    Some(Preparation {
        identity: previous.identity.clone(),
        invocations,
        seen_requests: sorted(&previous.seen_requests),
        seen_mismatch_requests: sorted(&previous.seen_mismatch_requests),
        combined: previous.combined.clone(),
    })
}

/// Where a planning round's planner reads the previous plan and writes its
/// own and its requests, by its arguments.
#[derive(Debug, PartialEq, Eq)]
pub struct Round {
    pub previous: PathBuf,
    pub plan: PathBuf,
    pub requests: PathBuf,
}

/// The round that the planner's `arguments` plan, as simulation.bzl gives
/// them, each flag with its value after `=`: None for the first round,
/// which no previous plan precedes, and for arguments that give a flag of
/// these twice, or apart from its value, which only the planner reads as
/// it would.
pub fn round(arguments: &[OsString]) -> Option<Round> {
    let mut found: [Option<PathBuf>; 3] = Default::default();
    for argument in arguments {
        let Some(argument) = argument.to_str() else {
            continue;
        };
        let (flag, value) = argument.split_once('=').unwrap_or((argument, ""));
        let at = match flag {
            "--simulation-previous" => 0,
            "--simulation-plan-out" => 1,
            "--simulation-requests-out" => 2,
            _ => continue,
        };
        if value.is_empty() || found[at].replace(PathBuf::from(value)).is_some() {
            return None;
        }
    }
    let [previous, plan, requests] = found;
    Some(Round {
        previous: previous?,
        plan: plan?,
        requests: requests?,
    })
}
