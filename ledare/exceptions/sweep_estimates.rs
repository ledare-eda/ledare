// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a sweep's variants take of Ledare's estimates (`ledare_sweep`'s
//! `exceptions`, ledare.bzl's `_sweep_estimates`): its block's, which they
//! inherit, each estimate that the sweep's own file declines or overrides in
//! place of the block's, its reason naming the sweep.
//!
//! It reads the block's extraction's files on the sweep's process and the
//! sweep's own extraction's, of each kind of estimate without reasons
//! (`TakenEstimates`, which the simulations read) and of each reader with them
//! (`EstimateReasons`), and writes one of each, as a target's extraction
//! writes them: sorted by the estimate's name, so that their bytes are a
//! function of what they hold. The sweep's file states its declines and
//! overrides alone, which it refuses otherwise, naming the sweep, as a sweep's
//! variant lists no shortfalls of its own.
//!
//! Usage:
//!
//! ```text
//! sweep_estimates --sweep=<label> --exceptions=<the sweep's file>
//!                 [--estimates=<kind>|<block's file>|<sweep's file>|<out>]...
//!                 [--reasons=<reader>|<block's file, or empty>|<sweep's file>|<out>]...
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use buffa::Message;
use exceptions_rust_proto::ledare::{EstimateReasons, TakenEstimates};
use ledare_exceptions::textproto::parse_exceptions;

/// What the variants take of one kind of estimate: the block's, but for each
/// estimate that the sweep declines or overrides, the sweep's.
fn taken(block: &TakenEstimates, swept: &TakenEstimates) -> TakenEstimates {
    let own: BTreeSet<&str> = swept
        .declined
        .iter()
        .map(String::as_str)
        .chain(swept.overridden.iter().map(|found| found.estimate.as_str()))
        .collect();
    let declined: BTreeSet<String> = block
        .declined
        .iter()
        .filter(|name| !own.contains(name.as_str()))
        .chain(swept.declined.iter())
        .cloned()
        .collect();
    let mut overridden: Vec<_> = block
        .overridden
        .iter()
        .filter(|found| !own.contains(found.estimate.as_str()))
        .chain(swept.overridden.iter())
        .cloned()
        .collect();
    overridden.sort_by(|a, b| a.estimate.cmp(&b.estimate));
    TakenEstimates {
        declined: declined.into_iter().collect(),
        overridden,
        ..Default::default()
    }
}

/// What the variants take of the estimates that one reader reads, with why:
/// the block's, but for each estimate that the sweep declines or overrides,
/// the sweep's, whose reason names the sweep.
fn reasons(block: &EstimateReasons, swept: &EstimateReasons, sweep: &str) -> EstimateReasons {
    let own: BTreeSet<&str> = swept
        .declined
        .iter()
        .map(|found| found.estimate.as_str())
        .chain(swept.overridden.iter().map(|found| found.estimate.as_str()))
        .collect();
    let named = |why: &str| format!("the sweep {sweep}: {why}");
    let mut declined: Vec<_> = block
        .declined
        .iter()
        .filter(|found| !own.contains(found.estimate.as_str()))
        .cloned()
        .chain(swept.declined.iter().map(|found| {
            let mut found = found.clone();
            found.why = named(&found.why);
            found
        }))
        .collect();
    let mut overridden: Vec<_> = block
        .overridden
        .iter()
        .filter(|found| !own.contains(found.estimate.as_str()))
        .cloned()
        .chain(swept.overridden.iter().map(|found| {
            let mut found = found.clone();
            found.why = named(&found.why);
            found
        }))
        .collect();
    declined.sort_by(|a, b| a.estimate.cmp(&b.estimate));
    overridden.sort_by(|a, b| a.estimate.cmp(&b.estimate));
    EstimateReasons {
        declined,
        overridden,
        ..Default::default()
    }
}

/// Why the sweep's exceptions file can't be a sweep's, or None: an entry other
/// than an estimate's decline or override, which no sweep's variant takes, as
/// it lists no shortfalls of its own. Its syntax the sweep's extraction, which
/// reads it first, has checked.
fn file_problem(path: &Path, text: &str, sweep: &str) -> Option<String> {
    let parsed = match parse_exceptions(text) {
        Ok(parsed) => parsed,
        Err(error) => return Some(format!("{}:{error}", path.display())),
    };
    let others: Vec<&str> = [
        ("guideline_decline", parsed.guideline_declines.is_empty()),
        ("known_violation", parsed.known_violations.is_empty()),
        ("transient_figure", parsed.transient_figures.is_empty()),
        ("unchecked", parsed.unchecked.is_empty()),
    ]
    .into_iter()
    .filter(|(_, empty)| !empty)
    .map(|(name, _)| name)
    .collect();
    if others.is_empty() {
        return None;
    }
    Some(format!(
        "{sweep}: its exceptions file, {}, has {}, but a sweep's states what its \
         variants take of Ledare's estimates alone, `estimate_decline` and \
         `estimate_override`: a sweep's variant lists no shortfalls of its own",
        path.display(),
        others.join(", ")
    ))
}

/// The message of the file at `path`, or of none where `path` is empty.
fn read<M: Message + Default>(path: &str) -> Result<M, String> {
    if path.is_empty() {
        return Ok(M::default());
    }
    let bytes = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    M::decode_from_slice(&bytes).map_err(|error| format!("{path}: {error}"))
}

/// The four parts of a `--estimates` or `--reasons` value.
fn parts(flag: &str, value: &str) -> Result<[String; 4], String> {
    let found: Vec<&str> = value.split('|').collect();
    match found.as_slice() {
        [name, block, swept, out] if !name.is_empty() && !swept.is_empty() && !out.is_empty() => {
            Ok([
                (*name).to_owned(),
                (*block).to_owned(),
                (*swept).to_owned(),
                (*out).to_owned(),
            ])
        }
        _ => Err(format!(
            "invalid {flag} {value:?}: expected <name>|<block's file>|<sweep's file>|<out>"
        )),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let mut sweep = None;
    let mut exceptions = None;
    let mut estimates = Vec::new();
    let mut reason_files = Vec::new();
    for arg in args {
        let (flag, value) = arg
            .split_once('=')
            .ok_or_else(|| format!("unknown argument {arg:?}"))?;
        match flag {
            "--sweep" => sweep = Some(value.to_owned()),
            "--exceptions" => exceptions = Some(value.to_owned()),
            "--estimates" => estimates.push(parts(flag, value)?),
            "--reasons" => reason_files.push(parts(flag, value)?),
            _ => return Err(format!("unknown argument {arg:?}")),
        }
    }
    let sweep = sweep.ok_or("--sweep is required")?;
    let exceptions = exceptions.ok_or("--exceptions is required")?;
    let text = fs::read_to_string(&exceptions).map_err(|error| format!("{exceptions}: {error}"))?;
    if let Some(problem) = file_problem(Path::new(&exceptions), &text, &sweep) {
        return Err(problem);
    }
    for [_, block, swept, out] in &estimates {
        let merged = taken(&read(block)?, &read(swept)?);
        fs::write(out, merged.encode_to_vec()).map_err(|error| format!("{out}: {error}"))?;
    }
    for [_, block, swept, out] in &reason_files {
        let merged = reasons(&read(block)?, &read(swept)?, &sweep);
        fs::write(out, merged.encode_to_vec()).map_err(|error| format!("{out}: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "sweep_estimates_tests.rs"]
mod tests;
