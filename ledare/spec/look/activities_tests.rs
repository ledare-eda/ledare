// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An activity's query's calls (activities.rs), of entries as the
//! electromigration pool's first round publishes them: each condition of
//! the use by its place, its stored entry's condition as simulated, chosen
//! by `where` on the axes that each branch names and refused where a
//! condition of a branch matches none; a term found by what its stored
//! entry publishes of its path, a net's or a terminal's by its word; and
//! `<name>_plan`'s listing of them.

use buffa::MessageField;
use entries_rust_proto::ledare::ElectromigrationEntries;
use entries_rust_proto::ledare::electromigration_entries::{
    Activity, At, Condition, Mean, Path, Sources, Stored, mean, path,
};
use reference_kinds::Kind;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_format::read_look;
use spec_report_rust_proto::ledare::{Pex, pex::Level};
use spec_runner::compile::{Analysis, Simulation, analysis};

use crate::activities::{Published, chosen_activities, listing, published, unpublished};
use crate::round::Round;
use crate::terms::Term;
use crate::tests::{messages, pdk};

/// A condition of the use, as the pool publishes it.
fn condition(corner: &str, passive: &str, supply: f64) -> Condition {
    Condition {
        corner: corner.to_string(),
        passive_corner: passive.to_string(),
        temperature_c: 125.0,
        supply_scale: supply,
        vdd: 1.8 * supply,
        described: format!("{corner}, {passive}, {supply}"),
        ..Default::default()
    }
}

/// What the pool publishes of activity `swing` at each condition of a use of
/// corners tt and ff, passive corners tt and ll, and supplies 0.9 and 1.1,
/// at 125 degC, in the use's order, each corner and supply's two passive
/// corners one stored entry, `bench/<k>`, the first passive corner's; each
/// stored entry with a net inside the block, the ground, and M1's drain,
/// both a net and a terminal.
fn entries() -> ElectromigrationEntries {
    let mut conditions = Vec::new();
    let mut stored = Vec::new();
    for (c, corner) in ["tt", "ff"].iter().enumerate() {
        for passive in ["tt", "ll"] {
            for (s, supply) in [0.9, 1.1].iter().enumerate() {
                let k = 2 * c + s;
                conditions.push(At {
                    logical: format!("bench/{}", conditions.len()),
                    condition: MessageField::some(condition(corner, passive, *supply)),
                    stored: format!("bench/{k}"),
                    ..Default::default()
                });
                if passive == "tt" {
                    stored.push(Stored {
                        id: format!("bench/{k}"),
                        activity: "swing".to_string(),
                        condition: MessageField::some(condition(corner, passive, *supply)),
                        paths: vec![
                            net("DUT/M1.d", "DUT.M1.d"),
                            net("DUT/tail", "DUT.tail"),
                            net("DUT/vss", "gnd"),
                            Path {
                                path: "DUT/M1.d".to_string(),
                                vector: Some(path::Vector::Source("VMETERED0_d".to_string())),
                                ..Default::default()
                            },
                            reading("DUT/M1.d", "DUT.M1.d"),
                            reading("DUT/M1.g", "DUT.inp"),
                            reading("DUT/M1.s", "gnd"),
                        ],
                        ..Default::default()
                    });
                }
            }
        }
    }
    stored.sort_by(|a, b| a.id.cmp(&b.id));
    ElectromigrationEntries {
        activities: vec![Activity {
            name: "swing".to_string(),
            conditions,
            ..Default::default()
        }],
        stored,
        ..Default::default()
    }
}

fn net(path: &str, net: &str) -> Path {
    Path {
        path: path.to_string(),
        vector: Some(path::Vector::Net(net.to_string())),
        ..Default::default()
    }
}

/// The voltage at a terminal or a port of `path`, of the net `net` that it is
/// on.
fn reading(path: &str, net: &str) -> Path {
    Path {
        path: path.to_string(),
        vector: Some(path::Vector::Reading(net.to_string())),
        ..Default::default()
    }
}

/// A look of one query of `activity`, of `keywords`.
fn look(activity: &str, keywords: &str) -> String {
    format!("look(queries = {{\"q\": query(activity = \"{activity}\"{keywords})}})\n")
}

/// Each call's id, its written and simulated passive corners and its
/// stored entry, of `look`'s one query; and the faults.
type Found = Vec<(String, String, String, String)>;

fn chosen(look: &str) -> (Found, Vec<String>) {
    let look = read_look(look).expect("the look reads");
    let (chosen, faults) = chosen_activities(&look, &entries(), &pdk());
    let found = chosen
        .iter()
        .flat_map(|asked| asked.calls.iter())
        .map(|call| {
            (
                call.id.clone(),
                call.written.passive_corner.clone(),
                call.simulated.passive_corner.clone(),
                call.stored.clone(),
            )
        })
        .collect();
    (found, messages(faults))
}

fn ids(found: &Found) -> Vec<&str> {
    found.iter().map(|(id, ..)| id.as_str()).collect()
}

