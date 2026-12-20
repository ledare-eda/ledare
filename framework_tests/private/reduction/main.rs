// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prints the census of the RC reduction (census.rs) of each extraction's
//! typed result given, `<target>_<pdk>_extraction.binpb` by its rlocation
//! path, in the order given, and fails where a reduction is refused or
//! breaks an invariant.

use std::process::ExitCode;

use extraction_rust_proto::ledare::Extraction;
use reduction_census::{INVARIANTS, LEGEND, LIMIT_OHMS, POLICIES, Row};

const MESSAGE: &str = "_extraction.binpb";

/// The specimen of the extraction at `rlocation`, `<target> <pdk>`, and its
/// rows and broken invariants.
fn specimen(
    runfiles: &runfiles::Runfiles,
    rlocation: &str,
) -> Result<(String, Vec<Row>, Vec<String>), String> {
    let stem = (rlocation.rsplit('/').next())
        .and_then(|file| file.strip_suffix(MESSAGE))
        .ok_or_else(|| format!("{rlocation}: not an extraction's message"))?;
    let name = match stem.rsplit_once('_') {
        Some((target, pdk)) => format!("{target} {pdk}"),
        None => stem.to_string(),
    };
    let path = (runfiles.rlocation(rlocation))
        .ok_or_else(|| format!("{rlocation} is not in the runfiles"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{rlocation}: {e}"))?;
    let extraction =
        build_decode::decode::<Extraction>(&bytes).map_err(|e| format!("{rlocation}: {e}"))?;
    let cards = circuit_cards::of_extraction(&extraction).map_err(|e| format!("{name}: {e}"))?;
    let (rows, broken) =
        reduction_census::census(&cards, &extraction.ports).map_err(|e| format!("{name}: {e}"))?;
    Ok((name, rows, broken))
}

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage: census <rlocation of a <target>_<pdk>_extraction.binpb>...");
        return ExitCode::FAILURE;
    }
    let runfiles = runfiles::Runfiles::create().expect("the binary's runfiles");
    let mut specimens = Vec::new();
    let mut broken = Vec::new();
    for file in &files {
        match specimen(&runfiles, file) {
            Ok((name, rows, found)) => {
                broken.extend(found.into_iter().map(|line| format!("{name}: {line}")));
                specimens.push((name, rows));
            }
            Err(error) => broken.push(error),
        }
    }
    let policies: Vec<&str> = POLICIES.iter().map(|(label, _)| *label).collect();
    println!(
        "RC reduction census of {} extractions: {}, limits {LIMIT_OHMS} ohms.\n",
        specimens.len(),
        policies.join(", "),
    );
    print!("{}", reduction_census::table(&specimens));
    println!("\n{LEGEND}");
    let reductions = specimens.len() * POLICIES.len();
    if broken.is_empty() {
        println!(
            "Invariants held on {reductions} reductions: {}.",
            INVARIANTS.join(", ")
        );
        ExitCode::SUCCESS
    } else {
        println!("Invariants checked: {}.", INVARIANTS.join(", "));
        println!("BROKEN ({}):", broken.len());
        for line in &broken {
            println!("  {line}");
        }
        ExitCode::FAILURE
    }
}
