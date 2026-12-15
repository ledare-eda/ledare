// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that the `rust_decode` aspect runs on a Rust target's sources
//! (rust_decode.bzl; the rule is the crate `rust_decode`'s, rust_decode.rs):
//!
//!     rust_decode --out=<file> <file.rs> ...
//!
//! It writes `--out`, empty, where nothing is refused; else it prints each
//! place, `<file>:<line>: <form> <why and what replaces it>`, to stderr and
//! exits 1. A command line that it doesn't read, or a file that it can't,
//! exits 2.

use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::Arg;

/// The output and the sources that the command line names.
struct Arguments {
    out: PathBuf,
    sources: Vec<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let mut parser = lexopt::Parser::from_env();
    let mut out = None;
    let mut sources = Vec::new();
    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
        match arg {
            Arg::Long("out") => {
                out = Some(PathBuf::from(
                    parser.value().map_err(|e: lexopt::Error| e.to_string())?,
                ));
            }
            Arg::Value(source) => sources.push(PathBuf::from(source)),
            other => return Err(other.unexpected().to_string()),
        }
    }
    let out = out.ok_or("--out is required")?;
    Ok(Arguments { out, sources })
}

fn main() -> ExitCode {
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("usage: rust_decode --out=<file> <file.rs> ...\nrust_decode: error: {error}");
            return ExitCode::from(2);
        }
    };
    let mut refused = false;
    for path in &arguments.sources {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("rust_decode: error: {}: {error}", path.display());
                return ExitCode::from(2);
            }
        };
        for refusal in rust_decode::refusals(path, &source) {
            eprintln!("{}:{refusal}", path.display());
            refused = true;
        }
    }
    if refused {
        eprintln!(
            "Ledare's Rust decodes every protobuf input through \
             //ledare:build_decode_rust (decisions/pdks_and_tools.md)."
        );
        return ExitCode::from(1);
    }
    if let Err(error) = std::fs::write(&arguments.out, "") {
        eprintln!("rust_decode: error: {}: {error}", arguments.out.display());
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
