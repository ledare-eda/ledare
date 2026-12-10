// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The construction catalogue's finite-grid qualification on one PDK
//! (proposals/lowering_construction_choices.md, §5, layer 3;
//! construction_qualification.rs), which the PDK's package runs
//! (construction_qualification.bzl): each configuration of the matrix
//! (`matrix`) placed at every 5 nm from 0 past its family's envelope, so
//! that both sides of the hand-off from the site to its unconditional
//! fallback are drawn, each placement lowered, its proofs held and its
//! cell finished, none failing; and the finished cell checked by the PDK's
//! own decks (`drc_cases`) at every offset where the chosen construction
//! changes, the one before it, and the first, middle and last of each
//! stretch between, no mandatory rule violated. Conflicting cuts at the two
//! joins leave two vias alone, which don't fit where the joins stand
//! close: there the lowering's clean conflict is the answer, and every
//! offset past the first that draws must draw; and where a neighbour's
//! escape or via stands in a join's own lane, the clean conflict that names
//! it is the answer too (`no_construction`).
//! Every other failure, a proof's lack, a solve's work limit or a refusal of
//! `finish`, is a dead zone and fails the test. The PDK by the variable
//! QUALIFICATION_PDK; each configuration's offsets cut into units of 50,
//! each overlapping the next by one offset so that every transition is
//! seen, the units dealt in runs to the test's shards.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Library;
use expansion_cases::construction_qualification::{self as q, Config};
use tech::Tech;

/// The PDK that the test qualifies.
fn pdk() -> &'static str {
    match std::env::var("QUALIFICATION_PDK").as_deref() {
        Ok("gf180mcuD") => "gf180mcuD",
        Ok("sky130A") => "sky130A",
        other => panic!("QUALIFICATION_PDK names a PDK of the cases', not {other:?}"),
    }
}

