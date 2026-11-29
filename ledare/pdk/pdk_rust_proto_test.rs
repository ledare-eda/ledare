// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That pdk_rust_proto decodes each PDK's descriptor, `<pdk>.binpb`, which
//! `//tools/proto:binary_proto` encoded in the build, with quantity.proto's
//! `Quantity` from quantity_rust_proto, and encodes it back to the same bytes.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;

/// Each PDK's name and its descriptor's bytes.
const DESCRIPTORS: [(&str, &[u8]); 2] = [
    ("gf180mcuD", include_bytes!(env!("GF180MCUD"))),
    ("sky130A", include_bytes!(env!("SKY130A"))),
];

fn decode(bytes: &[u8]) -> Pdk {
    Pdk::decode_from_slice(bytes).expect("the descriptor decodes")
}

#[test]
fn decodes_each_descriptor() {
    for (name, bytes) in DESCRIPTORS {
        let pdk = decode(bytes);
        assert_eq!(pdk.name, name);
        assert_eq!(pdk.grid_nm, 5, "{name}");
        let core = pdk
            .device_classes
            .iter()
            .find(|class| class.name == "core")
            .unwrap_or_else(|| panic!("{name} has no core devices"));
        // A field of quantity.proto's type, which quantity_rust_proto
        // holds, read through the crate `quantity`.
        let supply: &Quantity = core
            .nominal_supply
            .as_option()
            .unwrap_or_else(|| panic!("{name}'s core devices have no supply"));
        let volts = quantity::value_in(supply, "V").expect("a supply in volts");
        assert!(volts > 0.0, "{name}");
    }
}

#[test]
fn encodes_the_same_bytes() {
    for (name, bytes) in DESCRIPTORS {
        assert_eq!(decode(bytes).encode_to_vec(), bytes, "{name}");
    }
}
