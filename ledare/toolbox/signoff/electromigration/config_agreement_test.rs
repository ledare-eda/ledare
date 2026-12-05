// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `electromigration` tool configuration to its descriptor
//! and its catalogue until 2.18 drops the descriptor's copy
//! (proposals/pdk_packages.md, "Step 2's toolbox split", 2.16): its own
//! limits, `<pdk>_electromigration.txtpb` compiled, the descriptor's
//! `signoff.electromigration`, which a pool's identity hashes, so that it
//! keeps them; and the limits as the tool's filler fills them for a block
//! that takes every planned estimate, with each fill's record, the table's
//! answers set's of the hazard, which every estimate fills.

use buffa::Message;
use electromigration_config_rust_proto::ledare::ElectromigrationConfig;
use pdk_rust_proto::ledare::{Electromigration, Pdk};
use signoff_answers_rust_proto::ledare::SignoffAnswers;

fn read<M: Message + Default>(variable: &str) -> M {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("{path} doesn't decode: {e}"))
}

fn agrees(pdk: &str) {
    let prefix = pdk.to_uppercase();
    let descriptor: Pdk = read(&format!("{prefix}_DESCRIPTOR"));
    let own: Electromigration = read(&format!("{prefix}_TOOL_CONFIG"));
    assert_eq!(
        Some(&own),
        descriptor
            .signoff
            .as_option()
            .and_then(|s| s.electromigration.as_option()),
        "{pdk}: the electromigration tool's limits differ from the descriptor's \
         `signoff.electromigration`"
    );
    let filled: ElectromigrationConfig = read(&format!("{prefix}_FILLED_CONFIG"));
    let table: SignoffAnswers = read(&format!("{prefix}_TABLE_ANSWERS"));
    assert_eq!(
        filled.own.as_option(),
        Some(&own),
        "{pdk}: the filled configuration's own"
    );
    assert_eq!(
        filled.answers.as_option(),
        table
            .answers
            .as_option()
            .and_then(|a| a.electromigration.as_option()),
        "{pdk}: the electromigration limits as the filler fills them differ from the table's"
    );
    let fills: Vec<_> = table
        .fills
        .iter()
        .filter(|fill| fill.hazard == "electromigration")
        .cloned()
        .collect();
    assert_eq!(
        filled.fills, fills,
        "{pdk}: the electromigration fills differ from the table's of the hazard"
    );
}

#[test]
fn gf180mcu_d_electromigration_config_agrees_with_its_descriptor() {
    agrees("gf180mcuD");
}

#[test]
fn sky130_a_electromigration_config_agrees_with_its_descriptor() {
    agrees("sky130A");
}
