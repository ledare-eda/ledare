// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage check's crate on what the build writes of Python
//! (proposals/done/layout_in_rust.md, step 16j): the junctions that a block's
//! modules state forward-biased, each by the check's item, a placed block's
//! by its instance's path, of the circuit as the schematic builds it
//! (voltages_fixtures.py's `stating`), which the test holds the findings
//! to; and the crate's constants Python's (voltages_constants.py), so that
//! an edit of either side fails here, as the binding's test held them
//! before the binding went: the simulator's tolerances, the figures that
//! the supply bounds, the PDK's devices, and the fields of the voltage
//! figures that its quantities hold, every one of them.

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use python_constants_rust_proto::ledare::PythonConstants;
use signoff_fixtures::{bytes, circuit};
use signoff_voltages::{
    DEVICES, MOSFET, PASSIVE, STATIC_RELTOL, SUPPLY_BOUNDED, TRANSIENT_RELTOL, VNTOL,
    forward_biased,
};

const PACKAGE: &str = "ledare/toolbox/signoff/voltages";
const CONSTANTS_PACKAGE: &str = "ledare/signoff/voltages";

fn constants() -> PythonConstants {
    PythonConstants::decode_from_slice(&bytes(CONSTANTS_PACKAGE, "python_constants.binpb"))
        .expect("Python's constants decode")
}

#[test]
fn statements_by_their_items() {
    let found = forward_biased(&circuit(PACKAGE, "stating_gf180mcuD")).expect("statements");
    let found: BTreeMap<String, String> = found
        .iter()
        .map(|(item, why)| (item.clone(), why.clone()))
        .collect();
    let expected: BTreeMap<String, String> = [
        ("M1: forward V_DB", "the parent's"),
        ("X1:M3: forward V_SB", "the child's"),
    ]
    .map(|(item, why)| (item.to_string(), why.to_string()))
    .into();
    assert_eq!(found, expected);
}

#[test]
fn the_crates_constants_are_pythons() {
    let python = constants();
    assert_eq!(STATIC_RELTOL.to_bits(), python.static_reltol.to_bits());
    assert_eq!(
        TRANSIENT_RELTOL.to_bits(),
        python.transient_reltol.to_bits()
    );
    assert_eq!(VNTOL.to_bits(), python.vntol.to_bits());
    assert_eq!(SUPPLY_BOUNDED.as_slice(), python.supply_bounded.as_slice());
    assert_eq!(
        DEVICES.map(|kind| kind.name()).as_slice(),
        python.devices.as_slice()
    );
}

#[test]
fn the_quantities_hold_every_figure() {
    // The check puts each quantity beyond its figure only where its
    // quantities hold every figure that a descriptor can give, of a
    // MOSFET's polarity and of a passive.
    let python = constants();
    let held: BTreeSet<&str> = MOSFET.iter().map(|(_, field)| *field).collect();
    let fields: BTreeSet<&str> = python.terminal_fields.iter().map(String::as_str).collect();
    assert_eq!(held, fields);
    let held: BTreeSet<&str> = PASSIVE.iter().map(|(_, field)| *field).collect();
    let fields: BTreeSet<&str> = python.passive_fields.iter().map(String::as_str).collect();
    assert_eq!(held, fields);
}
