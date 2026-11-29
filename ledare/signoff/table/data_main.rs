// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off view's data binary in Rust (ledare/signoff/table): runs in the
//! manual build action `name_<pdk>_signoff_data` (`_signoff_data` in
//! ledare/ledare.bzl), reading the same arguments as `signoff_table` and
//! writing the binary `SignoffTable` protobuf alone to `--data`, never
//! rendering or printing markdown.
//!
//!     signoff_data --target=<label> --data=<path> [--only-process=<pdk>...]
//!         @<path to the arguments>
//!
//! File paths may be execroot paths (as the build action writes them) or
//! runfiles rlocations (`inputs::runfiles_or_path`). Exits 2 on argument
//! refusals and 1 where the table can't be composed or written.

use std::path::PathBuf;
use std::process::ExitCode;

use signoff_table::inputs::runfiles_or_path;
use signoff_table::table::{Output, run};

fn main() -> ExitCode {
    let working = std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from);
    let find = runfiles_or_path();
    match run(
        std::env::args_os().skip(1).collect(),
        &find,
        working.as_deref(),
        Output::Data,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, words)) => {
            eprintln!("{words}");
            ExitCode::from(status)
        }
    }
}
