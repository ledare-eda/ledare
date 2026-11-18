//! That pdk_rust_proto decodes each PDK's descriptor, `<pdk>.binpb`, which
//! Python encoded in the build, with the types of units.proto from
//! units_rust_proto, and encodes it back to the same bytes.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use units_rust_proto::ledare::Voltage;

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
        // A field of units.proto's type, which units_rust_proto holds.
        let supply: &Voltage = core
            .nominal_supply
            .as_option()
            .unwrap_or_else(|| panic!("{name}'s core devices have no supply"));
        assert!(supply.volts.is_some_and(|volts| volts > 0.0), "{name}");
    }
}

#[test]
fn encodes_the_same_bytes() {
    for (name, bytes) in DESCRIPTORS {
        assert_eq!(decode(bytes).encode_to_vec(), bytes, "{name}");
    }
}
