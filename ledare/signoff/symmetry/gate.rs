//! The Rust side of the symmetry check's gate (gate.py): `signoff_symmetry`'s
//! answers for one block's readings and circuit, a line each, every string
//! hex and every figure by its bits, for gate.py to hold to mirror.py's.
//!
//!     gate_rust compare <readings> <circuit> [<extracted cell>=<cell> ...]
//!     gate_rust groups <readings> <circuit> [<extracted cell>=<cell> ...]
//!
//! Prints `SYMMETRIC <true|false>` or `SYMMETRIC ERR <class> <words>`; then
//! `COUNT <n>`, `UNMIRRORED <net>...`, a `C <quantity> <mirror> <unit>
//! <value> <mirror value> <limit>` line per comparison and an `M <quantity>
//! <mirror> <unit> <value> <mirror value>` line per mismatch, in their
//! order, or `ERR <class> <words>`. Of `groups`, at the readings'
//! calibration: a `G <group> <level> <why not checked>` line per group, an
//! `R <rule> <why not checked> <covered> ~<finger current> ~<unit sigma>
//! ~<unit spread> <resting> <passive>` line per rule, and an `MC <net>
//! <member> <other> <unit> ~<value> ~<other value> ~<limit>` line per member
//! comparison, in their order, or `ERR <class> <words>`; a `~` marks a
//! figure's bits.

use std::collections::HashMap;
use std::process::ExitCode;

use buffa::{DecodeOptions, Message};
use circuit_rust_proto::ledare::Package;
use signoff_symmetry::{calibration, cards, compare, groups};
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
    let cells = cells_of(cells)?;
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

/// The lines of `compare_groups` for the readings at `readings` and the
/// circuit at `circuit`, at the readings' calibration.
fn grouped(readings: &str, circuit: &str, cells: &[String]) -> Result<Vec<String>, String> {
    let readings: SymmetryReadings = decoded(readings)?;
    let package: Package = decoded(circuit)?;
    let cells = cells_of(cells)?;
    let netlist = readings.netlist.as_option().cloned().unwrap_or_default();
    let read = cards::cards(&netlist);
    let bits = |value: f64| format!("~{:016x}", value.to_bits());
    let found = calibration::calibrated(&readings)
        .and_then(|calibrated| groups::compare_groups(&read, &package, &cells, &calibrated));
    let mut lines = Vec::new();
    match found {
        Ok(found) => {
            for group in &found {
                lines.push(format!(
                    "G {} {} {}",
                    hex(&group.group),
                    hex(&group.level),
                    hex(&group.not_checked)
                ));
                for rule in &group.rules {
                    lines.push(format!(
                        "R {} {} {} {} {} {} {} {}",
                        hex(rule.rule),
                        hex(&rule.not_checked),
                        rule.covered,
                        bits(rule.finger_current),
                        bits(rule.unit_sigma),
                        bits(rule.unit_spread),
                        hex(&rule.resting),
                        rule.passive
                    ));
                    for c in &rule.comparisons {
                        lines.push(format!(
                            "MC {} {} {} {} {} {} {}",
                            hex(&c.net),
                            hex(&c.member),
                            hex(&c.other),
                            hex(c.unit),
                            bits(c.value),
                            bits(c.other_value),
                            bits(c.limit)
                        ));
                    }
                }
            }
        }
        Err(e) => lines.push(format!("ERR {} {}", e.class, hex(&e.words))),
    }
    Ok(lines)
}

/// The PDK's extracted cells, of `<extracted cell>=<cell>` arguments.
fn cells_of(cells: &[String]) -> Result<HashMap<String, String>, String> {
    cells
        .iter()
        .map(|cell| {
            cell.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| format!("{cell} isn't <extracted cell>=<cell>"))
        })
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let found = match args.as_slice() {
        [mode, readings, circuit, cells @ ..] if mode == "compare" => {
            compared(readings, circuit, cells)
        }
        [mode, readings, circuit, cells @ ..] if mode == "groups" => {
            grouped(readings, circuit, cells)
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
