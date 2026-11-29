// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests' program of a layout's checks (reading.rs): its arguments, its
//! status, and what it writes.

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(reading_program::main_of(&argv));
}
