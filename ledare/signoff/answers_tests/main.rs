// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests' program of the checks whose verdicts read the PDK's
//! sign-off answers (answers.rs): its arguments, its status, and what it
//! writes.

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(tests_program::main_with(&argv, answers_program::run_into));
}
