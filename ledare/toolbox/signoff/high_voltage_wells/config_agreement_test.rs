// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds sky130A's `high_voltage_wells` tool configuration
//! (`ledare.HighVoltageWells`) equal to its sign-off catalogue's
//! `high_voltage_wells` field until 2.18 drops the catalogue's copy
//! (proposals/pdk_packages.md, "Step 2's toolbox split", 2.14).

use buffa::Message;
use signoff_rust_proto::ledare::{HighVoltageWells, Signoff};

fn read<M: Message + Default>(variable: &str) -> M {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("{path} doesn't decode: {e}"))
}

#[test]
fn sky130_a_high_voltage_wells_config_agrees_with_signoff() {
    let signoff: Signoff = read("SKY130A_SIGNOFF");
    let config: HighVoltageWells = read("SKY130A_HIGH_VOLTAGE_WELLS_CONFIG");
    let expected = signoff
        .high_voltage_wells
        .as_option()
        .expect("sky130A signoff catalogue carries high_voltage_wells");
    assert_eq!(
        &config, expected,
        "sky130A: high_voltage_wells tool config differs from signoff catalogue `high_voltage_wells`"
    );
}
