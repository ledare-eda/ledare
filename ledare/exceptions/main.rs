// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI entry point for `exceptions_extract`.

use std::ffi::OsString;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = ledare_exceptions::cli::run_os(&args, &mut std::io::stderr());
    ExitCode::from(code as u8)
}
