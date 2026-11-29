// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `stick_steps`, a stick diagram's declarations and expansion steps on
//! stick_layout's command line (stick_steps.rs).

use std::ffi::OsString;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    ExitCode::from(stick_steps::run(
        &argv,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    ))
}
