// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shifts page coordinates `>= from` on `--axis=x|y` by `--by=<int>` in
//! fixtures of a `.bench` file and writes the canonically formatted
//! result to stdout (proposals/done/schematic_geometry.md, Step 7).
//!
//! ```text
//! bench_shift --axis=x|y --from=<int> --by=<int>
//!     [--fixture=<name>] [--bench=<path> | --file=<path>] [--name=<path>]
//! ```
//!
//! Reads from `--bench` / `--file` if given, otherwise from stdin. Exits 0 on
//! success, 1 with diagnostics on stderr on parse/shift failures, and 2 on CLI
//! or I/O errors.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::ExitCode;

use spec_format::{Axis, shift_bench};

const REQUIRED_FLAGS: &[&str] = &["--axis", "--from", "--by"];
const OPTIONAL_FLAGS: &[&str] = &["--fixture", "--bench", "--file", "--name"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("bench_shift: {error}");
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
            return Err(format!("{flag} is no flag of bench_shift"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    for required in REQUIRED_FLAGS {
        if !flags.contains_key(*required) {
            return Err(format!("{required} is required"));
        }
    }
    if flags.contains_key("--bench") && flags.contains_key("--file") {
        return Err("pass either --bench or --file, not both".to_string());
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

    let input_path = flags.get("--bench").or_else(|| flags.get("--file"));
    let (text, default_name) = match input_path {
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
    let name = flags
        .get("--name")
        .map(String::as_str)
        .unwrap_or(default_name.as_str());
    let fixture = flags.get("--fixture").map(String::as_str);

    match shift_bench(&text, fixture, axis, from, by) {
        Ok(shifted) => {
            std::io::stdout()
                .write_all(shifted.as_bytes())
                .map_err(|e| format!("stdout: {e}"))?;
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(name, &text));
            }
            Ok(false)
        }
    }
}
