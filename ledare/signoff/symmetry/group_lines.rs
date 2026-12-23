// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `signoff_symmetry`'s comparison of the matched groups for one block's
//! readings and circuit, a line each, every string hex and every figure by
//! its bits, for the tests to read every member comparison of, which the
//! report keeps the shortfalls of alone (group_comparisons.py).
//!
//!     group_lines <readings> <circuit> [--extraction=<path>]
//!         [<extracted cell>=<cell> ...] [--descriptor=<path>]
//!         [--cells=<path>] [--calibration=<path>]
//!
//! With `--extraction`, the block's extraction's typed result, the extracted
//! passives' sizes are its (extraction.proto's `Device.size`); without it,
//! as of readings of a netlist of text, they have none, and parallel
//! passives that their sizes tell apart are refused, as the report's
//! program refuses them. With `--cells`, the layout's cells that the
//! extraction was extracted from, the comparison's input holds their units
//! as the report program's does (`signoff_symmetry::Evidence`), the cells
//! held to the PDK of `--descriptor`, which tell the cards of passives in
//! parallel apart where a group's drops read them: the positional
//! `<extracted cell>=<cell>` aliases, which stand for a descriptor's
//! capacitor classes, are no PDK that cells are drawn on.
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
//! ~<limit> <n> <member device>... <m> <other device>...` line per member
//! comparison, each side by its label and its devices counted as the report
//! records them, none where each side is one member, in their order, or
//! `ERR <class> <words>`; a `~` marks a figure's bits.

use std::process::ExitCode;
use std::rc::Rc;

use buffa::Message;
use calibration_asked_rust_proto::ledare::CalibrationAsked;
use calibration_asked_rust_proto::ledare::calibration_asked::request;
use circuit_rust_proto::ledare::Package;
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::{CapacitorClass, Pdk};
use signoff_symmetry::calibration::{Asked, Asking, InProcess, PassiveUnit};
use signoff_symmetry::{Evidence, calibration, cards, compare, groups};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;

