// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's `resistor_currents` and `preferred_resistor_currents` tool
//! configurations (`ledare.ResistorCurrents`) equal to its sign-off catalogue's
//! fields until 2.18 drops the catalogue's copy (proposals/pdk_packages.md,
//! "Step 2's toolbox split", 2.15).

use buffa::Message;
use signoff_rust_proto::ledare::{ResistorCurrents, Signoff};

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
fn gf180mcu_d_resistor_currents_config_agrees_with_signoff() {
    let signoff: Signoff = read("GF180MCUD_SIGNOFF");
    let config: ResistorCurrents = read("GF180MCUD_RESISTOR_CURRENTS_CONFIG");
    let expected = signoff
        .resistor_currents
        .as_option()
        .expect("gf180mcuD signoff catalogue carries resistor_currents");
    assert_eq!(
        &config, expected,
        "gf180mcuD: resistor_currents tool config differs from signoff catalogue `resistor_currents`"
    );
}

#[test]
fn sky130_a_resistor_currents_config_agrees_with_signoff() {
    let signoff: Signoff = read("SKY130A_SIGNOFF");
    let config: ResistorCurrents = read("SKY130A_RESISTOR_CURRENTS_CONFIG");
    let expected = signoff
        .resistor_currents
        .as_option()
        .expect("sky130A signoff catalogue carries resistor_currents");
    assert_eq!(
        &config, expected,
        "sky130A: resistor_currents tool config differs from signoff catalogue `resistor_currents`"
    );
}

#[test]
fn sky130_a_preferred_resistor_currents_config_agrees_with_signoff() {
    let signoff: Signoff = read("SKY130A_SIGNOFF");
    let config: ResistorCurrents = read("SKY130A_PREFERRED_RESISTOR_CURRENTS_CONFIG");
    let expected = signoff
        .preferred_resistor_currents
        .as_option()
        .expect("sky130A signoff catalogue carries preferred_resistor_currents");
    assert_eq!(
        &config, expected,
        "sky130A: preferred_resistor_currents tool config differs from signoff catalogue `preferred_resistor_currents`"
    );
}
