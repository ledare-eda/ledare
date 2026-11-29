// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shifts page coordinates `>= from` on `--axis=x|y` by `--by=<int>` in a
//! geometry `.schi` file and writes the canonically formatted result to stdout
//! (proposals/done/schematic_geometry.md, "Finding a place").
//!
//! ```text
//! schi_shift --axis=x|y --from=<int> --by=<int> [--file=<path>] [--name=<path>]
//! ```
//!
//! Reads from `--file` if given, otherwise from stdin. Exits 0 on success, 1
//! with diagnostics on stderr when the file does not read or a shift yields a
//! negative or overflowing coordinate, and 2 on CLI or I/O errors.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::ExitCode;

use schematic_format::{Axis, shift};

const REQUIRED_FLAGS: &[&str] = &["--axis", "--from", "--by"];
const OPTIONAL_FLAGS: &[&str] = &["--file", "--name"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("schi_shift: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut flags: BTreeMap<&'static str, String> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        let known = REQUIRED_FLAGS
            .iter()
            .chain(OPTIONAL_FLAGS.iter())
            .find(|known| **known == flag);
        let Some(known) = known else {
            return Err(format!("{flag} is no flag of schi_shift"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = REQUIRED_FLAGS
        .iter()
        .find(|flag| !flags.contains_key(**flag))
    {
        return Err(format!("{missing} is required"));
    }

    let axis = match flags["--axis"].as_str() {
        "x" => Axis::X,
        "y" => Axis::Y,
        other => return Err(format!("--axis={other}: expected `x` or `y`")),
    };
    let from: i32 = flags["--from"]
        .parse()
        .map_err(|_| format!("--from={}: expected a 32-bit integer", flags["--from"]))?;
    let by: i32 = flags["--by"]
        .parse()
        .map_err(|_| format!("--by={}: expected a 32-bit integer", flags["--by"]))?;

    let (text, default_name) = match flags.get("--file") {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            (text, path.clone())
        }
        None => {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| format!("<stdin>: {e}"))?;
            (text, "<stdin>".to_string())
        }
    };
    let name = flags.get("--name").cloned().unwrap_or(default_name);

    match shift(&text, axis, from, by) {
        Ok(shifted) => {
            std::io::stdout()
                .write_all(shifted.as_bytes())
                .map_err(|e| format!("stdout: {e}"))?;
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(&name, &text));
            }
            Ok(false)
        }
    }
}
