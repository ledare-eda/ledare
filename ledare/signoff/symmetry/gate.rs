//! The Rust side of the symmetry check's gate (gate.py): `signoff_symmetry`'s
//! answers for one block's readings and circuit, a line each, every string
//! hex and every figure by its bits, for gate.py to hold to mirror.py's.
//!
//!     gate_rust compare <readings> <circuit> [<extracted cell>=<cell> ...]
//!
//! Prints `SYMMETRIC <true|false>` or `SYMMETRIC ERR <class> <words>`; then
//! `COUNT <n>`, `UNMIRRORED <net>...`, a `C <quantity> <mirror> <unit>
//! <value> <mirror value> <limit>` line per comparison and an `M <quantity>
//! <mirror> <unit> <value> <mirror value>` line per mismatch, in their
//! order, or `ERR <class> <words>`.

use std::collections::HashMap;
use std::process::ExitCode;

use buffa::{DecodeOptions, Message};
use circuit_rust_proto::ledare::Package;
use signoff_symmetry::{cards, compare};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;

/// `text`'s bytes in hex, "-" where it is empty, so that a line splits on
/// spaces.
fn hex(text: &str) -> String {
    if text.is_empty() {
        return "-".into();
    }
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

/// A message of `path`'s bytes.
fn decoded<M: Message + Default>(path: &str) -> Result<M, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&bytes)
        .map_err(|error| format!("{path}: {error}"))
}

/// The lines of `compare` and `symmetric` for the readings at `readings`
/// and the circuit at `circuit`, `cells` the PDK's extracted cells.
fn compared(readings: &str, circuit: &str, cells: &[String]) -> Result<Vec<String>, String> {
    let readings: SymmetryReadings = decoded(readings)?;
    let package: Package = decoded(circuit)?;
    let cells: HashMap<String, String> = cells
        .iter()
        .map(|cell| {
            cell.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| format!("{cell} isn't <extracted cell>=<cell>"))
        })
        .collect::<Result<_, _>>()?;
    let netlist = readings.netlist.as_option().cloned().unwrap_or_default();
    let read = cards::cards(&netlist);
    let mut lines = Vec::new();
    lines.push(match compare::symmetric(&package) {
        Ok(symmetric) => format!("SYMMETRIC {symmetric}"),
        Err(e) => format!("SYMMETRIC ERR {} {}", e.class, hex(&e.words)),
    });
    match compare::compare(&read, &package, &cells) {
        Ok(found) => {
            lines.push(format!("COUNT {}", found.compared));
            let unmirrored: Vec<String> = found.unmirrored.iter().map(|n| hex(n)).collect();
            lines.push(format!("UNMIRRORED {}", unmirrored.join(" ")));
            for c in &found.comparisons {
                lines.push(format!(
                    "C {} {} {} {:016x} {:016x} {:016x}",
                    hex(&c.quantity),
                    hex(&c.mirror),
                    c.unit,
                    c.value.to_bits(),
                    c.mirror_value.to_bits(),
                    c.limit.to_bits()
                ));
            }
            for m in &found.mismatches {
                lines.push(format!(
                    "M {} {} {} {:016x} {:016x}",
                    hex(&m.quantity),
                    hex(&m.mirror),
                    m.unit,
                    m.value.to_bits(),
                    m.mirror_value.to_bits()
                ));
            }
        }
        Err(e) => lines.push(format!("ERR {} {}", e.class, hex(&e.words))),
    }
    Ok(lines)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let found = match args.as_slice() {
        [mode, readings, circuit, cells @ ..] if mode == "compare" => {
            compared(readings, circuit, cells)
        }
        _ => {
            eprintln!(
                "usage: gate_rust compare <readings> <circuit> [<extracted cell>=<cell> ...]"
            );
            return ExitCode::from(2);
        }
    };
    match found {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
