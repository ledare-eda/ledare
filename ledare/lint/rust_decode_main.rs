// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that the `rust_decode` aspect runs on a Rust target's crate
//! (rust_decode.bzl; the rule is the crate `rust_decode`'s, rust_decode.rs):
//!
//!     rust_decode --out=<file> --root=<crate root> [--generated=<file.rs>]...
//!         <file.rs> ...
//!
//! The positional files are the target's sources of the source tree, which it
//! reads where the root reaches them outside tests; `--generated` names one
//! that the build writes, which a module may be and which isn't read. It
//! writes `--out`, empty, where nothing is refused; else it prints each place,
//! `<file>:<line>: <form> <why and what replaces it>`, to stderr and exits 1.
//! A command line that it doesn't read, a file that it can't, or a module that
//! none of the files is, exits 2.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::Arg;
use rust_decode::Source;

/// What the command line names.
struct Arguments {
    out: PathBuf,
    root: PathBuf,
    sources: BTreeMap<PathBuf, Source>,
}

fn arguments() -> Result<Arguments, String> {
    let mut parser = lexopt::Parser::from_env();
    let mut out = None;
    let mut root = None;
    let mut sources = BTreeMap::new();
    let value = |parser: &mut lexopt::Parser| -> Result<PathBuf, String> {
        parser.value().map(PathBuf::from).map_err(|e| e.to_string())
    };
    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
        match arg {
            Arg::Long("out") => out = Some(value(&mut parser)?),
            Arg::Long("root") => root = Some(value(&mut parser)?),
            Arg::Long("generated") => {
                sources.insert(value(&mut parser)?, Source::Generated);
            }
            Arg::Value(source) => {
                sources.insert(PathBuf::from(source), Source::Read);
            }
            other => return Err(other.unexpected().to_string()),
        }
    }
    let out = out.ok_or("--out is required")?;
    let root = root.ok_or("--root is required")?;
    sources.entry(root.clone()).or_insert(Source::Read);
    Ok(Arguments { out, root, sources })
}

fn main() -> ExitCode {
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!(
                "usage: rust_decode --out=<file> --root=<file.rs> [--generated=<file.rs>]... \
                 <file.rs> ...\nrust_decode: error: {error}"
            );
            return ExitCode::from(2);
        }
    };
    let read_file = |path: &std::path::Path| {
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let refused = match rust_decode::crate_refusals(&arguments.root, &arguments.sources, read_file)
    {
        Ok(refused) => refused,
        Err(error) => {
            eprintln!("rust_decode: error: {error}");
            return ExitCode::from(2);
        }
    };
    if !refused.is_empty() {
        for (path, refusal) in &refused {
            eprintln!("{}:{refusal}", path.display());
        }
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
