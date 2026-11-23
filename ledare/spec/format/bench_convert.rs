//! Converts legacy ASCII `drawing` fixtures in a `.bench` file into a valid
//! geometry `.bench` starting point (proposals/schematic_geometry.md, Step 7).
//!
//! ```text
//! bench_convert --bench=<file.bench>
//!     [--circuit=<schematic_circuit.binpb>]
//!     [--symbol=<symbol.binpb>]
//!     [--ports=<p1,p2,...>]
//!     [--name=<path>]
//! ```
//!
//! Writes the converted canonical `.bench` text to stdout and exits 0; prints
//! bench diagnostics to stderr and exits 1; prints CLI or I/O errors to stderr
//! and exits 2.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use schematic_geometry::symbol_proto::Symbol;
use spec_format::convert_bench;

const REQUIRED_FLAGS: &[&str] = &["--bench"];
const OPTIONAL_FLAGS: &[&str] = &["--circuit", "--symbol", "--ports", "--name"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("bench_convert: {error}");
            ExitCode::from(2)
        }
    }
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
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
            return Err(format!("{flag} is no flag of bench_convert"));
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

    let bench_path = &flags["--bench"];
    let text =
        String::from_utf8(read_bytes(bench_path)?).map_err(|e| format!("{bench_path}: {e}"))?;
    let name = flags
        .get("--name")
        .map(String::as_str)
        .unwrap_or(bench_path.as_str());

    let package = match flags.get("--circuit") {
        Some(path) => {
            let pkg = Package::decode_from_slice(&read_bytes(path)?)
                .map_err(|e| format!("{path}: {e}"))?;
            if pkg.top.is_empty() {
                return Err(format!("{path}: circuit package has an empty `top` module"));
            }
            if !pkg.modules.iter().any(|m| m.name == pkg.top) {
                return Err(format!(
                    "{path}: circuit package has no top module `{}`",
                    pkg.top
                ));
            }
            Some(pkg)
        }
        None => None,
    };
    let symbol = match flags.get("--symbol") {
        Some(path) => Some(
            Symbol::decode_from_slice(&read_bytes(path)?).map_err(|e| format!("{path}: {e}"))?,
        ),
        None => None,
    };
    let ports: Option<Vec<String>> = match flags.get("--ports") {
        Some(raw) => {
            let parsed: Vec<String> = raw
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if parsed.is_empty() {
                return Err("--ports must name at least one port".to_string());
            }
            Some(parsed)
        }
        None => None,
    };

    match convert_bench(&text, ports.as_deref(), package.as_ref(), symbol.as_ref()) {
        Ok(converted) => {
            std::io::stdout()
                .write_all(converted.as_bytes())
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
