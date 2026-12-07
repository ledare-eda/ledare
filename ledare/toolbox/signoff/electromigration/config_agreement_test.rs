// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `electromigration` tool configuration to its descriptor
//! (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.16; "What stays
//! in the descriptor"): its own limits, `<pdk>_electromigration.txtpb`
//! compiled, are the descriptor's `signoff.electromigration`, which the
//! pool's planning reads and a pool's identity hashes, so that the descriptor
//! keeps them; and the filled configuration of a block that takes every
//! planned estimate keeps them as its own.

use buffa::Message;
use electromigration_config_rust_proto::ledare::ElectromigrationConfig;
use pdk_rust_proto::ledare::{Electromigration, Pdk};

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
    assert_eq!(
        filled.own.as_option(),
        Some(&own),
        "{pdk}: the filled configuration's own"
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