#[test]
fn an_activitys_calls_are_its_conditions_by_their_place_in_the_pool() {
    let (found, faults) = chosen(&look("swing", ""));
    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(
        ids(&found),
        (0..8).map(|k| format!("swing/{k}")).collect::<Vec<_>>()
    );
    // A condition of passive corner ll is simulated by its stored entry, of
    // passive corner tt, which it shares with the condition of tt.
    let row = |id: &str, written: &str, simulated: &str, stored: &str| {
        (
            id.to_string(),
            written.to_string(),
            simulated.to_string(),
            stored.to_string(),
        )
    };
    assert_eq!(found[0], row("swing/0", "tt", "tt", "bench/0"));
    assert_eq!(found[2], row("swing/2", "ll", "tt", "bench/0"));
    assert_eq!(found[7], row("swing/7", "ll", "tt", "bench/3"));
}

#[test]
fn where_chooses_on_the_axes_that_each_branch_names() {
    let (found, faults) = chosen(&look("swing", ", where = corners(\"ff\")"));
    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(ids(&found), ["swing/4", "swing/5", "swing/6", "swing/7"]);
    let (found, _) = chosen(&look(
        "swing",
        ", where = corners(\"ff\") * passive_corners(\"ll\")",
    ));
    assert_eq!(ids(&found), ["swing/6", "swing/7"]);
    // Each product of a sum by its own axes: each call at ff, and each at a
    // supply of 0.9, of any corner.
    let (found, _) = chosen(&look("swing", ", where = corners(\"ff\") + supplies(0.9)"));
    assert_eq!(
        ids(&found),
        [
            "swing/0", "swing/2", "swing/4", "swing/5", "swing/6", "swing/7"
        ]
    );
    // The use's temperature, as it is written.
    let (found, _) = chosen(&look("swing", ", where = temperatures(125)"));
    assert_eq!(found.len(), 8);
}

#[test]
fn a_condition_of_where_that_matches_no_call_is_refused() {
    let (found, faults) = chosen(&look(
        "swing",
        ", where = corners(\"ss\") + temperatures(27)",
    ));
    assert!(found.is_empty());
    assert_eq!(
        faults,
        [
            "query q's where chooses corner ss, at which activity swing has no call: its calls are at its block's use's conditions, corners tt and ff, and a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
            "query q's where chooses 27 degC, at which activity swing has no call: its calls are at its block's use's conditions, temperature 125 degC, and a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
        ]
    );
    // An activity that the pool plans at no condition has no call.
    let (found, faults) = chosen(&look("idle", ""));
    assert!(found.is_empty());
    assert_eq!(
        faults,
        [
            "query q: the electromigration pool plans activity idle at no condition, as the block's use can't be held to its PDK's limits, which its electromigration report says"
        ]
    );
}

fn term(word: &'static str, kind: Kind, name: &str) -> Term {
    Term {
        word,
        kind,
        name: name.to_string(),
    }
}

#[test]
fn a_term_inside_the_block_is_what_its_stored_entry_publishes_of_its_path() {
    let entries = entries();
    let entry = &entries.stored[0];
    // M1's drain names a net and a terminal, and the voltage at the pin is of
    // the net that it is on, as its current is the terminal's
    // (proposals/done/names_and_terminals.md, "In a look").
    assert_eq!(
        published(entry, &term("v", Kind::Terminal, "DUT/M1.d")),
        Some(Published::Net("DUT.M1.d"))
    );
    assert_eq!(
        published(entry, &term("v", Kind::Terminal, "DUT/M1.g")),
        Some(Published::Net("DUT.inp"))
    );
    assert_eq!(
        published(entry, &term("v", Kind::Terminal, "DUT/M1.s")),
        Some(Published::Net("gnd"))
    );
    // Of a pin, a net's path alone isn't read, nor a reading's of a net's: a
    // body, which the entry publishes no reading of, is refused.
    let mut nets_alone = entry.clone();
    nets_alone
        .paths
        .retain(|found| !matches!(found.vector, Some(path::Vector::Reading(_))));
    assert_eq!(
        published(&nets_alone, &term("v", Kind::Terminal, "DUT/M1.d")),
        None
    );
    assert_eq!(
        published(entry, &term("v", Kind::Terminal, "DUT/M1.b")),
        None
    );
    assert_eq!(
        unpublished(entry, &term("v", Kind::Terminal, "DUT/M1.b")),
        "activity swing's stored entry bench/0 publishes no v(DUT/M1.b): of a path inside the block, the electromigration pool publishes the voltage at each terminal of each device of the block but a body, as v(term(\"DUT/M1.g\")), and at each port of each instance inside it that is on a net, as v(port(\"DUT/X1.out\")), each the net that it is on"
    );
    assert_eq!(
        published(entry, &term("i", Kind::Terminal, "DUT/M1.d")),
        Some(Published::Source("VMETERED0_d"))
    );
    assert_eq!(
        published(entry, &term("v", Kind::Net, "DUT/vss")),
        Some(Published::Net("gnd"))
    );
    assert_eq!(
        published(entry, &term("i", Kind::Terminal, "DUT/tail")),
        None
    );
    assert_eq!(
        unpublished(entry, &term("i", Kind::Terminal, "DUT/tail")),
        "activity swing's stored entry bench/0 publishes no i(DUT/tail): of a path inside the block, the electromigration pool publishes the current into each metered device's terminal, the device by its path and the terminal as a reference is written, as i(term(\"DUT/M1.d\")) (every device for a laid-out block, or PDK resistors alone for a layout-less target's circuit-only pool; query the test's measure with simulate for unmetered devices)"
    );
    assert_eq!(published(entry, &term("v", Kind::Net, "DUT/far")), None);
    assert_eq!(
        unpublished(entry, &term("v", Kind::Net, "DUT/far")),
        "activity swing's stored entry bench/0 publishes no v(DUT/far): of a path inside the block, the electromigration pool publishes a net that the block's devices connect, by the path of the module that holds it, as v(net(\"DUT/X1/mid\")), where a port of an instance inside the block is the net that it is on"
    );
}

