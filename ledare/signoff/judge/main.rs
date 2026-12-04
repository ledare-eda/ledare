// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Binary entrypoint for the sign-off judge (`ledare/signoff/judge`).

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(tests_program::main_with(&argv, signoff_judge::run_into));
}
