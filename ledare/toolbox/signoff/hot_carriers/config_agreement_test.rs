// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `hot_carriers` tool configuration
//! (`ledare.HotCarriersConfig`) to its sign-off catalogue until 2.18 drops
//! the catalogue's copy (proposals/pdk_packages.md, "Step 2's toolbox
//! split", 2.16): its own answer the catalogue's `hot_carriers`, and its
//! answer filled from the PDK package's estimates, with each fill's record,
//! the table's answers set's of the hazard, which every estimate of a
//! check's figures fills.

use buffa::Message;
use hot_carriers_config_rust_proto::ledare::HotCarriersConfig;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_rust_proto::ledare::Signoff;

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
    let signoff: Signoff = read(&format!("{prefix}_SIGNOFF"));
    let table: SignoffAnswers = read(&format!("{prefix}_TABLE_ANSWERS"));
    let config: HotCarriersConfig = read(&format!("{prefix}_CONFIG"));
    assert_eq!(
        config.own.as_option(),
        signoff.hot_carriers.as_option(),
        "{pdk}: the hot carriers tool's own answer differs from the catalogue's `hot_carriers`"
    );
    assert_eq!(
        config.answers.as_option(),
        table
            .answers
            .as_option()
            .and_then(|a| a.hot_carriers.as_option()),
        "{pdk}: the hot carriers tool's filled answer differs from the table's"
    );
    let fills: Vec<_> = table
        .fills
        .iter()
        .filter(|fill| fill.hazard == "hot_carriers")
        .cloned()
        .collect();
    assert_eq!(
        config.fills, fills,
        "{pdk}: the hot carriers tool's fills differ from the table's of the hazard"
    );
    assert!(
        !fills.is_empty(),
        "{pdk}: Ledare's estimates fill the hazard"
    );
}

#[test]
fn gf180mcu_d_hot_carriers_config_agrees_with_its_catalogue() {
    agrees("gf180mcuD");
}

#[test]
fn sky130_a_hot_carriers_config_agrees_with_its_catalogue() {
    agrees("sky130A");
}