/// `text`'s bytes in hex, "-" where it is empty, so that a line splits on
/// spaces.
fn hex(text: &str) -> String {
    if text.is_empty() {
        return "-".into();
    }
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

/// `names`' count and each one in hex, so that a line splits on spaces.
fn counted(names: &[String]) -> String {
    let mut words = vec![names.len().to_string()];
    words.extend(names.iter().map(|name| hex(name)));
    words.join(" ")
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

/// The files and the aliases of a comparison of the groups: the readings,
/// the circuit, the `<extracted cell>=<cell>` aliases that stand for a
/// descriptor, the descriptor, the extraction's typed result, the layout's
/// cells and the calibration's answers.
#[derive(Debug, PartialEq)]
struct Files<'a> {
    readings: &'a str,
    circuit: &'a str,
    aliases: Vec<String>,
    descriptor: Option<&'a str>,
    extraction: Option<&'a str>,
    cells: Option<&'a str>,
    asked: Option<&'a str>,
}

/// The lines of `compare_groups` for `files`' readings and circuit, with
/// the PDK of their descriptor (or of their aliases) and the evidence of
/// their extraction and cells, where they are given, at the readings'
/// calibration, or at their answers.
fn answered(files: &Files<'_>) -> Result<Vec<String>, String> {
    let readings: SymmetryReadings = decoded(files.readings)?;
    let package: Package = decoded(files.circuit)?;
    let pdk: Pdk = match files.descriptor {
        Some(path) => decoded(path)?,
        None => pdk_of_aliases(&files.aliases)?,
    };
    let extraction: Option<Extraction> = files.extraction.map(decoded).transpose()?;
    let cells = (files.cells)
        .map(|path| std::fs::read(path).map_err(|error| format!("{path}: {error}")))
        .transpose()?;
    let evidence = Evidence::of(extraction.as_ref(), cells.as_deref(), &package, &pdk);
    let netlist = readings.netlist.as_option().cloned().unwrap_or_default();
    let read = cards::cards(&netlist);
    let bits = |value: f64| format!("~{:016x}", value.to_bits());
    let mut lines = Vec::new();
    let calibrated = match files.asked {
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
    let found = evidence.and_then(|evidence| {
        calibrated.and_then(|calibrated| {
            groups::compare_groups(&read, &package, &pdk, &evidence, &calibrated)
        })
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
                        let (member_devices, other_devices) = c.devices();
                        lines.push(format!(
                            "MC {} {} {} {} {} {} {} {} {}",
                            hex(&c.net),
                            hex(&c.member.label()),
                            hex(&c.other.label()),
                            hex(c.unit),
                            bits(c.value),
                            bits(c.other_value),
                            bits(c.limit),
                            counted(&member_devices),
                            counted(&other_devices)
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
fn pdk_of_aliases(aliases: &[String]) -> Result<Pdk, String> {
    let capacitor_classes = aliases
        .iter()
        .map(|alias| {
            alias
                .split_once('=')
                .map(|(extracted_cell, cell)| CapacitorClass {
                    extracted_cell: extracted_cell.to_string(),
                    cell: cell.to_string(),
                    ..Default::default()
                })
                .ok_or_else(|| format!("{alias} isn't <extracted cell>=<cell>"))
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
    match compare::flat_mirror(&package, compare::Pairs::SymmetricAndTopMirrored) {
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

const USAGE: &str = "usage: group_lines <readings> <circuit> [--extraction=<path>] \
                     [<extracted cell>=<cell> ...] [--descriptor=<path>] [--cells=<path>] \
                     [--calibration=<path>], or group_lines --flat-mirror <circuit>";

#[derive(Debug, PartialEq)]
enum Command<'a> {
    FlatMirror(&'a str),
    Groups(Files<'a>),
}

/// Parses `group_lines`'s command line: each option once, an empty
/// `--extraction` or one without its `=` refused, `--cells` without
/// `--descriptor` refused, and `--simulation`, which gave the netlists'
/// unit of length until the extraction's typed result gave the passives'
/// sizes, refused as any option that it doesn't take.
fn parse_args(args: &[String]) -> Result<Command<'_>, String> {
    if let [mode, circuit] = args
        && mode == "--flat-mirror"
    {
        return Ok(Command::FlatMirror(circuit));
    }
    let mut asked: Option<&str> = None;
    let mut descriptor: Option<&str> = None;
    let mut extraction: Option<&str> = None;
    let mut cells: Option<&str> = None;
    let mut positional: Vec<&str> = Vec::new();
    for arg in args {
        if arg == "--extraction" {
            return Err("--extraction requires --extraction=<path>".to_string());
        }
        if let Some(value) = arg.strip_prefix("--extraction=") {
            if value.is_empty() {
                return Err("--extraction=<path> is empty".to_string());
            }
            if extraction.replace(value).is_some() {
                return Err("--extraction given twice".to_string());
            }
            continue;
        }
        if arg.starts_with("--")
            && !arg.starts_with("--descriptor=")
            && !arg.starts_with("--cells=")
            && !arg.starts_with("--calibration=")
        {
            return Err(format!("unexpected option {arg:?}"));
        }
        if let Some(value) = arg.strip_prefix("--descriptor=") {
            if descriptor.replace(value).is_some() {
                return Err("--descriptor given twice".to_string());
            }
            continue;
        }
        if let Some(value) = arg.strip_prefix("--cells=") {
            if cells.replace(value).is_some() {
                return Err("--cells given twice".to_string());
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
    let [readings, circuit, aliases @ ..] = positional.as_slice() else {
        return Err("expected <readings> <circuit>".to_string());
    };
    if cells.is_some() && descriptor.is_none() {
        return Err("--cells needs --descriptor, the PDK that they are drawn on".to_string());
    }
    Ok(Command::Groups(Files {
        readings,
        circuit,
        aliases: aliases.iter().map(|c| (*c).to_string()).collect(),
        descriptor,
        extraction,
        cells,
        asked,
    }))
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
        Command::Groups(files) => answered(&files),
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
            "--extraction=extraction.binpb",
            "--cells=cells.binpb",
            "--calibration=cal.binpb",
        ]);
        assert_eq!(
            parse_args(&full).unwrap(),
            Command::Groups(Files {
                readings: "readings.binpb",
                circuit: "circuit.binpb",
                aliases: vec!["ext=cell".to_string()],
                descriptor: Some("desc.binpb"),
                extraction: Some("extraction.binpb"),
                cells: Some("cells.binpb"),
                asked: Some("cal.binpb"),
            })
        );
        // Readings of a netlist of text have no typed result, nor cells.
        let text = words(&["readings.binpb", "circuit.binpb"]);
        assert_eq!(
            parse_args(&text).unwrap(),
            Command::Groups(Files {
                readings: "readings.binpb",
                circuit: "circuit.binpb",
                aliases: Vec::new(),
                descriptor: None,
                extraction: None,
                cells: None,
                asked: None,
            })
        );
    }

    #[test]
    fn the_cells_are_given_once_with_their_descriptor() {
        let aliased = words(&[
            "readings.binpb",
            "circuit.binpb",
            "ext=cell",
            "--extraction=extraction.binpb",
            "--cells=cells.binpb",
        ]);
        assert_eq!(
            parse_args(&aliased).unwrap_err(),
            "--cells needs --descriptor, the PDK that they are drawn on"
        );
        let twice = words(&[
            "readings.binpb",
            "circuit.binpb",
            "--descriptor=desc.binpb",
            "--cells=a.binpb",
            "--cells=b.binpb",
        ]);
        assert_eq!(parse_args(&twice).unwrap_err(), "--cells given twice");
    }

    #[test]
    fn refuses_an_invalid_extraction_flag_and_the_simulation_flag() {
        let empty = words(&["readings.binpb", "circuit.binpb", "--extraction="]);
        assert_eq!(
            parse_args(&empty).unwrap_err(),
            "--extraction=<path> is empty"
        );

        let bare = words(&["readings.binpb", "circuit.binpb", "--extraction", "x.binpb"]);
        assert_eq!(
            parse_args(&bare).unwrap_err(),
            "--extraction requires --extraction=<path>"
        );

        let dup = words(&[
            "readings.binpb",
            "circuit.binpb",
            "--extraction=a.binpb",
            "--extraction=b.binpb",
        ]);
        assert_eq!(parse_args(&dup).unwrap_err(), "--extraction given twice");

        // The netlists' unit of length is no longer the program's to read.
        let simulation = words(&["readings.binpb", "circuit.binpb", "--simulation=sim.binpb"]);
        assert_eq!(
            parse_args(&simulation).unwrap_err(),
            "unexpected option \"--simulation=sim.binpb\""
        );
    }
}
