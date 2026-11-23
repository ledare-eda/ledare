//! Prints resolved element boxes, pin coordinates and wire bends for geometry
//! fixtures in a `.bench` file (proposals/schematic_geometry.md, Step 7).
//! Works even when wires fail picture checks.
//!
//! ```text
//! bench_places --bench=<file.bench> --circuit=<schematic_circuit.binpb>
//!     [--symbol=<symbol.binpb>] [--fixture=<name>] [--name=<path>]
//! ```

use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use schematic_geometry::symbol_proto::Symbol;
use spec_format::{fixture_places, read_bench};

const REQUIRED_FLAGS: &[&str] = &["--bench", "--circuit"];
const OPTIONAL_FLAGS: &[&str] = &["--symbol", "--fixture", "--name"];

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("bench_places: {error}");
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
            return Err(format!("{flag} is no flag of bench_places"));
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
    let circuit_path = &flags["--circuit"];
    let package = Package::decode_from_slice(&read_bytes(circuit_path)?)
        .map_err(|e| format!("{circuit_path}: {e}"))?;
    let symbol = match flags.get("--symbol") {
        Some(path) => Some(
            Symbol::decode_from_slice(&read_bytes(path)?).map_err(|e| format!("{path}: {e}"))?,
        ),
        None => None,
    };

    let bench = match read_bench(&text) {
        Ok(bench) => bench,
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprint!("{}", diagnostic.render(name, &text));
            }
            return Ok(false);
        }
    };

    let selected: Vec<_> = if let Some(target) = flags.get("--fixture") {
        let Some(fixture) = bench.fixtures.iter().find(|f| &f.name == target) else {
            eprintln!("{name}: bench has no fixture `{target}`");
            return Ok(false);
        };
        vec![fixture]
    } else {
        bench
            .fixtures
            .iter()
            .filter(|f| f.drawing.is_unset())
            .collect()
    };

    if selected.is_empty() {
        eprintln!("{name}: bench has no geometry fixtures");
        return Ok(false);
    }

    let mut out = String::new();
    let mut had_errors = false;
    for (idx, fixture) in selected.iter().enumerate() {
        match fixture_places(fixture, &package, symbol.as_ref()) {
            Ok(report) => {
                if idx > 0 {
                    out.push('\n');
                }
                out.push_str(&report);
            }
            Err(diagnostics) => {
                had_errors = true;
                for diagnostic in diagnostics {
                    eprint!("{}", diagnostic.render(name, &text));
                }
            }
        }
    }
    if had_errors {
        return Ok(false);
    }
    std::io::stdout()
        .write_all(out.as_bytes())
        .map_err(|e| format!("stdout: {e}"))?;
    Ok(true)
}