#[test]
fn the_plan_lists_each_call_with_its_stored_entry_and_its_simulation() {
    let look = read_look(&look("swing", ", where = corners(\"ff\") * supplies(1.1)"))
        .expect("the look reads");
    let (chosen, faults) = chosen_activities(&look, &entries(), &pdk());
    assert!(faults.is_empty(), "{faults:?}");
    let quantity = |value: f64| {
        MessageField::some(quantity_rust_proto::ledare::Quantity {
            value: Some(value),
            unit: Some("s".to_string()),
            ..Default::default()
        })
    };
    let transient = Simulation {
        analyses: vec![Analysis {
            kind: Some(analysis::Kind::Tran(Box::new(spec_runner::compile::Tran {
                stop: quantity(4e-9),
                step: quantity(1e-12),
                read_from: quantity(2e-9),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let simulations = StageSimulations {
        simulations: (0..4)
            .map(|k| StageSimulation {
                invocation: format!("bench/{k}"),
                simulation: MessageField::some(transient.clone()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    assert_eq!(
        listing(&chosen, &entries(), &Round::of(&simulations)),
        "query q: activity swing, the electromigration pool of the schematic-level circuit, 2 calls
  call swing/5
    as written: corner ff, passive corner tt, 125 degC, supply 1.1 of the nominal
    as simulated: corner ff, passive corner tt, 125 degC, supply 1.1 of the nominal
    stored entry: bench/3, which swing/7 shares
    stage 0: 1 simulation
      simulation 0: tran to 4e-09 s in steps of 1e-12 s, read from 2e-09 s
  call swing/7
    as written: corner ff, passive corner ll, 125 degC, supply 1.1 of the nominal
    as simulated: corner ff, passive corner tt, 125 degC, supply 1.1 of the nominal
    stored entry: bench/3, which swing/5 shares
    stage 0: 1 simulation
      simulation 0: tran to 4e-09 s in steps of 1e-12 s, read from 2e-09 s
"
    );
    // Of a block with a layout, the pool's netlist, and how much of its wiring
    // it has.
    let extracted = ElectromigrationEntries {
        extracted: true,
        pex: MessageField::some(Pex {
            stated: Level::REDUCED.into(),
            used: Level::REDUCED.into(),
            extracted_nodes: 176,
            simulated_nodes: 35,
            ..Default::default()
        }),
        ..entries()
    };
    let listed = listing(&chosen, &extracted, &Round::of(&simulations));
    assert_eq!(
        listed.lines().take(2).collect::<Vec<_>>(),
        [
            "the electromigration pool's extracted netlist: extracted wiring reduced, from 176 nodes to 35",
            "query q: activity swing, the electromigration pool of the extracted netlist, 2 calls",
        ]
    );
}

/// Of an extraction, an entry publishes the current into a terminal as the sum
/// of its units' sources, and the voltage at a terminal or a port as the mean of
/// nets, each read by its word.
#[test]
fn a_terminal_of_an_extraction_is_its_units() {
    let each = ["VMETERED0_s".to_string(), "VMETERED1_s".to_string()];
    let terms = [("DUT.mid", 0.5), ("DUT.mid.s1", 0.5)].map(|(net, weight)| mean::Term {
        net: net.to_string(),
        weight,
        ..Default::default()
    });
    let path = |vector| Path {
        path: "DUT/M1.s".to_string(),
        vector: Some(vector),
        ..Default::default()
    };
    let entry = Stored {
        paths: vec![
            path(path::Vector::Sources(Box::new(Sources {
                sources: each.to_vec(),
                ..Default::default()
            }))),
            path(path::Vector::Mean(Box::new(Mean {
                terms: terms.to_vec(),
                ..Default::default()
            }))),
        ],
        ..Default::default()
    };
    assert_eq!(
        published(&entry, &term("i", Kind::Terminal, "DUT/M1.s")),
        Some(Published::Sources(&each))
    );
    assert_eq!(
        published(&entry, &term("v", Kind::Terminal, "DUT/M1.s")),
        Some(Published::Mean(&terms))
    );
    assert_eq!(published(&entry, &term("v", Kind::Net, "DUT/M1.s")), None);
}
