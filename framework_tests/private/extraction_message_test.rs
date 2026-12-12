// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every block's extraction's typed result, `<block>_<pdk>_extraction.binpb`,
//! is the message of the text that the card writer writes of it
//! (ledare/circuit/extraction_cards.rs's `text`): that text, parsed by the
//! grammar of Magic's netlist with its PDK's cells (magic_netlist.rs's
//! `parse`), is the message's netlist (`spice`), each card's words, line and
//! end comment and the text's head, pins, lines and tail, so that the cards
//! that the deck compiler and the symmetry check read of the message are
//! what the extraction read of Magic's netlist (proposals/done/pdk_packages.md,
//! steps 3 and 6). Of a layout that places blocks, each point of their pins
//! that the message records reads nodes of its cards, each weight at least 0
//! and their sum 1 (decisions/signoff.md, "A placed block's pin is read at
//! points of its net's network, ..."), and the test prints the most nodes
//! that a point reads. Its arguments are `--layouts=` the rlocation path of a
//! file that lists every block's layout target, one label a line, as the
//! build's query finds them, `--descriptor=` each PDK's descriptor's,
//! `<pdk>=<rlocation>`, `--spice-card-format=` its cards' facts', alike,
//! then each extraction's message's rlocation path:
//! the files must be those of the layouts listed, so that a layout left out
//! of the test's list fails it.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::time::Instant;

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::Pdk;

const MESSAGE: &str = "_extraction.binpb";

/// The extractions of the layouts in `listed`, one label a line, such as
/// `//blocks/inverter:inverter_sky130A_layout`: each one's message's
/// rlocation path, without its end (`MESSAGE`), or why a line is no
/// layout's label.
fn listed_extractions(listed: &str) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    let repository = ledare_runfiles::own_path("");
    let repository = repository.trim_end_matches('/');
    for label in listed.lines().filter(|line| !line.trim().is_empty()) {
        // A query in an external module can name its targets with their
        // canonical repository; reject a label of another repository.
        let local = label.strip_prefix("//").or_else(|| {
            label
                .strip_prefix('@')?
                .trim_start_matches('@')
                .strip_prefix(repository)?
                .strip_prefix("//")
        });
        let (package, name) = local
            .and_then(|label| label.split_once(':'))
            .and_then(|(package, name)| Some((package, name.strip_suffix("_layout")?)))
            .ok_or_else(|| format!("{label} is not a layout's label"))?;
        found.insert(ledare_runfiles::own_path(&format!("{package}/{name}")));
    }
    Ok(found)
}

/// The extractions that `files` give, each its message's rlocation path by
/// the path's start; or the file that isn't an extraction's message.
fn given_extractions(files: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut given = BTreeMap::new();
    for file in files {
        let stem = file
            .strip_suffix(MESSAGE)
            .ok_or_else(|| format!("{file}: not an extraction's message"))?;
        given.insert(stem.to_string(), file.clone());
    }
    Ok(given)
}

/// The bytes of the file at `rlocation`.
fn read(runfiles: &runfiles::Runfiles, rlocation: &str) -> Result<Vec<u8>, String> {
    let path = runfiles
        .rlocation(rlocation)
        .ok_or_else(|| format!("{rlocation} is not in the runfiles"))?;
    std::fs::read(&path).map_err(|e| format!("{rlocation}: {e}"))
}

/// What is wrong with the extraction whose message is at `message`, of the
/// PDK whose cells `vocabulary` gives, if anything: its card count, and the
/// most nodes that a point of its pins reads, where nothing is.
fn check(
    runfiles: &runfiles::Runfiles,
    stem: &str,
    message: &str,
    vocabulary: &magic_netlist::Vocabulary,
) -> Result<(usize, usize), String> {
    let extraction = Extraction::decode_from_slice(&read(runfiles, message)?)
        .map_err(|e| format!("{message}: {e}"))?;
    let written = extraction_cards::text(&extraction).map_err(|e| format!("{message}: {e}"))?;
    let parsed = magic_netlist::parse(stem, &written, vocabulary, true)
        .map_err(|e| format!("{message}: its text: {e}"))?;
    let cards = extraction_cards::spice(&extraction).map_err(|e| format!("{message}: {e}"))?;
    if parsed != cards {
        return Err(format!(
            "{message}: its text parsed, not the netlist of its cards"
        ));
    }
    let most = held_points(&extraction).map_err(|why| format!("{message}: {why}"))?;
    Ok((extraction.cards.len(), most))
}

/// The most nodes that a point of `extraction`'s pins reads, where each
/// point reads nodes of its cards, each weight at least 0 and their sum 1
/// within the extraction's 1e-9; why not, else.
fn held_points(extraction: &Extraction) -> Result<usize, String> {
    let cards = extraction_cards::spice(extraction).map_err(|e| e.to_string())?;
    let mut nodes: BTreeSet<&str> = cards.pins.iter().map(String::as_str).collect();
    for card in cards.cards() {
        let positional = card.positional();
        nodes.extend(&positional[1..positional.len().saturating_sub(1).max(1)]);
    }
    let mut most = 0;
    for pin in &extraction.pins {
        for point in &pin.points {
            let at = || {
                format!(
                    "{}.{} at ({}, {}) nm",
                    pin.instance, pin.pin, point.x_nm, point.y_nm
                )
            };
            if point.nodes.is_empty() {
                return Err(format!("{} is unbound: {}", at(), point.unbound));
            }
            let mut sum = 0.0;
            for weight in &point.nodes {
                if !nodes.contains(weight.node.as_str()) {
                    return Err(format!("{} reads {}, which no card has", at(), weight.node));
                }
                if !(weight.weight.is_finite() && weight.weight >= 0.0) {
                    return Err(format!("{} weighs {} {}", at(), weight.node, weight.weight));
                }
                sum += weight.weight;
            }
            if (sum - 1.0).abs() > 1e-9 {
                return Err(format!("{}'s weights sum to {sum}", at()));
            }
            most = most.max(point.nodes.len());
        }
    }
    Ok(most)
}

