// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{Mosfet, PdkResistor, Polarity};
use pdk_rust_proto::ledare as descriptors;

/// A PDK of a 5 nm grid with the class `core` and the resistor class
/// `poly`.
fn pdk() -> Pdk {
    let cell = |cell: &str| descriptors::MosfetCell {
        cell: cell.to_string(),
        min_length_nm: 150,
        min_finger_width_nm: 420,
        ..Default::default()
    };
    Pdk::new(descriptors::Pdk {
        name: "test".to_string(),
        grid_nm: 5,
        device_classes: vec![descriptors::DeviceClass {
            name: "core".to_string(),
            nmos: buffa::MessageField::some(cell("nfet")),
            pmos: buffa::MessageField::some(cell("pfet")),
            ..Default::default()
        }],
        resistor_classes: vec![descriptors::ResistorClass {
            name: "poly".to_string(),
            cell: "rpoly".to_string(),
            min_width_nm: 400,
            min_length_nm: 1000,
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("a grid")
}

fn declared(kind: device::Kind, class: &str) -> Device {
    Device {
        kind: kind.into(),
        device_class: class.to_string(),
        width_nm: Some(1000),
        length_nm: 150,
        ..Default::default()
    }
}

#[test]
fn a_mosfets_fingers_and_multiplier_are_1_where_unset() {
    let made = make(&pdk(), &declared(device::Kind::NMOS, "core")).expect("made");
    assert_eq!(
        made,
        circuit_device::Kind::from(Mosfet {
            cell: "nfet".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 150,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })
    );
    let split = Device {
        fingers: Some(2),
        multiplier: Some(3),
        ..declared(device::Kind::PMOS, "core")
    };
    let Ok(circuit_device::Kind::Mosfet(mosfet)) = make(&pdk(), &split) else {
        panic!("not a MOSFET");
    };
    assert_eq!(
        (
            mosfet.cell.as_str(),
            mosfet.finger_width_nm,
            mosfet.fingers,
            mosfet.multiplier
        ),
        ("pfet", 500, 2, 3)
    );
}

#[test]
fn an_unset_width_is_0_but_a_resistors() {
    let unset = Device {
        width_nm: None,
        ..declared(device::Kind::NMOS, "core")
    };
    assert_eq!(
        make(&pdk(), &unset),
        Err(Refused::Pdk(PdkError(
            "nfet finger width 0 nm is below the minimum 420 nm".to_string()
        )))
    );
    let resistor = Device {
        width_nm: None,
        length_nm: 2000,
        ..declared(device::Kind::RESISTOR, "poly")
    };
    assert_eq!(
        make(&pdk(), &resistor),
        Ok(circuit_device::Kind::from(PdkResistor {
            cell: "rpoly".to_string(),
            device_class: "poly".to_string(),
            width_nm: 400,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))
    );
}

#[test]
fn a_class_that_the_pdk_lacks_is_its_refusal() {
    for kind in [
        device::Kind::NMOS,
        device::Kind::RESISTOR,
        device::Kind::CAPACITOR,
        device::Kind::DIODE,
    ] {
        let refused = make(&pdk(), &declared(kind, "thick")).expect_err("no class");
        let Refused::Pdk(PdkError(words)) = refused else {
            panic!("not the PDK's: {refused:?}");
        };
        assert!(words.starts_with("test has no "), "{words}");
    }
}

#[test]
fn a_device_of_no_kind_is_the_callers() {
    let none = declared(device::Kind::KIND_UNSPECIFIED, "core");
    assert_eq!(
        make(&pdk(), &none),
        Err(Refused::Caller(
            "a device of no kind that the finish knows (0); the declarations aren't the host's"
                .to_string()
        ))
    );
    let unknown = Device {
        kind: buffa::EnumValue::Unknown(9),
        ..declared(device::Kind::NMOS, "thick")
    };
    assert_eq!(
        make(&pdk(), &unknown).map_err(|refused| refused.to_string()),
        Err(
            "a device of no kind that the finish knows (9); the declarations aren't the host's"
                .to_string()
        )
    );
}
