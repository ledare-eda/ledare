// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `signoff_symmetry`'s comparison of the matched groups for one block's
//! readings and circuit, a line each, every string hex and every figure by
//! its bits, for the tests to read every member comparison of, which the
//! report keeps the shortfalls of alone (group_comparisons.py).
//!
//!     group_lines <readings> <circuit> --simulation=<path>
//!         [<extracted cell>=<cell> ...] [--descriptor=<path>]
//!         [--calibration=<path>]
//!
//! With `--calibration`, a CalibrationAsked (calibration_asked.proto) of
//! readings built in process, the calibration is its answers, as the
//! report's program takes them of `--calibration`, every request answered.
//!
//!     group_lines --flat-mirror <circuit>
//!
//! prints the crate's mirror images of the circuit's top module's flat
//! netlist, its mirrored pairs pairs too (`compare::flat_mirror`): an `N
//! <net> <image>` line per net, a `D <device> <image>` line per device and
//! a `U <net>` line per net without one, each sorted, or `ERR <class>
//! <words>`, for the tests of the flat mirror (mirror_test.py's
//! `FlatMirrorTest`).
//!
//! Prints, at the readings' calibration, a `G <group> <level> <why not checked>`
//! line per group, an `R <rule> <why not checked> <covered> ~<finger
//! current> ~<unit sigma> ~<unit spread> <resting> <passive>` line per rule,
//! and an `MC <net> <member> <other> <unit> ~<value> ~<other value>
//! ~<limit>` line per member comparison, in their order, or `ERR <class>
//! <words>`; a `~` marks a figure's bits.

use std::process::ExitCode;
use std::rc::Rc;

use buffa::Message;
use calibration_asked_rust_proto::ledare::CalibrationAsked;
use calibration_asked_rust_proto::ledare::calibration_asked::request;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::{CapacitorClass, Pdk};
use signoff_symmetry::calibration::{Asked, Asking, InProcess, PassiveUnit};
use signoff_symmetry::{calibration, cards, compare, groups};
use simulation_rust_proto::ledare::Simulation;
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
    build_decode::decode(&bytes).map_err(|error| format!("{path}: {error}"))
}

/// The answers of `asked`, as the report's program takes them
/// (symmetry_report.rs's `answers`).
fn answers(asked: &CalibrationAsked) -> Result<Vec<Asked>, String> {
    asked
        .requests
        .iter()
        .enumerate()
        .map(|(at, r)| match &r.request {
            Some(request::Request::Sigma(s)) => Ok(Asked::Sigma {
                unit: s.unit.clone(),
                amperes: s.amperes,
                sigma: s.sigma,
            }),
            Some(request::Request::Unit(u)) => Ok(Asked::Unit {
                device: u.device.clone(),
                unit: PassiveUnit {
                    spread: u.spread,
                    value: u.value,
                    resting: u.resting.clone(),
                },
            }),
            None => Err(format!("the calibration's answer {at} answers no request")),
        })
        .collect()
}

