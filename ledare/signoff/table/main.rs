// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off table's binary in Rust (proposals/done/signoff_table_in_rust.md),
//! as table.py's `main` runs: one for every table, given the target's file
//! of arguments (`name_signoff_table_arguments`).
//!
//!     signoff_table --target=<label> [--output=<path>] [--data=<path>]
//!         [--only-process=<pdk>...] @<rlocation of the arguments>
//!
//! It prints the table, or writes it to `--output`, and its data, the
//! `SignoffTable`, to `--data`, each a path taken from the directory that
//! `bazel run` started in; it exits 2 where its arguments are refused, as
//! table.py's do, an argument that isn't UTF-8 among them, which table.py
//! took, and 1 where the table can't be made or written, each refusal's
//! words on stderr. Each table's `name_signoff_table` runs it (table.bzl).

use std::path::PathBuf;
use std::process::ExitCode;

use signoff_table::inputs::runfiles;
use signoff_table::table::{Output, run};

fn main() -> ExitCode {
    let working = std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from);
    let find = runfiles();
    match run(
        std::env::args_os().skip(1).collect(),
        &find,
        working.as_deref(),
        Output::Table,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, words)) => {
            eprintln!("{words}");
            ExitCode::from(status)
        }
    }
}
