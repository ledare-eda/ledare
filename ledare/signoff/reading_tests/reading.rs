//! The tests of a block's layout's checks, reading.py's program in Rust
//! (proposals/layout_in_rust.md, step 16i-11): each reads the report that
//! its check's action wrote and judges it by what the block lists, in a
//! program that no action's program contains, so that an edit of how a
//! test judges reruns tests alone (decisions/verification.md, "No action's
//! program contains a test's judging code"). The tests whose verdicts read
//! the PDK's sign-off answers run answers_reading.py instead, whose code
//! this program doesn't carry.
//!
//! ```text
//! reading lvs --report=<rlocation> --netgen_report=<rlocation>
//! reading symmetry --report=<rlocation> [--listed=<check>|<rlocation> ...]
//! reading matching --report=<rlocation> [--listed=matching|<rlocation>]
//!     [--declined-estimate=...] [--estimate-override=...]
//!     [--estimate-figure=...]
//! reading electromigration --report=<rlocation> --block=<label>
//!     [--listed=electromigration|<rlocation>]
//!     [--listed-child=<target>|electromigration|<rlocation> ...]
//!     [--declined-estimate=<estimate>|<why> ...]
//!     [--estimate-override=<pdk>|<estimate>|<why> ...]
//!     [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
//! reading voltages --report=<rlocation> --block=<label>
//!     [--listed=voltages|<rlocation>]
//!     [--transient-figure=<pdk>|<class>|<peak>|<duty>|<why> ...]
//!     [--declined-estimate=...] [--estimate-override=...]
//!     [--estimate-figure=...]
//! reading resistor_currents|preferred_resistor_currents|high_voltage_wells
//!     --report=<rlocation> --block=<label> [--listed=<check>|<rlocation>]
//! reading poly_currents|narrow_poly|hot_carriers|diode_bias
//!     --report=<rlocation> --block=<label> [--listed=<check>|<rlocation>]
//!     [--declined-estimate=...] [--estimate-override=...]
//!     [--estimate-figure=...]
//! ```
//!
//! Its command line is reading.py's, all twelve of its commands, as
//! argparse reads it (`command`), and an argument `@<rlocation>` a file of
//! arguments, one a line, by its path in the runfiles, as
//! ledare/arguments.py's `parse` reads it. Each command judges its report
//! (`checks`): `lvs`, `electromigration`, `poly_currents`, `narrow_poly` and
//! `hot_carriers` (step 16i-11a), `symmetry` and `matching` (16i-11b), and
//! `voltages`, `resistor_currents`, `preferred_resistor_currents`,
//! `high_voltage_wells` and `diode_bias` (16i-11c), so that no block's layout check
//! test runs reading.py, which 16i-15 deletes once the sweep's count of the
//! symmetry report and known_failure_test's reports_test.py move off it
//! (16i-15b and 16i-15d). Python's limit of
//! the digits that `int` reads, by which the symmetry and matching checks
//! read their groups' names, is `PYTHONINTMAXSTRDIGITS`'s, as CPython reads
//! it (`tests_program::int_max_str_digits`). Each prints what its report says, writes it as textproto
//! to Bazel's undeclared outputs, with netgen's LVS report, and exits 1 if
//! the layout doesn't pass. What the Python raised, it raises in the class
//! and the words of the last line of Python's traceback, `<class>:
//! <words>`, exiting 1, after what the Python printed before it; what
//! argparse refused, it refuses in argparse's words, exiting 2; its stdout
//! as CPython's. What every tests' program shares, its command line, its
//! files and its stdout, is the crate `tests_program`'s (program.rs), which
//! holds no check, so that an edit of a check of this program's changes
//! no other program's bytes.
//!
//! Where it departs from reading.py, it refuses: the help of `-h`; an
//! argument, or a file of arguments, that isn't UTF-8; a file of
//! arguments' line that names another (`@`), which the rule's file never
//! holds; and a stdout that Python's wouldn't encode as UTF-8. A
//! `PYTHONUTF8` or a `PYTHONINTMAXSTRDIGITS` that CPython refuses to start of,
//! it refuses as CPython does, exiting 1 in its words
//! (`tests_program::startup_of`). Its usage names it `reading`, where Python
//! named its module's file, `reading.py`.

