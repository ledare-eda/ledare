// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Formats a `.schi` file: reads it from stdin and writes its canonical text
//! to stdout, or its diagnostics to stderr and exits 1. It reads the text's
//! shape alone ([`schematic_format::format`]), as it knows no block's
//! parameters, as `stick_fmt` and `spec_fmt` do.
//!
//! `schi_fmt [--name=PATH] < in.schi > out.schi`: `PATH` names the text in
//! the diagnostics.

use std::io::{Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut name = "<stdin>".to_string();
    for arg in std::env::args().skip(1) {
        match arg.strip_prefix("--name=") {
            Some(path) => name = path.to_string(),
            None => {
                eprintln!("usage: schi_fmt [--name=PATH] < in.schi > out.schi");
                return ExitCode::from(2);
            }
        }
    }
    let mut text = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("{name}: {error}");
        return ExitCode::from(2);
    }
    match schematic_format::format(&text) {
        Ok(formatted) => {
            if std::io::stdout().write_all(formatted.as_bytes()).is_err() {
                return ExitCode::from(2);
            }
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(&name, &text));
            }
            ExitCode::FAILURE
        }
    }
}
