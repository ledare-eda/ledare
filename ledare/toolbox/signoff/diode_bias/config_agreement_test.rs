// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `diode_bias` tool configuration (`[DiodeBias,
//! VoltagesConfig]`) equal to its sign-off catalogue's `diode_bias` field and
//! to its `voltages` tool's configuration until 2.18 drops the catalogue's
//! copy (proposals/pdk_packages.md, "Step 2's toolbox split", 2.14).

use buffa::Message;
use signoff_rust_proto::ledare::{DiodeBias, Signoff};

fn read_bytes(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"))
}

fn check_pdk(pdk: &str) {
    let prefix = pdk.to_uppercase();
    let signoff = Signoff::decode_from_slice(&read_bytes(&format!("{prefix}_SIGNOFF")))
        .expect("signoff catalogue decodes");
    let diode_bias =
        DiodeBias::decode_from_slice(&read_bytes(&format!("{prefix}_DIODE_BIAS_CONFIG")))
            .expect("diode_bias config decodes");
    let expected = signoff
        .diode_bias
        .as_option()
        .expect("signoff catalogue carries diode_bias");
    assert_eq!(
        &diode_bias, expected,
        "{pdk}: diode_bias tool config[0] differs from signoff catalogue `diode_bias`"
    );

    let diode_voltages = read_bytes(&format!("{prefix}_DIODE_VOLTAGES_CONFIG"));
    let voltages = read_bytes(&format!("{prefix}_VOLTAGES_CONFIG"));
    assert_eq!(
        diode_voltages, voltages,
        "{pdk}: diode_bias tool config[1] differs from voltages tool config[0]"
    );
}

#[test]
fn gf180mcu_d_diode_bias_config_agrees_with_signoff_and_voltages() {
    check_pdk("gf180mcuD");
}

#[test]
fn sky130_a_diode_bias_config_agrees_with_signoff_and_voltages() {
    check_pdk("sky130A");
}
