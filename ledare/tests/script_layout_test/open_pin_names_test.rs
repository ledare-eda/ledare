// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The flat extraction of `open_pin` that its build wrote on each PDK, its
//! child's pin outn left open with `no_connect()`: the extraction names its
//! nets as the schematic does, with no naming problem, and the open port's
//! net, which the parent draws nothing of, is XA.outn, on the child's
//! transistors (decisions/signoff.md, "A parent's net that the parent's cell
//! doesn't label is named at its blocks' pins on it").

use buffa::Message;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::card;

/// The extraction of the PDK whose environment variable, its name in upper
/// case, holds its rlocation path.
fn extraction(pdk: &str) -> Extraction {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(pdk).expect("the extraction's rlocation path");
    let file =
        (runfiles.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the extraction's bytes");
    Extraction::decode_from_slice(&bytes).expect("the extraction decodes")
}

#[test]
fn the_open_ports_net_is_named_as_the_schematic_names_it() {
    for pdk in ["GF180MCUD", "SKY130A"] {
        let found = extraction(pdk);
        assert_eq!(found.naming_problem, "", "{pdk}");
        // A device's terminal is on the net, or on a node of its resistor
        // network, XA.outn.t1.
        let on_it = (found.cards.iter())
            .filter_map(|c| match &c.element {
                Some(card::Element::Device(device)) => Some(&device.nets),
                _ => None,
            })
            .flatten()
            .filter(|net| *net == "XA.outn" || net.starts_with("XA.outn."))
            .count();
        assert!(on_it > 0, "{pdk}: no device is on XA.outn");
    }
}
