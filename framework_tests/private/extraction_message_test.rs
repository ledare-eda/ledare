// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every block's extraction's SPICE text, `<block>_<pdk>_extracted.spice`, is
//! the text that the card writer writes of its typed result,
//! `<block>_<pdk>_extraction.binpb` (ledare/circuit/extraction_cards.rs's
//! `text`), byte for byte; and parsed by the grammar of external SPICE, with
//! its PDK's cells, it is the message's netlist (`spice`), each card's words,
//! line and end comment and the text's head, pins, lines and tail, so that
//! what the deck compiler will build of the message is what it builds of the
//! text today (proposals/pdk_packages.md, step 3). Its arguments are
//! `--layouts=` the rlocation path of a file that lists every block's layout
//! target, one label a line, as the build's query finds them, `--descriptor=`
//! each PDK's descriptor's, `<pdk>=<rlocation>`, `--simulation=` its ngspice
//! simulator's configuration's, alike, then each extraction's two
//! files' rlocation paths: the files must be those of the layouts listed, so
//! that a layout left out of the test's list fails it.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::time::Instant;

use buffa::Message;
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

const TEXT: &str = "_extracted.spice";
const MESSAGE: &str = "_extraction.binpb";

/// The extractions of the layouts in `listed`, one label a line, such as
/// `//blocks/inverter:inverter_sky130A_layout`: each one's text's and
/// message's rlocation paths, without their ends (`TEXT`, `MESSAGE`), or
/// why a line is no layout's label.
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

/// The extractions that `files` give, each its text's and its message's
/// rlocation paths by the paths' common start; or the file that is neither.
fn given_extractions(files: &[String]) -> Result<BTreeMap<String, [Option<String>; 2]>, String> {
    let mut given: BTreeMap<String, [Option<String>; 2]> = BTreeMap::new();
    for file in files {
        let (stem, at) = match (file.strip_suffix(TEXT), file.strip_suffix(MESSAGE)) {
            (Some(stem), _) => (stem, 0),
            (_, Some(stem)) => (stem, 1),
            _ => {
                return Err(format!(
                    "{file}: neither an extraction's text nor its message"
                ));
            }
        };
        given.entry(stem.to_string()).or_default()[at] = Some(file.clone());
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

/// What is wrong with the extraction whose text and message are at `text`
/// and `message`, of the PDK whose cells `vocabulary` gives, if anything:
/// its card count where nothing is.
fn check(
    runfiles: &runfiles::Runfiles,
    stem: &str,
    text: &str,
    message: &str,
    vocabulary: &external_spice::Vocabulary,
) -> Result<usize, String> {
    let read_text =
        String::from_utf8(read(runfiles, text)?).map_err(|e| format!("{text}: not UTF-8: {e}"))?;
    let extraction = Extraction::decode_from_slice(&read(runfiles, message)?)
        .map_err(|e| format!("{message}: {e}"))?;
    let written = extraction_cards::text(&extraction).map_err(|e| format!("{message}: {e}"))?;
    if written != read_text {
        let line = (written.lines().zip(read_text.lines()))
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| written.lines().count().min(read_text.lines().count()));
        return Err(format!(
            "{text}: not the text that the card writer writes of {message}, from line {}",
            line + 1
        ));
    }
    let parsed = external_spice::parse(stem, &read_text, vocabulary, true)
        .map_err(|e| format!("{text}: {e}"))?;
    let cards = extraction_cards::spice(&extraction).map_err(|e| format!("{message}: {e}"))?;
    if parsed != cards {
        return Err(format!(
            "{text}: parsed, not the netlist of {message}'s cards"
        ));
    }
    Ok(extraction.cards.len())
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
        } else if let Some(value) = arg.strip_prefix("--simulation=") {
            let Some((pdk, rlocation)) = value.split_once('=') else {
                eprintln!("{arg}: not --simulation=<pdk>=<rlocation>");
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
             [--descriptor=<pdk>=<rlocation>]... [--simulation=<pdk>=<rlocation>]... \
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
        .filter(|stem| !matches!(given.get(*stem), Some([Some(_), Some(_)])))
        .map(|stem| format!("{stem}: a layout whose extraction's text and message the test isn't given; add its layout to _GDS_LAYOUTS in framework_tests/private/BUILD.bazel"))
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
            .ok_or_else(|| format!("{pdk}: no --simulation= of its simulator's configuration"))
            .and_then(|found| {
                read(&runfiles, found).and_then(|bytes| {
                    Simulation::decode_from_slice(&bytes).map_err(|e| format!("{found}: {e}"))
                })
            });
        let vocabulary = read(&runfiles, rlocation)
            .and_then(|bytes| {
                Pdk::decode_from_slice(&bytes).map_err(|e| format!("{rlocation}: {e}"))
            })
            .and_then(|descriptor| Ok((descriptor, simulation.clone()?)))
            .and_then(|(descriptor, simulation)| {
                external_spice::vocabulary(Some((&descriptor, &simulation)))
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
    let mut failures = Vec::new();
    for (stem, [text, message]) in &given {
        let (Some(text), Some(message)) = (text, message) else {
            unreachable!("held to the listed layouts above");
        };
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
        match check(&runfiles, name, text, message, vocabulary) {
            Ok(count) => cards += count,
            Err(failure) => failures.push(failure),
        }
    }
    for failure in &failures {
        eprintln!("{failure}");
    }
    println!(
        "{} of {} extractions' texts are their messages' cards, {cards} cards, in {:.2?}",
        given.len() - failures.len(),
        given.len(),
        start.elapsed()
    );
    if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