use std::io::Write;

pub mod arguments;
pub mod checks;
pub mod counts;

use tests_program::{Ended, command, command_line, ended, files, raised};

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;

/// The program's name in its usage and its refusals.
pub const PROG: &str = "reading";

/// The program on its arguments, `argv` without its name, as reading.py's
/// `main` runs: its files of arguments read, its command line parsed, and
/// its command's test run.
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
pub fn run_into(argv: &[std::ffi::OsString], out: &mut dyn Write) -> (i32, Vec<u8>) {
    // A sweep's counts, a mode of its own, of its own parser (`counts`).
    // What a block's arguments say of what it takes and lists, a mode of its
    // own too (`arguments`).
    if argv
        .first()
        .is_some_and(|first| first == arguments::COMMAND)
    {
        let none = |_: &str| String::new();
        let args = match command_line(
            PROG,
            arguments::ARGUMENTS,
            &[arguments::COMMAND],
            &none,
            argv,
        ) {
            Ok(args) => args,
            Err(ended) => return (ended.status, ended.stderr),
        };
        if let Some(words) = arguments::alone(&args) {
            return (
                2,
                format!("{PROG} {}: error: {words}\n", arguments::COMMAND).into_bytes(),
            );
        }
        let ended = ended(arguments::arguments(&args, out), Vec::new());
        return (ended.status, ended.stderr);
    }
    if argv.first().is_some_and(|first| first == counts::COMMAND) {
        let none = |_: &str| String::new();
        let args = match command_line(PROG, counts::COUNTS, &[counts::COMMAND], &none, argv) {
            Ok(args) => args,
            Err(ended) => return (ended.status, ended.stderr),
        };
        let ended = ended(counts::counts(&args, out), Vec::new());
        return (ended.status, ended.stderr);
    }
    // Every command of reading.py's, each judged (`checks`).
    let none = |_: &str| String::new();
    let args = match command_line(PROG, command::READING, &command::COMMANDS, &none, argv) {
        Ok(args) => args,
        Err(ended) => return (ended.status, ended.stderr),
    };
    let outputs = match files::undeclared_outputs() {
        Ok(outputs) => outputs,
        Err(error) => return (1, raised(&error, Vec::new()).stderr),
    };
    let judged = match args.command.as_str() {
        "lvs" => checks::lvs(&args, &outputs, out),
        "symmetry" => checks::symmetry(&args, &outputs, out),
        "matching" => checks::matching(&args, &outputs, out),
        "electromigration" => checks::electromigration(&args, &outputs, out),
        "hot_carriers" => checks::hot_carriers(&args, &outputs, out),
        "voltages" => checks::voltages(&args, &outputs, out),
        "resistor_currents" | "preferred_resistor_currents" => {
            checks::resistor_currents(&args, &outputs, out)
        }
        "high_voltage_wells" => checks::high_voltage_wells(&args, &outputs, out),
        "diode_bias" => checks::diode_bias(&args, &outputs, out),
        _ => checks::poly_currents(&args, &outputs, out),
    };
    let ended = ended(judged, Vec::new());
    (ended.status, ended.stderr)
}

/// The program on the process's arguments, its stdout and its stderr, as
/// CPython ran reading.py: its stdout held as `sys.stdout` holds it
/// (`Stdout`), flushed when it ends, what fails ignored (`flush_io`), then
/// what it raised written to stderr, then flushed again as Python's
/// finalization flushes it, and of a failure there, Python's words, and the
/// status 120. Its exit status.
pub fn main_of(argv: &[std::ffi::OsString]) -> i32 {
    tests_program::main_with(argv, run_into)
}