/// The lines of `compare_groups` for the readings at
/// `readings` and the circuit at `circuit`, with the PDK at `descriptor`
/// (or fallback `<extracted cell>=<cell>` arguments) and its
/// `ledare.Simulation` at `simulation`, at the readings'
/// calibration, or at the answers at `asked`.
fn answered(
    readings: &str,
    circuit: &str,
    cells: &[String],
    descriptor: Option<&str>,
    simulation: &str,
    asked: Option<&str>,
) -> Result<Vec<String>, String> {
    let readings: SymmetryReadings = decoded(readings)?;
    let package: Package = decoded(circuit)?;
    let pdk: Pdk = match descriptor {
        Some(path) => decoded(path)?,
        None => pdk_of_cells(cells)?,
    };
    let simulation: Simulation = decoded(simulation)?;
    let netlist = readings.netlist.as_option().cloned().unwrap_or_default();
    let read = cards::cards(&netlist);
    let bits = |value: f64| format!("~{:016x}", value.to_bits());
    let mut lines = Vec::new();
    let calibrated = match asked {
        Some(path) => {
            let asked: CalibrationAsked = decoded(path)?;
            let given = InProcess {
                asking: Rc::new(Asking::new(answers(&asked)?)),
                units: asked.units,
            };
            calibration::asked(&readings, &given)
        }
        None => calibration::calibrated(&readings),
    };
    let found = calibrated.and_then(|calibrated| {
        groups::compare_groups(&read, &package, &pdk, &simulation, &calibrated)
    });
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

/// Fallback PDK carrying only `<extracted cell>=<cell>` mappings when
/// `--descriptor` is omitted.
fn pdk_of_cells(cells: &[String]) -> Result<Pdk, String> {
    let capacitor_classes = cells
        .iter()
        .map(|cell| {
            cell.split_once('=')
                .map(|(extracted_cell, cell)| CapacitorClass {
                    extracted_cell: extracted_cell.to_string(),
                    cell: cell.to_string(),
                    ..Default::default()
                })
                .ok_or_else(|| format!("{cell} isn't <extracted cell>=<cell>"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Pdk {
        capacitor_classes,
        ..Default::default()
    })
}

/// The lines of `compare::flat_mirror` for the circuit at `circuit`.
fn mirrored(circuit: &str) -> Result<Vec<String>, String> {
    let package: Package = decoded(circuit)?;
    let mut lines = Vec::new();
    match compare::flat_mirror(&package, true) {
        Ok(found) => {
            let mut nets: Vec<_> = found.nets.iter().collect();
            nets.sort();
            for (net, image) in nets {
                lines.push(format!("N {} {}", hex(net), hex(image)));
            }
            let mut devices: Vec<_> = found.devices.iter().collect();
            devices.sort();
            for (device, image) in devices {
                lines.push(format!("D {} {}", hex(device), hex(image)));
            }
            for net in &found.unmirrored {
                lines.push(format!("U {}", hex(net)));
            }
        }
        Err(e) => lines.push(format!("ERR {} {}", e.class, hex(&e.words))),
    }
    Ok(lines)
}

const USAGE: &str = "usage: group_lines <readings> <circuit> --simulation=<path> \
                     [<extracted cell>=<cell> ...] [--descriptor=<path>] \
                     [--calibration=<path>], or group_lines --flat-mirror <circuit>";

#[derive(Debug, PartialEq)]
enum Command<'a> {
    FlatMirror(&'a str),
    Groups {
        readings: &'a str,
        circuit: &'a str,
        cells: Vec<String>,
        descriptor: Option<&'a str>,
        simulation: &'a str,
        asked: Option<&'a str>,
    },
}

/// Parses `group_lines`'s command line, requiring `--simulation=<path>` for
/// group comparisons so `length_unit_m` never defaults to 0.
fn parse_args(args: &[String]) -> Result<Command<'_>, String> {
    if let [mode, circuit] = args
        && mode == "--flat-mirror"
    {
        return Ok(Command::FlatMirror(circuit));
    }
    let mut asked: Option<&str> = None;
    let mut descriptor: Option<&str> = None;
    let mut simulation: Option<&str> = None;
    let mut positional: Vec<&str> = Vec::new();
    for arg in args {
        if arg == "--simulation" {
            return Err("--simulation requires --simulation=<path>".to_string());
        }
        if let Some(value) = arg.strip_prefix("--simulation=") {
            if value.is_empty() {
                return Err("--simulation=<path> is empty".to_string());
            }
            if simulation.replace(value).is_some() {
                return Err("--simulation given twice".to_string());
            }
            continue;
        }
        if let Some(value) = arg.strip_prefix("--descriptor=") {
            if descriptor.replace(value).is_some() {
                return Err("--descriptor given twice".to_string());
            }
            continue;
        }
        if let Some(value) = arg.strip_prefix("--calibration=") {
            if asked.replace(value).is_some() {
                return Err("--calibration given twice".to_string());
            }
            continue;
        }
        positional.push(arg);
    }
    let [readings, circuit, cells @ ..] = positional.as_slice() else {
        return Err("expected <readings> <circuit>".to_string());
    };
    let Some(simulation) = simulation else {
        return Err("missing --simulation=<path>".to_string());
    };
    Ok(Command::Groups {
        readings,
        circuit,
        cells: cells.iter().map(|c| (*c).to_string()).collect(),
        descriptor,
        simulation,
        asked,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match parse_args(&args) {
        Ok(command) => command,
        Err(why) => {
            eprintln!("{USAGE}\ngroup_lines: error: {why}");
            return ExitCode::from(2);
        }
    };
    let found = match command {
        Command::FlatMirror(circuit) => mirrored(circuit),
        Command::Groups {
            readings,
            circuit,
            cells,
            descriptor,
            simulation,
            asked,
        } => answered(readings, circuit, &cells, descriptor, simulation, asked),
    };
    printed(found)
}

/// `found`'s lines printed, or what failed, on stderr.
fn printed(found: Result<Vec<String>, String>) -> ExitCode {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_flat_mirror_and_group_comparison_arguments() {
        let flat = words(&["--flat-mirror", "circuit.binpb"]);
        assert_eq!(
            parse_args(&flat).unwrap(),
            Command::FlatMirror("circuit.binpb")
        );

        let full = words(&[
            "readings.binpb",
            "circuit.binpb",
            "ext=cell",
            "--descriptor=desc.binpb",
            "--simulation=sim.binpb",
            "--calibration=cal.binpb",
        ]);
        assert_eq!(
            parse_args(&full).unwrap(),
            Command::Groups {
                readings: "readings.binpb",
                circuit: "circuit.binpb",
                cells: vec!["ext=cell".to_string()],
                descriptor: Some("desc.binpb"),
                simulation: "sim.binpb",
                asked: Some("cal.binpb"),
            }
        );
    }

    #[test]
    fn refuses_missing_or_invalid_simulation_flag() {
        let missing = words(&["readings.binpb", "circuit.binpb", "--descriptor=desc.binpb"]);
        assert_eq!(
            parse_args(&missing).unwrap_err(),
            "missing --simulation=<path>"
        );

        let empty = words(&[
            "readings.binpb",
            "circuit.binpb",
            "--descriptor=desc.binpb",
            "--simulation=",
        ]);
        assert_eq!(
            parse_args(&empty).unwrap_err(),
            "--simulation=<path> is empty"
        );

        let bare = words(&[
            "readings.binpb",
            "circuit.binpb",
            "--simulation",
            "sim.binpb",
        ]);
        assert_eq!(
            parse_args(&bare).unwrap_err(),
            "--simulation requires --simulation=<path>"
        );

        let dup = words(&[
            "readings.binpb",
            "circuit.binpb",
            "--simulation=a.binpb",
            "--simulation=b.binpb",
        ]);
        assert_eq!(parse_args(&dup).unwrap_err(), "--simulation given twice");
    }
}
