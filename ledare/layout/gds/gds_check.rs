// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks GDS files for what the tools that read one would refuse
//! (ledare/layout/gds's `check`), printing each problem with its file's
//! name, and exits non-zero on any.
//!
//! Usage: gds_check <file.gds>...

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    // As the OS gives them, so that a name that isn't UTF-8 is checked too.
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if files.is_empty() {
        eprintln!("usage: gds_check <file.gds>...");
        return ExitCode::from(2);
    }
    let mut valid = true;
    for file in &files {
        let problems = match std::fs::read(file) {
            Ok(bytes) => gds::check_file(&bytes),
            Err(error) => {
                eprintln!("{}: {error}", file.display());
                valid = false;
                continue;
            }
        };
        for problem in &problems {
            println!("{}: {problem}", file.display());
        }
        valid &= problems.is_empty();
    }
    if valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
