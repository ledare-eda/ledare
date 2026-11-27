//! The sign-off table's binary in Rust (proposals/signoff_table_in_rust.md),
//! as table.py's `main` runs: one for every table, given the target's file
//! of arguments, the Rust table's own (`name_signoff_table_rust_arguments`).
//!
//!     signoff_table --target=<label> [--output=<path>] [--data=<path>]
//!         @<rlocation of the arguments>
//!
//! It prints the table, or writes it to `--output`, and its data, the
//! `SignoffTable`, to `--data`, each a path taken from the directory that
//! `bazel run` started in; it exits 2 where its arguments are refused, as
//! table.py's do, an argument that isn't UTF-8 among them, which table.py
//! took, and 1 where the table can't be made or written, each refusal's
//! words on stderr. Until the port's last MR it renders the families ported
//! so far, which the parity test of each table holds to table.py's.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use signoff_table::arguments::read_command;
use signoff_table::inputs::{Find, runfiles};
use signoff_table::render::render;
use signoff_table::table::{compose, write};

/// The table of `argv`'s block, printed or written, and its data where the
/// arguments ask for it; a refusal's exit status and words.
fn run(argv: Vec<OsString>, find: &Find<'_>, working: Option<&Path>) -> Result<(), (u8, String)> {
    let mut arguments = Vec::new();
    for arg in argv {
        let text = arg.into_string().map_err(|arg| {
            let words = python_os::fs_words(arg.as_bytes());
            (2, format!("{words}: an argument that isn't UTF-8"))
        })?;
        arguments.push(text);
    }
    let (options, block) = read_command(&arguments, find).map_err(|words| (2, words))?;
    let made = || -> Result<(), String> {
        let composed = compose(&block, &options.target, find)?;
        write(
            render(&composed.table)?.as_bytes(),
            &options.output,
            working,
        )?;
        if !options.data.is_empty() {
            write(&composed.table.encode_to_vec(), &options.data, working)?;
        }
        Ok(())
    };
    made().map_err(|words| (1, words))
}

fn main() -> ExitCode {
    let working = std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from);
    let find = runfiles();
    match run(
        std::env::args_os().skip(1).collect(),
        &find,
        working.as_deref(),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, words)) => {
            eprintln!("{words}");
            ExitCode::from(status)
        }
    }
}
