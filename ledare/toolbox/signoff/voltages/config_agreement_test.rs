// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `voltages` tool configuration (`ledare.VoltagesConfig`,
//! compiled from `<pdk>_voltages.txtpb` and filled in Rust by `fill_voltages`)
//! equal to the descriptor's `signoff.voltages` and to the sign-off table's
//! `table` answers set (filled by `answers.py`), until 2.18 drops the
//! descriptor's copy (proposals/pdk_packages.md, "Step 2's toolbox split",
//! 2.14).

use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::Pdk;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use voltages_config_rust_proto::ledare::VoltagesConfig;

fn read<M: Message + Default>(variable: &str) -> M {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("{path} doesn't decode: {e}"))
}

fn check_pdk(pdk: &str) {
    let prefix = pdk.to_uppercase();
    let descriptor: Pdk = read(&format!("{prefix}_DESCRIPTOR"));
    let table: SignoffAnswers = read(&format!("{prefix}_TABLE_ANSWERS"));
    let config: VoltagesConfig = read(&format!("{prefix}_VOLTAGES_CONFIG"));

    let expected_own = descriptor
        .signoff
        .as_option()
        .and_then(|s| s.voltages.as_option())
        .expect("descriptor carries signoff.voltages");
    assert_eq!(
        config.own.as_option(),
        Some(expected_own),
        "{pdk}: voltages tool config `own` differs from descriptor `signoff.voltages`"
    );

    let expected_answers = table
        .answers
        .as_option()
        .and_then(|a| a.voltages.as_option())
        .expect("table answers carry voltages");
    assert_eq!(
        config.answers.as_option(),
        Some(expected_answers),
        "{pdk}: voltages tool config `answers` differs from table answers `voltages`"
    );

    let expected_fills: Vec<&EstimatedFigure> = table
        .fills
        .iter()
        .filter(|f| f.hazard == "voltages")
        .collect();
    let actual_fills: Vec<&EstimatedFigure> = config.fills.iter().collect();
    assert_eq!(
        actual_fills, expected_fills,
        "{pdk}: voltages tool config `fills` differs from table answers `voltages` fills"
    );
}

#[test]
fn gf180mcu_d_voltages_config_agrees_with_descriptor_and_table() {
    check_pdk("gf180mcuD");
}

#[test]
fn sky130_a_voltages_config_agrees_with_descriptor_and_table() {
    check_pdk("sky130A");
}
