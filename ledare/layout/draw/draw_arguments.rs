//! The drawing program's command line, as ledare/layout/stick/stick_layout.py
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
//! What it refuses later, a flag that a step requires once it knows which
//! files it writes, the program asks in its order (`Arguments::required`).
//! A flag of `stick_layout`'s other steps is taken and not read, as `draw`
//! didn't read it.

use python_text::printed;
pub use stick_arguments::{Arguments, Refused, USAGE};

#[cfg(test)]
#[path = "draw_arguments_tests.rs"]
mod tests;

/// The program's own flags, which no `stick_layout` step takes: where it
/// writes what it read, the drawing's state once its rows are placed, once
/// what its lowering drew is applied, and once `finish`'s checks ran, for
/// the tests that hold them to the Python's; and where it writes its
/// failure, each part apart, for a caller in a tool's process
/// (draw_failure.proto). Each given whole alone: no abbreviation matches
/// it, as none matched it in the Python's parser.
const OWN: [&str; 5] = ["--read", "--placed", "--lowered", "--checked", "--failure"];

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
    Ok(found)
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