/// This shard's index and the shards' count, the shard's status file
/// touched so that Bazel knows the test shards.
fn shard() -> (usize, usize) {
    if let Some(status) = std::env::var_os("TEST_SHARD_STATUS_FILE") {
        std::fs::write(status, b"").expect("the shard status file");
    }
    let read = |var: &str, default: usize| {
        std::env::var(var)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    (read("TEST_SHARD_INDEX", 0), read("TEST_TOTAL_SHARDS", 1))
}

/// The last offset of the grid on `pdk`: the stated end, 2500 nm on
/// gf180mcuD and 2000 nm on sky130A, or past the envelope where it ends
/// later, by 100 nm.
fn last(pdk: &str, envelope: i64) -> i64 {
    let stated = if pdk == "gf180mcuD" { 2500 } else { 2000 };
    stated.max((envelope + 100 + 4) / 5 * 5)
}

/// The offsets whose cells DRC checks: each where the construction changes
/// and the one before it, and the first, middle and last of each stretch
/// of one construction.
fn checked_offsets(chosen: &BTreeMap<i64, String>) -> BTreeSet<i64> {
    let offsets: Vec<i64> = chosen.keys().copied().collect();
    let mut found = BTreeSet::new();
    let mut start = 0;
    for k in 1..=offsets.len() {
        if k == offsets.len() || chosen[&offsets[k]] != chosen[&offsets[start]] {
            let stretch = &offsets[start..k];
            found.extend([
                stretch[0],
                stretch[stretch.len() / 2],
                stretch[stretch.len() - 1],
            ]);
            if k < offsets.len() {
                found.insert(offsets[k]);
            }
            start = k;
        }
    }
    found
}

/// The mandatory DRC violations of `library`'s top cell, named `name`.
fn violations(tech: &Tech, library: &Library, name: &str) -> i64 {
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

/// Whether `failure` of `config` says that no construction exists, rather
/// than that the lowering missed one: the lowering's clean conflict of its
/// constraints, where conflicting cuts leave two vias alone before the
/// first offset that draws (`before_any`), or, where a neighbour stands
/// beside, where the conflict names the neighbour's wire ("h"), whose
/// escape or via stands in a join's own lane.
fn no_construction(config: &Config, before_any: bool, failure: &str) -> bool {
    const CONFLICT: &str = "the lowering refused: contradictory geometry constraints";
    if !failure.contains(CONFLICT) {
        return false;
    }
    if config.cuts == q::Cuts::Conflicting {
        return before_any;
    }
    config.neighbour != q::Neighbour::Clear && failure.contains("h.h/")
}

/// A unit of the test's work: a configuration's offsets, in order, and the
/// offset after them, which it lowers to see a transition at its end
/// (`overlap`), none at the grid's end. A configuration of conflicting cuts
/// is one unit, as its offsets where no construction exists must all come
/// before the first that draws; any other is cut into units of `CHUNK`.
struct Unit {
    config: usize,
    offsets: Vec<i64>,
    overlap: Option<i64>,
}

/// The offsets of a unit of a configuration.
const CHUNK: usize = 50;

fn units(matrix: &[Config], step: i64) -> Vec<Unit> {
    let mut found = Vec::new();
    for (k, config) in matrix.iter().enumerate() {
        let desc = rows_cases::descriptor(config.pdk);
        let tech = Tech::new(desc).expect("the PDK's rules");
        let envelope = q::envelope_of(config, &tech);
        let offsets: Vec<i64> = q::grid(last(config.pdk, envelope))
            .into_iter()
            .filter(|o| o % step == 0)
            .collect();
        let size = if config.cuts == q::Cuts::Conflicting {
            offsets.len()
        } else {
            CHUNK
        };
        for (c, chunk) in offsets.chunks(size).enumerate() {
            found.push(Unit {
                config: k,
                offsets: chunk.to_vec(),
                overlap: offsets.get((c + 1) * size).copied(),
            });
        }
    }
    found
}

/// One unit qualified: what failed, the offsets where no construction exists
/// (`no_construction`), the time of each step, the offsets drawn, the cells
/// checked by DRC and the transitions, each offset and the constructions
/// either side.
struct Qualified {
    failures: Vec<String>,
    infeasible: Vec<i64>,
    /// Seconds spent placing, lowering and finishing, over every offset.
    seconds: [f64; 3],
    drawn: usize,
    checked: usize,
    transitions: Vec<(i64, String, String)>,
}

fn qualified(prepared: &q::Prepared, unit: &Unit) -> Qualified {
    let config = &prepared.config;
    let envelope = prepared.envelope();
    let mut failures = Vec::new();
    let mut chosen: BTreeMap<i64, String> = BTreeMap::new();
    let mut libraries: BTreeMap<i64, Library> = BTreeMap::new();
    let mut infeasible: Vec<i64> = Vec::new();
    let mut seconds = [0.0_f64; 3];
    for &offset in unit.offsets.iter().chain(&unit.overlap) {
        let last = Some(offset) == unit.overlap;
        match prepared.at(offset) {
            Ok(finished) => {
                for (total, step) in seconds.iter_mut().zip(finished.seconds) {
                    *total += step;
                }
                if finished.placed_offset.abs() != offset {
                    failures.push(format!(
                        "{} at {offset} nm: the straps stand {} nm apart",
                        config.label(),
                        finished.placed_offset
                    ));
                }
                chosen.insert(offset, finished.chosen);
                libraries.insert(offset, finished.library);
            }
            // The next unit's first offset: its own unit reports it.
            Err(_) if last => {}
            Err(failure) if no_construction(config, chosen.is_empty(), &failure) => {
                infeasible.push(offset);
            }
            Err(failure) => failures.push(failure),
        }
    }
    // Both sides of the hand-off: a site within the envelope, the fallback
    // beyond it.
    for (offset, construction) in &chosen {
        let fallback = construction.starts_with("fallback ");
        if fallback == (*offset <= envelope) {
            failures.push(format!(
                "{} at {offset} nm: {construction}, where the envelope ends at {envelope} nm",
                config.label()
            ));
        }
    }
    let checked = checked_offsets(&chosen);
    for offset in &checked {
        let name = format!("qualification_{offset}");
        let found = violations(&prepared.tech, &libraries[offset], &name);
        if found != 0 {
            failures.push(format!(
                "{} at {offset} nm ({}): {found} mandatory DRC violations",
                config.label(),
                chosen[offset]
            ));
        }
    }
    Qualified {
        failures,
        infeasible,
        seconds,
        drawn: chosen.len(),
        checked: checked.len(),
        transitions: q::transitions(&chosen),
    }
}

#[test]
fn every_grid_point_draws_and_finishes_and_each_transition_passes_drc() {
    let pdk = pdk();
    let (index, total) = shard();
    // A coarser grid, by the variable QUALIFICATION_STEP, and a part of the
    // matrix, by QUALIFICATION_ONLY, parts of the configurations' labels
    // separated by "|", for a run by hand.
    let step: i64 = std::env::var("QUALIFICATION_STEP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let only = std::env::var("QUALIFICATION_ONLY").unwrap_or_default();
    let matrix: Vec<Config> = q::matrix(pdk)
        .into_iter()
        .filter(|c| only.split('|').any(|part| c.label().contains(part)))
        .collect();
    // Each shard's units a run of the matrix's, so that it prepares few
    // configurations.
    let all = units(&matrix, step);
    let (from, to) = (all.len() * index / total, all.len() * (index + 1) / total);
    let mut failures = Vec::new();
    let mut prepared: Option<q::Prepared> = None;
    for unit in &all[from..to] {
        let config = &matrix[unit.config];
        if prepared.as_ref().is_none_or(|p| p.config != *config) {
            prepared = Some(q::prepare(config));
        }
        let started = std::time::Instant::now();
        let found = qualified(prepared.as_ref().expect("prepared"), unit);
        for failure in &found.failures {
            eprintln!("{failure}");
        }
        let infeasible = match (found.infeasible.first(), found.infeasible.last()) {
            (Some(first), Some(last)) => format!(", no construction {first}..={last} nm"),
            _ => String::new(),
        };
        eprintln!(
            "{} {}..={} nm: {} offsets drawn{infeasible}, {} checked by DRC, {:.1} s (placing {:.1}, lowering {:.1}, finishing {:.1}); transitions {:?}",
            config.label(),
            unit.offsets[0],
            unit.offsets[unit.offsets.len() - 1],
            found.drawn,
            found.checked,
            started.elapsed().as_secs_f64(),
            found.seconds[0],
            found.seconds[1],
            found.seconds[2],
            found.transitions
        );
        failures.extend(found.failures);
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
