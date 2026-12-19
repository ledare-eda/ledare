// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The drawing program's command line, parsed on `stick_arguments` (`lexopt`,
//! `--flag=value` only; proposals/done/layout_in_rust.md, steps 6 and 19c-4).
//!
//! `parse` delegates shared option parsing to `stick_arguments::parse` with
//! this program's own flags (`OWN`), refuses any step other than `draw`,
//! enforces pre-file step combinations (`--part`/`--subcells`, `--callee`,
//! `--script`/`--choices`), and validates every value of the lowering's limit
//! flags (`LIMITS`), rejecting invalid values and duplicates.
//!
//! What it refuses later, a flag that a step requires once it knows which
//! files it writes, the program asks in its order (`Arguments::required`).
//! A flag of `stick_layout`'s other steps is accepted and ignored.

pub use stick_arguments::{Arguments, Refused, USAGE};

#[cfg(test)]
#[path = "draw_arguments_tests.rs"]
mod tests;

/// The program's own flags, which no other `stick_layout` step takes: where it
/// writes what it read, the drawing's state once its rows are placed, once
/// what its lowering drew is applied, and once `finish`'s checks ran; where it
/// writes its failure record (`draw_failure.proto`); the request that placed
/// its rows again, last; and the lowering's limits (`LIMITS`).
const OWN: [&str; 15] = [
    "--read",
    "--placed",
    "--lowered",
    "--checked",
    "--failure",
    "--placed-again",
    "--schematic-bindings",
    "--child-binding",
    "--drawing-bindings",
    "--subcell-bindings",
    "--callee-bindings",
    LIMITS[0],
    LIMITS[1],
    LIMITS[2],
    LIMITS[3],
];

/// The program's own flags of the lowering's limits, as the lowering's
/// program takes them (lower.rs), each as `--name=value`: the
/// deterministic time and the conflicts that one solve may take, the
/// deterministic time that a metric's solves may take in all, and the
/// CP-SAT workers for branching solves. Each request of the lowering is run
/// with those given (draw/lowering.rs), which a tool or a test gives; no
/// build does, which layout.bzl's lines hold, so a build's lowering is at a
/// build's limits (decisions/routing.md, "Budget the metric solve's work in
/// CP-SAT's deterministic time and its conflicts, ...").
pub const LIMITS: [&str; 4] = ["--work-limit", "--conflict-limit", "--budget", "--workers"];

/// Parses `argv` (program name excluded) for the `draw` step, before any file
/// is read.
pub fn parse(argv: &[std::ffi::OsString]) -> Result<Arguments, Refused> {
    let found = stick_arguments::parse(argv, &OWN)?;
    if found.step() != "draw" {
        return Err(Refused::Step(format!(
            "draw: the program draws a layout, stick_layout's `draw` step, not `{}`",
            found.step()
        )));
    }
    // `run`'s refusals, before any file is read.
    if found.get("--part").is_some() && found.get("--subcells").is_some() {
        return Err(Refused::Exit(
            "stick_layout draw: --part and --subcells: a drawing is a subcell's or the block's \
             own layout's, a subcell's callees given a --callee each"
                .to_string(),
        ));
    }
    if found.get("--part").is_some() && found.get("--subcell-bindings").is_some() {
        return Err(Refused::Exit(
            "stick_layout draw: --part and --subcell-bindings: a subcell's callees' drawing \
             bindings are given via --callee-bindings"
                .to_string(),
        ));
    }
    if !found.callees().is_empty() && found.get("--part").is_none() {
        return Err(Refused::Exit(
            "stick_layout draw: --callee without --part: a callee is given to the subcell that \
             calls it"
                .to_string(),
        ));
    }
    if !found.all("--callee-bindings").is_empty() && found.get("--part").is_none() {
        return Err(Refused::Exit(
            "stick_layout draw: --callee-bindings without --part: a callee's drawing bindings are \
             given to the subcell that calls it"
                .to_string(),
        ));
    }
    if found.script() && found.get("--choices").is_some() {
        return Err(Refused::Exit(
            "stick_layout draw: the choices are a stick diagram's, in its names: give no \
             --choices with --script"
                .to_string(),
        ));
    }
    limits(&found)?;
    Ok(found)
}

/// Validates every occurrence of each lowering-limit flag (`LIMITS`) before
/// any file is read, refusing any value the lowering's program wouldn't take
/// (lower.rs) and refusing any limit flag given more than once: a work limit
/// or budget is a positive finite double, a conflict limit is a whole number
/// from 1 to 2^63 - 1, and workers is one from 1 to 2^31 - 1.
fn limits(found: &Arguments) -> Result<(), Refused> {
    for flag in LIMITS {
        let values = found.all(flag);
        for value in values {
            let text = value.to_str();
            let taken = match flag {
                "--work-limit" | "--budget" => text
                    .and_then(|v| v.parse::<f64>().ok())
                    .is_some_and(|v| v > 0.0 && v.is_finite()),
                "--conflict-limit" => text
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_some_and(|v| v > 0),
                _ => text
                    .and_then(|v| v.parse::<i32>().ok())
                    .is_some_and(|v| v > 0),
            };
            if !taken {
                let kind = match flag {
                    "--work-limit" | "--budget" => "a positive, finite double".to_string(),
                    "--conflict-limit" => format!("a whole number from 1 to {}", i64::MAX),
                    _ => format!("a whole number from 1 to {}", i32::MAX),
                };
                return Err(Refused::Exit(format!(
                    "draw: {flag}={:?}: the lowering takes {kind}",
                    value.to_string_lossy()
                )));
            }
        }
        if values.len() > 1 {
            return Err(Refused::Exit(format!(
                "draw: {flag} is given {} times: each of the lowering's limits is given once",
                values.len()
            )));
        }
    }
    Ok(())
}

/// Refuses the block's own files of a subcell's drawing (`--part`), which
/// writes its cells and its Drawing alone.
pub fn written_alone(arguments: &Arguments) -> Result<(), Refused> {
    let written: Vec<String> = ["gds", "drawn-circuit", "circuit"]
        .iter()
        .filter(|file| arguments.get(&format!("--{file}")).is_some())
        .map(|file| format!("--{file}"))
        .collect();
    if written.is_empty() {
        return Ok(());
    }
    Err(Refused::Exit(format!(
        "stick_layout draw: a subcell's drawing writes its cells and its Drawing alone, as its \
         placer's file holds it: give no {} with --part",
        written.join(", ")
    )))
}
