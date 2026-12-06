// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ngspice_simulator_facts` (facts.bzl) of a configuration given as a
//! textproto, which the rule compiles first, and as its compiled binary:
//! the same facts, byte for byte, each of the configuration's.

use buffa::Message;
use simulator_facts_rust_proto::ledare::SimulatorFacts;

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let found =
        (runfiles.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(&found).unwrap_or_else(|error| panic!("{}: {error}", found.display()))
}

#[test]
fn a_textproto_and_its_binary_give_the_same_facts() {
    let of_text = runfile("TXTPB_FACTS");
    let of_binary = runfile("BINPB_FACTS");
    assert_eq!(of_text, of_binary);
    let facts = SimulatorFacts::decode_from_slice(&of_text).expect("facts");
    assert_eq!(facts.samples, 8);
    let corners: Vec<(&str, Vec<&str>)> = (facts.corners.iter())
        .map(|corner| {
            (
                corner.name.as_str(),
                corner.passive_corners.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(corners, vec![("ff", vec!["hh", "tt"]), ("tt", vec!["tt"])]);
    assert_eq!(facts.mismatch_cells, vec!["nfet", "mim", "ppoly"]);
    assert_eq!(facts.added.len(), 1);
    assert_eq!(facts.added[0].cell, "mim");
    let coefficient = facts.added[0]
        .coefficient
        .as_option()
        .expect("a coefficient");
    assert_eq!(
        (coefficient.value, coefficient.unit.as_deref()),
        (Some(1.0), Some("%*um"))
    );
}
