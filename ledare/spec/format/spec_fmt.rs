// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Formats a bench, a spec or a look file: reads it from stdin and writes
//! its canonical text to stdout, or its diagnostics to stderr and exits 1.
//! It reads the text's shape alone ([`spec_format::format`]), as it knows no
//! block's schema; `--name`'s suffix says which kind of file it is.
//!
//! `spec_fmt --name=PATH < in > out`: `PATH`, which ends in `.bench`,
//! `.spec` or `.look`, names the text in the diagnostics.

use std::io::{Read, Write};
use std::process::ExitCode;

use spec_format::File;

const USAGE: &str = "usage: spec_fmt --name=PATH.bench|PATH.spec|PATH.look < in > out";

fn main() -> ExitCode {
    let mut name = None;
    for arg in std::env::args().skip(1) {
        match arg.strip_prefix("--name=") {
            Some(path) => name = Some(path.to_string()),
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(name) = name else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let file = if name.ends_with(".bench") {
        File::Bench
    } else if name.ends_with(".spec") {
        File::Spec
    } else if name.ends_with(".look") {
        File::Look
    } else {
        eprintln!("{name}: neither a bench (.bench), a spec (.spec) nor a look (.look); {USAGE}");
        return ExitCode::from(2);
    };
    let mut text = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("{name}: {error}");
        return ExitCode::from(2);
    }
    match spec_format::format(&text, file) {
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
