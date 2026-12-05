// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `poly_currents` and `narrow_poly` tool configurations
//! (`ledare.PolyCurrentsConfig`, compiled from `<pdk>_{poly_currents,narrow_poly}.txtpb`
//! and `<pdk>_poly_resistance.txtpb` and filled in Rust by `fill_poly_currents`)
//! equal to its sign-off catalogue's fields (`poly_currents`, `narrow_poly`,
//! `poly_resistance`) and to the sign-off table's `table` answers set (filled
//! by `answers.py`), until 2.18 drops the catalogue's copies
//! (proposals/pdk_packages.md, "Step 2's toolbox split", 2.15).

use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use poly_currents_config_rust_proto::ledare::PolyCurrentsConfig;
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

fn check_pdk_hazard(pdk: &str, hazard: &str) {
    let prefix = pdk.to_uppercase();
    let hazard_upper = hazard.to_uppercase();
    let signoff: Signoff = read(&format!("{prefix}_SIGNOFF"));
    let table: SignoffAnswers = read(&format!("{prefix}_TABLE_ANSWERS"));
    let config: PolyCurrentsConfig = read(&format!("{prefix}_{hazard_upper}_CONFIG"));

    let expected_own = if hazard == "narrow_poly" {
        signoff.narrow_poly.as_option()
    } else {
        signoff.poly_currents.as_option()
    }
    .unwrap_or_else(|| panic!("{pdk} signoff catalogue carries {hazard}"));
    assert_eq!(
        config.own.as_option(),
        Some(expected_own),
        "{pdk}: {hazard} tool config `own` differs from signoff catalogue `{hazard}`"
    );

    let expected_resistance = signoff
        .poly_resistance
        .as_option()
        .unwrap_or_else(|| panic!("{pdk} signoff catalogue carries poly_resistance"));
    assert_eq!(
        config.poly_resistance.as_option(),
        Some(expected_resistance),
        "{pdk}: {hazard} tool config `poly_resistance` differs from signoff catalogue `poly_resistance`"
    );

    let table_answers = table
        .answers
        .as_option()
        .unwrap_or_else(|| panic!("{pdk} table answers carry Signoff"));
    let expected_answers = if hazard == "narrow_poly" {
        table_answers.narrow_poly.as_option()
    } else {
        table_answers.poly_currents.as_option()
    }
    .unwrap_or_else(|| panic!("{pdk} table answers carry {hazard}"));
    assert_eq!(
        config.answers.as_option(),
        Some(expected_answers),
        "{pdk}: {hazard} tool config `answers` differs from table answers `{hazard}`"
    );

    let expected_fills: Vec<&EstimatedFigure> =
        table.fills.iter().filter(|f| f.hazard == hazard).collect();
    let actual_fills: Vec<&EstimatedFigure> = config.fills.iter().collect();
    assert_eq!(
        actual_fills, expected_fills,
        "{pdk}: {hazard} tool config `fills` differs from table answers `{hazard}` fills"
    );
}

#[test]
fn gf180mcu_d_poly_currents_config_agrees_with_signoff_and_table() {
    check_pdk_hazard("gf180mcuD", "poly_currents");
}

#[test]
fn gf180mcu_d_narrow_poly_config_agrees_with_signoff_and_table() {
    check_pdk_hazard("gf180mcuD", "narrow_poly");
}

#[test]
fn sky130_a_poly_currents_config_agrees_with_signoff_and_table() {
    check_pdk_hazard("sky130A", "poly_currents");
}

#[test]
fn sky130_a_narrow_poly_config_agrees_with_signoff_and_table() {
    check_pdk_hazard("sky130A", "narrow_poly");
}
