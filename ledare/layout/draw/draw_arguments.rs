//! The drawing program's command line, as stick_layout (draw_reference.py)
//! reads its `draw` step's (proposals/layout_in_rust.md, step 6): the same
//! flags, so that draw_test runs it and the Python's step
//! (draw_reference.py) on one command line, and the same refusals, in their
//! order and their words.
//!
//! `parse` reads the words as Python 3.12's `argparse` read them for
//! `stick_layout`'s parser (stick/stick_arguments.rs), the program's own
//! flags among them, given whole; then refuses a step other than `draw`,
//! which the Python ran; then makes `run`'s refusals before any file is
//! read.
//!
//! The program's own flags of the lowering's limits (`LIMITS`), which a
//! tool or a test gives and no build does, are refused before any file is
//! read where a value isn't one that the lowering takes or a flag is given
//! twice (`limits`).
//!
//! What it refuses later, a flag that a step requires once it knows which
//! files it writes, the program asks in its order (`Arguments::required`).
//! A flag of `stick_layout`'s other steps is taken and not read, as `draw`
//! didn't read it.

use python_text::{printed, repr};
use std::os::unix::ffi::OsStrExt;
pub use stick_arguments::{Arguments, Refused, USAGE};

#[cfg(test)]
#[path = "draw_arguments_tests.rs"]
mod tests;

/// The program's own flags, which no `stick_layout` step takes: where it
/// writes what it read, the drawing's state once its rows are placed, once
/// what its lowering drew is applied, and once `finish`'s checks ran, for
/// the tests that hold them to the Python's; and where it writes its
/// failure, each part apart, for a caller in a tool's process
/// (draw_failure.proto), and the request that placed its rows again, last,
/// which such a caller places again to hold the rows that it drew on to
/// it; and the lowering's limits (`LIMITS`). Each given
/// whole alone: no abbreviation matches it, as none matched it in the
/// Python's parser.
const OWN: [&str; 10] = [
    "--read",
    "--placed",
    "--lowered",
    "--checked",
    "--failure",
    "--placed-again",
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

/// The command line `argv`, the program's name left out, read as
/// `stick_layout`'s parser and its `run` read a `draw` step's, before any
/// file is read.
pub fn parse(argv: &[std::ffi::OsString]) -> Result<Arguments, Refused> {
    let found = stick_arguments::parse(argv, &OWN)?;
    if found.step() != b"draw" {
        return Err(Refused::Step(format!(
            "draw: the program draws a layout, stick_layout's `draw` step, not `{}`",
            printed(found.step())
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
    if !found.callees().is_empty() && found.get("--part").is_none() {
        return Err(Refused::Exit(
            "stick_layout draw: --callee without --part: a callee is given to the subcell that \
             calls it"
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
    limits(argv, &found)?;
    Ok(found)
}

/// Refuses a flag of the lowering's limits (`LIMITS`) that `argv` gives
/// twice, before the words after `--`, which the parser takes for none, or
/// whose value in `found` the lowering's program wouldn't take (lower.rs):
/// a work limit or a budget a positive, finite double, a conflict limit a
/// whole number from 1 to 2^63 - 1 and the workers one from 1 to 2^31 - 1,
/// in the program's own words, before any file is read.
fn limits(argv: &[std::ffi::OsString], found: &Arguments) -> Result<(), Refused> {
    let given = argv.iter().take_while(|word| *word != "--");
    for flag in LIMITS {
        let named = format!("{flag}=");
        let times = given
            .clone()
            .filter(|word| *word == flag || word.as_bytes().starts_with(named.as_bytes()))
            .count();
        if times > 1 {
            return Err(Refused::Exit(format!(
                "draw: {flag} is given {times} times: each of the lowering's limits is given once"
            )));
        }
        let Some(value) = found.get(flag) else {
            continue;
        };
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
                "draw: {flag}={}: the lowering takes {kind}",
                repr(value.as_bytes())
            )));
        }
    }
    Ok(())
}

/// Refuses the block's own files of a subcell's drawing (`--part`), which
/// writes its cells and its Drawing alone, in `_written_alone`'s words.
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
