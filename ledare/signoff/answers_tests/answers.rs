// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests of a block's layout's checks whose verdicts read the PDK's
//! sign-off answers, answers_reading.py's program in Rust
//! (proposals/done/layout_in_rust.md, step 16i-12), apart from the other
//! checks' (signoff/reading_tests), whose code it shares and which carries
//! none of this one's, so that a new hazard reruns these tests alone of a
//! layout's checks', and no action's program contains either
//! (decisions/signoff.md, "The tests of a layout's checks whose
//! verdicts read the PDK's sign-off answers have a program of their own,
//! ...").
//!
//! ```text
//! answers_reading drc --report=<rlocation> [--config=<rlocation>] --files=<rlocation>
//!     [--listed=drc|<rlocation> ...] [--listed=<hazard>|<rlocation> ...]
//!     [--listed-guidelines=<rlocation> ...] [--signoff-report=<rlocation>]
//! answers_reading signoff --report=<rlocation> --config=<rlocation>
//!     [--listed=<hazard>|<rlocation> ...] [--estimates=<pdk>|<rlocation> ...]
//! answers_reading counts --check=signoff --report=<path> --out=<path>
//! ```
//!
//! `counts`, a mode of its own, which answers_reading.py has none of, gives
//! a sweep the sign-off report's shortfalls (`counts`), as the tests'
//! program's `counts` gives the other checks'. Its command line takes one of
//! its subcommands followed by exact `--option=value` flags (step 19d-1),
//! with `@<rlocation>` argument files expanded one argument per line before
//! parsing. `drc` judges DRC's report (`drc`) by the DRC tool's judge
//! configuration (`--config`, a `ledare.DrcJudgeConfig`), and `signoff` the
//! sign-off checks' (`signoff`) by the sign-off tool's configuration
//! (`--config`, a `ledare.SignoffToolConfig`), what the target takes of
//! Ledare's estimates
//! applied by the answers' crate. What the Python raised, it raises in the class and
//! the words of the last line of Python's traceback, exiting 1; a refused
//! command line prints single-line usage and exits 2. Its usage
//! names it `answers_reading`, where Python named its module's file.

use tests_program::command::{Option_, Program};
use tests_program::{Ended, command_line, ended, files, raised};

pub mod counts;
pub mod drc;
pub mod signoff;

#[cfg(test)]
#[path = "answers_tests.rs"]
mod tests;

/// The program's name in its usage and its refusals.
pub const PROG: &str = "answers_reading";

/// answers_reading.py's commands, in the order that it adds them.
pub const COMMANDS: [&str; 2] = ["drc", "signoff"];

/// The options of `command`'s parser, in the order that
/// answers_reading.py adds them, `-h` first.
fn options(command: &str) -> Vec<Option_> {
    let mut found = vec![
        Option_::help(),
        Option_::stored("--report", true),
        Option_::stored("--config", command != "drc"),
    ];
    if command == "drc" {
        found.extend([
            Option_::stored("--files", true),
            Option_::appended("--listed"),
            Option_::appended("--listed-guidelines"),
            Option_::stored("--signoff-report", false),
        ]);
    } else {
        found.extend([
            Option_::appended("--listed"),
            Option_::appended("--estimates"),
        ]);
    }
    found
}

/// answers_reading.py's parsers.
pub const ANSWERS: Program = Program {
    commands: &COMMANDS,
    options,
};

/// The program on its arguments, `argv` without its name, as
/// answers_reading.py's `main` runs: its files of arguments read, its
/// command line parsed, and its command's test run.
pub fn run(argv: &[std::ffi::OsString]) -> Ended {
    let mut stdout = Vec::new();
    let (status, stderr) = run_into(argv, &mut stdout);
    Ended {
        status,
        stdout,
        stderr,
    }
}

/// `run`, printing to `out`: its exit status, and what it writes to
/// stderr, which it writes where the Python's traceback would be.
pub fn run_into(argv: &[std::ffi::OsString], out: &mut dyn std::io::Write) -> (i32, Vec<u8>) {
    // A sweep's counts, a mode of its own, of its own parser (`counts`).
    if argv.first().is_some_and(|first| first == counts::COMMAND) {
        let none = |_: &str| String::new();
        let args = match command_line(PROG, counts::COUNTS, &[counts::COMMAND], &none, argv) {
            Ok(args) => args,
            Err(ended) => return (ended.status, ended.stderr),
        };
        let ended = ended(counts::counts(&args, out), Vec::new());
        return (ended.status, ended.stderr);
    }
    // Each command is judged here: no words of one that isn't.
    let unjudged = |_: &str| String::new();
    let args = match command_line(PROG, ANSWERS, &COMMANDS, &unjudged, argv) {
        Ok(args) => args,
        Err(ended) => return (ended.status, ended.stderr),
    };
    let outputs = match files::undeclared_outputs() {
        Ok(outputs) => outputs,
        Err(error) => return (1, raised(&error, Vec::new()).stderr),
    };
    let judged = match args.command.as_str() {
        "drc" => drc::drc(&args, &outputs, out),
        _ => signoff::signoff(&args, &outputs, out),
    };
    let ended = ended(judged, Vec::new());
    (ended.status, ended.stderr)
}
