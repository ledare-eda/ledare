// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what a capture holds: the unit of each quantity that the
//! ngspice simulator's listing holds, and the join of a capture's vectors
//! and cards by a simulation's bindings, both ways.

use std::collections::BTreeSet;

use index_rust_proto::ledare::sim::{Bindings, Bound};

use super::*;

/// A binding of `name` to `path`.
fn bound(name: &[&str], path: &[&str]) -> Bound {
    Bound {
        name: name.iter().map(|part| part.to_string()).collect(),
        path: path.iter().map(|part| part.to_string()).collect(),
        ..Default::default()
    }
}

/// `parts` as a path.
fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

#[test]
fn every_quantity_that_the_ngspice_listing_holds_has_one_unit() {
    // `m : id vgs ... , d : id vd gd cd , b : i v , ...`: each kind's words
    // after its colon.
    let mut words = BTreeSet::new();
    for kind in deck_words::LISTED.split(" , ") {
        let (_, listed) = kind.split_once(" : ").expect("a kind and its words");
        words.extend(listed.split(' '));
    }
    for word in &words {
        assert!(unit(word).is_some(), "{word} has no unit");
    }
    // Each word once, and none that the listing doesn't hold.
    let stated: BTreeSet<&str> = LISTED.iter().map(|quantity| quantity.word).collect();
    assert_eq!(stated.len(), LISTED.len());
    assert_eq!(stated, words);
    assert_eq!(unit("vdsat"), Some("V"));
    assert_eq!(unit("gm"), Some("S"));
    assert_eq!(unit("cgg"), Some("F"));
    assert_eq!(unit("i"), Some("A"));
    assert_eq!(unit("w"), None);
}

#[test]
fn a_join_names_a_captures_nets_and_sources_both_ways() {
    // The testbench's own net and source, a net inside the DUT, a net
    // inside an instance of the DUT after layout, by the extraction's node,
    // and a driver's net, which isn't the DUT's.
    let bindings = Bindings {
        nets: vec![bound(&["out"], &["out"])],
        part_nets: vec![
            bound(&["DUT", "tail"], &["DUT", "tail"]),
            bound(&["DUT", "X1", "mid"], &["DUT", "XX1.mid"]),
            bound(&["BUF", "n"], &["BUF", "n"]),
        ],
        sources: vec![bound(&["VDD"], &["VDD"])],
        ..Default::default()
    };
    let join = Join::of(&bindings, "DUT").expect("the join");
    let node = sim_label::label("voltage", &path(&["DUT", "XX1.mid"])).expect("a label");
    assert_eq!(join.net("v(out)"), Some(path(&["out"]).as_slice()));
    assert_eq!(
        join.net(&node),
        Some(path(&["DUT", "X1", "mid"]).as_slice())
    );
    assert_eq!(join.net("v(BUF.n)"), None);
    assert_eq!(join.source("i(VDD)"), Some("VDD"));
    assert_eq!(join.net_label(&path(&["DUT", "tail"])), Some("v(DUT.tail)"));
    assert_eq!(
        join.net_label(&path(&["DUT", "X1", "mid"])),
        Some(node.as_str())
    );
    assert_eq!(join.net_label(&path(&["BUF", "n"])), None);
    assert_eq!(join.net_label(&path(&["DUT", "nowhere"])), None);
    assert_eq!(join.source_label("VDD"), Some("i(VDD)"));
    assert_eq!(join.source_label("VSS"), None);
}

#[test]
fn a_listed_card_is_named_by_the_schematic_device_that_it_is() {
    // Before layout the DUT's own M1 and a device of its instance X1; after
    // layout two cards of M6, by the places that name them; a card of the
    // DUT that no binding names, and one outside the DUT.
    let bindings = Bindings {
        parts: vec![
            bound(&["DUT", "M1"], &["DUT", "M1"]),
            bound(&["DUT", "X1", "MN"], &["DUT", "X1", "MN"]),
            bound(&["DUT", "M6"], &["DUT", "X7"]),
            bound(&["DUT", "M6"], &["DUT", "X0"]),
        ],
        ..Default::default()
    };
    let join = Join::of(&bindings, "DUT").expect("the join");
    assert_eq!(
        join.device_of(&path(&["DUT", "M1"])),
        Some("M1".to_string())
    );
    assert_eq!(
        join.device_of(&path(&["DUT", "X1", "MN"])),
        Some("X1/MN".to_string())
    );
    assert_eq!(
        join.device_of(&path(&["DUT", "X7"])),
        Some("M6".to_string())
    );
    assert_eq!(
        join.device_of(&path(&["DUT", "X0"])),
        Some("M6".to_string())
    );
    assert_eq!(join.part_of(&path(&["DUT", "X9"])), Some(Err(())));
    assert_eq!(join.device_of(&path(&["DUT", "X9"])), None);
    assert_eq!(join.part_of(&path(&["VDD"])), None);
    assert_eq!(join.device_of(&path(&["VDD"])), None);
}
