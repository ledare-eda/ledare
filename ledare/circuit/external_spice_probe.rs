// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The parity's probe of the crate `external_spice` (proposals/done/
//! layout_in_rust.md, step 11b): what the crate makes of texts and values,
//! written as external_spice_parity.py writes what the Python makes of
//! them, so that the two compare as messages:
//!
//!     external_spice_probe --cases=<SpiceProbe binpb>
//!         [--descriptor=<Pdk binpb>] --out=<SpiceProbeReadings binpb>
//!
//! Each case parsed with the descriptor's vocabulary, none without one,
//! its text as given, or its file's, read as the extraction's callers read
//! one (`read_text`); each value read as `number` reads it; and the
//! vocabulary itself. What stops it, it writes to stderr, and exits 1.

use std::path::PathBuf;

use buffa::{Message, MessageField};
use external_spice::{Item, parse, vocabulary};
use external_spice_probe_rust_proto::ledare::{
    SpiceProbe, SpiceProbeCard, SpiceProbeCell, SpiceProbeItem, SpiceProbeNumber, SpiceProbeParsed,
    SpiceProbeReading, SpiceProbeReadings, SpiceProbeVocabulary, spice_probe_item,
    spice_probe_number, spice_probe_reading,
};
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

/// The text of the file at `path` as a reader of an extracted netlist reads
/// it, as Python's `Path.read_text` does and eda.rs's `read_text`: UTF-8,
/// each "\r\n" and then each "\r" made "\n"; the words of why not.
fn read_text(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|error| format!("{path}: {error}"))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// The cells of `cells`, each with its parameters, sorted.
fn listed(
    cells: &std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
) -> Vec<SpiceProbeCell> {
    cells
        .iter()
        .map(|(cell, parameters)| SpiceProbeCell {
            cell: cell.clone(),
            parameters: parameters.iter().cloned().collect(),
            ..Default::default()
        })
        .collect()
}

fn run() -> Result<(), String> {
    let mut cases: Option<PathBuf> = None;
    let mut descriptor: Option<PathBuf> = None;
    let mut simulation: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    for argument in std::env::args_os().skip(1) {
        let given = argument.to_string_lossy().into_owned();
        let (name, value) = given
            .split_once('=')
            .ok_or_else(|| format!("unrecognized argument: {given}"))?;
        let slot = match name {
            "--cases" => &mut cases,
            "--descriptor" => &mut descriptor,
            "--simulation" => &mut simulation,
            "--out" => &mut out,
            _ => return Err(format!("unrecognized argument: {given}")),
        };
        *slot = Some(PathBuf::from(value));
    }
    let read = |path: &PathBuf| {
        std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let probe =
        build_decode::decode::<SpiceProbe>(&read(cases.as_ref().ok_or("--cases is required")?)?)
            .map_err(|error| format!("the cases: {error}"))?;
    let pdk = match (&descriptor, &simulation) {
        (Some(path), Some(configuration)) => Some((
            build_decode::decode::<Pdk>(&read(path)?)
                .map_err(|error| format!("the descriptor: {error}"))?,
            build_decode::decode::<Simulation>(&read(configuration)?)
                .map_err(|error| format!("the simulator's configuration: {error}"))?,
        )),
        (None, None) => None,
        _ => return Err("--descriptor goes with --simulation".to_string()),
    };
    let found = vocabulary(pdk.as_ref().map(|(pdk, simulation)| (pdk, simulation)));
    let cells = found.clone().unwrap_or_default();
    let mut readings = SpiceProbeReadings {
        vocabulary: MessageField::some(match &found {
            Ok(cells) => SpiceProbeVocabulary {
                subcircuits: listed(&cells.subcircuits),
                models: listed(&cells.models),
                ..Default::default()
            },
            Err(words) => SpiceProbeVocabulary {
                error: words.clone(),
                ..Default::default()
            },
        }),
        ..Default::default()
    };
    for case in &probe.cases {
        let text = if case.path.is_empty() {
            case.text.clone()
        } else {
            read_text(&case.path)?
        };
        let result = match parse(&case.module, &text, &cells, case.generated) {
            Err(error) => spice_probe_reading::Result::Error(error.0),
            Ok(spice) => {
                let body = spice
                    .body
                    .iter()
                    .map(|item| SpiceProbeItem {
                        item: Some(match item {
                            Item::Comment(line) => spice_probe_item::Item::Comment(line.clone()),
                            Item::Card(card) => {
                                let parameters = card.parameters();
                                spice_probe_item::Item::Card(Box::new(SpiceProbeCard {
                                    words: card.words.clone(),
                                    line: card.line as i64,
                                    comment: card.comment.clone(),
                                    nodes: card.nodes().iter().map(|n| n.to_string()).collect(),
                                    cell: card.cell().unwrap_or_default().to_string(),
                                    parameter_names: (parameters.iter())
                                        .map(|(name, _)| name.to_string())
                                        .collect(),
                                    parameter_values: (parameters.iter())
                                        .map(|(_, value)| value.to_string())
                                        .collect(),
                                    text: card.text(),
                                    ..Default::default()
                                }))
                            }
                        }),
                        ..Default::default()
                    })
                    .collect();
                spice_probe_reading::Result::Parsed(Box::new(SpiceProbeParsed {
                    head: spice.head.clone(),
                    subckt: spice.subckt.clone(),
                    pins: spice.pins.clone(),
                    widths: spice.widths.iter().map(|&w| w as i64).collect(),
                    body,
                    ends: spice.ends.clone(),
                    tail: spice.tail.clone(),
                    text: spice.text(),
                    lines: spice.lines(None),
                    comments: spice.comments(),
                    ..Default::default()
                }))
            }
        };
        readings.readings.push(SpiceProbeReading {
            result: Some(result),
            ..Default::default()
        });
    }
    for value in &probe.numbers {
        readings.numbers.push(SpiceProbeNumber {
            result: Some(match external_spice::number(value, 0) {
                Ok(read) => spice_probe_number::Result::Value(read),
                Err(error) => spice_probe_number::Result::Error(error.0),
            }),
            ..Default::default()
        });
    }
    let out = out.ok_or("--out is required")?;
    std::fs::write(&out, readings.encode_to_vec())
        .map_err(|error| format!("{}: {error}", out.display()))
}

fn main() {
    if let Err(words) = run() {
        eprintln!("{words}");
        std::process::exit(1);
    }
}