fn main() -> ExitCode {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let mut layouts = None;
    let mut descriptors: BTreeMap<String, String> = BTreeMap::new();
    let mut simulations: BTreeMap<String, String> = BTreeMap::new();
    let mut files = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(value) = arg.strip_prefix("--layouts=") {
            layouts = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--descriptor=") {
            let Some((pdk, rlocation)) = value.split_once('=') else {
                eprintln!("{arg}: not --descriptor=<pdk>=<rlocation>");
                return ExitCode::FAILURE;
            };
            descriptors.insert(pdk.to_string(), rlocation.to_string());
        } else if let Some(value) = arg.strip_prefix("--spice-card-format=") {
            let Some((pdk, rlocation)) = value.split_once('=') else {
                eprintln!("{arg}: not --spice-card-format=<pdk>=<rlocation>");
                return ExitCode::FAILURE;
            };
            simulations.insert(pdk.to_string(), rlocation.to_string());
        } else {
            files.push(arg);
        }
    }
    let Some(layouts) = layouts else {
        eprintln!(
            "usage: extraction_message_test --layouts=<rlocation> \
             [--descriptor=<pdk>=<rlocation>]... [--spice-card-format=<pdk>=<rlocation>]... \
             <rlocation>..."
        );
        return ExitCode::FAILURE;
    };
    let listed = runfiles
        .rlocation(&layouts)
        .ok_or_else(|| format!("{layouts} is not in the runfiles"))
        .and_then(|path| std::fs::read_to_string(path).map_err(|e| format!("{layouts}: {e}")))
        .and_then(|text| listed_extractions(&text));
    let listed = match listed {
        Ok(listed) if !listed.is_empty() => listed,
        Ok(_) => {
            eprintln!("{layouts} lists no layout");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let given = match given_extractions(&files) {
        Ok(given) => given,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let unshared: Vec<String> = (listed.iter())
        .filter(|stem| !given.contains_key(*stem))
        .map(|stem| format!("{stem}: a layout whose extraction's message the test isn't given; add its layout to _GDS_LAYOUTS in framework_tests/private/BUILD.bazel"))
        .chain(
            (given.keys())
                .filter(|stem| !listed.contains(*stem))
                .map(|stem| format!("{stem}: given, but of no layout that the build has")),
        )
        .collect();
    if !unshared.is_empty() {
        for line in &unshared {
            eprintln!("{line}");
        }
        return ExitCode::FAILURE;
    }
    let mut vocabularies = BTreeMap::new();
    for (pdk, rlocation) in &descriptors {
        let simulation = simulations
            .get(pdk)
            .ok_or_else(|| format!("{pdk}: no --spice-card-format= of its cards' facts"))
            .and_then(|found| {
                read(&runfiles, found).and_then(|bytes| {
                    CardFormat::decode_from_slice(&bytes).map_err(|e| format!("{found}: {e}"))
                })
            });
        let vocabulary = read(&runfiles, rlocation)
            .and_then(|bytes| {
                Pdk::decode_from_slice(&bytes).map_err(|e| format!("{rlocation}: {e}"))
            })
            .and_then(|descriptor| Ok((descriptor, simulation.clone()?)))
            .and_then(|(descriptor, simulation)| {
                magic_netlist::vocabulary(Some((&descriptor, &simulation.mosfet_parameters[..])))
            });
        match vocabulary {
            Ok(vocabulary) => {
                vocabularies.insert(pdk.clone(), vocabulary);
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    }
    let start = Instant::now();
    let mut cards = 0;
    let mut most = (0, String::new());
    let mut failures = Vec::new();
    for (stem, message) in &given {
        let name = stem.rsplit('/').next().unwrap_or(stem);
        let Some(vocabulary) = (vocabularies.iter())
            .find(|(pdk, _)| name.ends_with(&format!("_{pdk}")))
            .map(|(_, vocabulary)| vocabulary)
        else {
            failures.push(format!(
                "{stem}: of no PDK that the test is given a descriptor of"
            ));
            continue;
        };
        match check(&runfiles, name, message, vocabulary) {
            Ok((count, nodes)) => {
                cards += count;
                if nodes > most.0 {
                    most = (nodes, stem.clone());
                }
            }
            Err(failure) => failures.push(failure),
        }
    }
    for failure in &failures {
        eprintln!("{failure}");
    }
    println!(
        "{} of {} extractions' messages are of their texts, {cards} cards, in {:.2?}",
        given.len() - failures.len(),
        given.len(),
        start.elapsed()
    );
    println!(
        "a point of a placed block's pin reads {} nodes at most ({})",
        most.0, most.1
    );
    if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
