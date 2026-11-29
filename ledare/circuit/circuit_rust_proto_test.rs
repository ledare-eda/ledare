// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That circuit_rust_proto decodes testdata/inverter.txtpb, which Python
//! encoded in the build, and encodes it back to the same bytes.

use buffa::Message;
use circuit_rust_proto::ledare::{Device, Module, Package, Polarity, device, module};

const INVERTER: &[u8] = include_bytes!(env!("INVERTER"));

fn inverter() -> Package {
    Package::decode_from_slice(INVERTER).expect("the circuit decodes")
}

fn module<'a>(package: &'a Package, name: &str) -> &'a Module {
    package
        .modules
        .iter()
        .find(|module| module.name == name)
        .unwrap_or_else(|| panic!("the package has no module {name}"))
}

#[test]
fn decodes_the_modules() {
    let package = inverter();
    assert_eq!(package.top, "inverter_tb");
    let names: Vec<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["inverter", "inverter_tb"]);

    let inverter = module(&package, "inverter");
    assert_eq!(inverter.kind.as_known(), Some(module::Kind::MANUFACTURABLE));
    let ports: Vec<&str> = inverter.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ports, ["a", "y", "vdd", "vss"]);
}

#[test]
fn decodes_a_mosfet() {
    let package = inverter();
    let Some(module::Body::Netlist(netlist)) = &module(&package, "inverter").body else {
        panic!("the inverter has no netlist");
    };
    assert_eq!(netlist.nets, ["a", "vdd", "vss", "y"]);
    let mn: &Device = &netlist.devices[0];
    assert_eq!(mn.name, "MN");
    let Some(device::Kind::Mosfet(mosfet)) = &mn.kind else {
        panic!("MN is not a MOSFET");
    };
    assert_eq!(
        (
            mosfet.d.as_str(),
            mosfet.g.as_str(),
            mosfet.s.as_str(),
            mosfet.b.as_str()
        ),
        ("y", "a", "vss", "vss")
    );
    assert_eq!(mosfet.polarity.as_known(), Some(Polarity::NMOS));
    assert_eq!((mosfet.finger_width_nm, mosfet.length_nm), (420, 150));
    assert_eq!((mosfet.fingers, mosfet.multiplier), (1, 1));
}

#[test]
fn encodes_the_same_bytes() {
    assert_eq!(inverter().encode_to_vec(), INVERTER);
}
