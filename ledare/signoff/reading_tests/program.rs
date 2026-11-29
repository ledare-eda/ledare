// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests' programs share (proposals/done/layout_in_rust.md, steps 16i-11,
//! 16i-12, 19c-1 and 19d-1), reading.py's and answers_reading.py's in Rust, the
//! crate `tests_program`: a `lexopt`-based `--option=value` command-line parser
//! (`command`), its `@<rlocation>` files of arguments expanded in place before
//! parsing (the crate `argument_files`); the files that a test reads and writes,
//! and its words (`files`); and running the program on Rust's UTF-8 standard
//! streams (`main_with`), ignoring CPython's startup and text-I/O environment
//! variables (decisions/layout_library.md, "The Rust programs behave as Rust
//! programs: ..."). It holds no check, so that an edit of one program's check
//! changes no other program's bytes.

use std::io::Write;
use std::path::PathBuf;

pub mod command;
pub mod files;

use argument_files::expanded;

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;

/// How the program ends: its exit status, with what it writes to stdout and
/// to stderr, the latter once what stdout holds is flushed.
#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

fn refused(refusal: &command::Refused) -> Ended {
    Ended {
        status: 2,
        stdout: Vec::new(),
        stderr: refusal.printed().into_bytes(),
    }
}

pub fn raised(raised: &files::Raised, stdout: Vec<u8>) -> Ended {
    Ended {
        status: 1,
        stdout,
        stderr: format!("{}\n", raised.line()).into_bytes(),
    }
}

/// A tests' program's command line, `argv` without its name, of the
/// program named `prog` and its Python's parsers, `program`, as
/// ledare/arguments.py's `parse` read it: an argument that isn't UTF-8
/// refused; a bare `@` refused, then each file of arguments found, then
/// read, a line that names another refused; then parsed; and refused of a
/// command that the program doesn't judge, of its own words, `unjudged`.
/// How the program ends where it ends before its command's test.
pub fn command_line(
    prog: &str,
    program: command::Program,
    judged: &[&str],
    unjudged: &dyn Fn(&str) -> String,
    argv: &[std::ffi::OsString],
) -> Result<command::Arguments, Ended> {
    let refuse = |words: String| refused(&command::refused(prog, program, words));
    let mut given = Vec::with_capacity(argv.len());
    for argument in argv {
        match argument.to_str() {
            Some(text) => given.push(text.to_string()),
            None => {
                return Err(refuse(format!(
                    "an argument isn't UTF-8: {:?}",
                    argument.to_string_lossy()
                )));
            }
        }
    }
    if given.iter().any(|argument| argument == "@") {
        return Err(refuse(
            "@ names no file of arguments: give its path, @<rlocation>".to_string(),
        ));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for argument in &given {
        if let Some(rlocation) = argument.strip_prefix('@') {
            match report_files::runfile(rlocation) {
                Ok(path) => files.push((rlocation.to_string(), path)),
                Err(error) => return Err(raised(&error.into(), Vec::new())),
            }
        }
    }
    let find = |rlocation: &str| {
        files
            .iter()
            .find(|(named, _)| named == rlocation)
            .map(|(_, path)| path.clone())
    };
    let arguments = expanded(&given, &find).map_err(refuse)?;
    if let Some(nested) = arguments.iter().find(|argument| argument.starts_with('@')) {
        return Err(refuse(format!(
            "{nested}: a file of arguments names no other in this program"
        )));
    }
    let args = command::parse(prog, program, &arguments).map_err(|refusal| refused(&refusal))?;
    if !judged.contains(&args.command.as_str()) {
        return Err(refuse(unjudged(&args.command)));
    }
    Ok(args)
}

/// How a test ends of its verdict: 0 where it passes, else 1, and of what
/// it raised, 1 with its error, after what it printed.
pub fn ended(judged: Result<bool, files::Raised>, stdout: Vec<u8>) -> Ended {
    match judged {
        Ok(passed) => Ended {
            status: if passed { 0 } else { 1 },
            stdout,
            stderr: Vec::new(),
        },
        Err(error) => raised(&error, stdout),
    }
}

/// A tests' program on its arguments, printing to the stdout that it's
/// given: its exit status, and what it writes to stderr (`run_into`).
pub type RunInto = fn(&[std::ffi::OsString], &mut dyn Write) -> (i32, Vec<u8>);

/// A tests' program on the process's arguments, `argv` without its name,
/// that `run_into` runs, writing UTF-8 directly through Rust's standard
/// streams and ignoring CPython's startup and text-I/O environment variables.
/// Flushes stdout before writing stderr so diagnostics follow printed output.
/// Returns the program's exit status.
pub fn main_with(argv: &[std::ffi::OsString], run_into: RunInto) -> i32 {
    let mut stdout = std::io::stdout().lock();
    let (status, stderr) = run_into(argv, &mut stdout);
    let _ = stdout.flush();
    let _ = std::io::stderr().write_all(&stderr);
    status
}
