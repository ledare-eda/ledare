// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::MessageField;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{Card, Device, Parameter, Parasitic, Size, card};
use pdk_rust_proto::ledare::{CapacitorClass, Pdk, ResistorClass, SpiceGeometry};

use super::{sized, unit};

fn geometry(width: &str, length: &str) -> SpiceGeometry {
    SpiceGeometry {
        width: width.to_string(),
        length: length.to_string(),
        ..Default::default()
    }
}

/// A PDK of a resistor that its cards size, one of a fixed width, and a
/// capacitor that Magic extracts as a cell of its own.
fn pdk() -> Pdk {
    Pdk {
        resistor_classes: vec![
            ResistorClass {
                cell: "res".to_string(),
                spice: MessageField::some(geometry("W", "L")),
                ..Default::default()
            },
            ResistorClass {
                cell: "fixed".to_string(),
                spice: MessageField::some(geometry("", "l")),
                fixed_width_nm: 350,
                ..Default::default()
            },
        ],
        capacitor_classes: vec![CapacitorClass {
            cell: "cap".to_string(),
            extracted_cell: "cap_extracted".to_string(),
            spice: MessageField::some(geometry("c_width", "c_length")),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn device(name: &str, cell: &str, parameters: &[(&str, &str)]) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(Device {
            cell: cell.to_string(),
            nets: vec!["a".to_string(), "b".to_string()],
            parameters: (parameters.iter())
                .map(|(name, value)| Parameter {
                    name: (*name).to_string(),
                    value: (*value).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The size that `sized` gives each card of `cards`, by its name, on
/// `pdk()` in micrometres.
fn sizes(cards: Vec<Card>) -> Vec<(String, Option<(i64, i64)>)> {
    let mut extraction = Extraction {
        cards,
        ..Default::default()
    };
    sized(&mut extraction, &pdk(), 1e-6).expect("a unit");
    (extraction.cards.iter())
        .map(|found| {
            let size = match &found.element {
                Some(card::Element::Device(device)) => {
                    (device.size.as_option()).map(|size: &Size| (size.width_nm, size.length_nm))
                }
                _ => None,
            };
            (found.name.clone(), size)
        })
        .collect()
}

#[test]
fn a_passive_is_sized_by_its_classes_parameters_in_any_case_and_the_last_given() {
    let found = sizes(vec![
        device("X0", "res", &[("w", "1"), ("l", "2.5")]),
        device("X1", "res", &[("W", "0.35"), ("L", "1"), ("l", "3")]),
        device(
            "X2",
            "cap_extracted",
            &[("c_width", "5"), ("c_length", "5.005")],
        ),
        device("X3", "cap", &[("c_width", "5000u"), ("c_length", "0.005")]),
    ]);
    assert_eq!(
        found,
        vec![
            ("X0".to_string(), Some((1000, 2500))),
            ("X1".to_string(), Some((350, 3000))),
            ("X2".to_string(), Some((5000, 5005))),
            // A value with a scale's suffix, read as a parameter is, in
            // the netlists' unit, micrometres: 5000u of them is 5 nm.
            ("X3".to_string(), Some((5, 5))),
        ]
    );
}

#[test]
fn a_resistor_of_a_fixed_width_takes_its_classes() {
    assert_eq!(
        sizes(vec![device("X0", "fixed", &[("l", "4")])]),
        vec![("X0".to_string(), Some((350, 4000)))]
    );
}

#[test]
fn a_device_whose_card_gives_no_size_has_none() {
    let found = sizes(vec![
        // No length, no width, a word that isn't a number, under a
        // nanometre, a negative width, a length of 0.
        device("X0", "res", &[("w", "1")]),
        device("X1", "res", &[("l", "1")]),
        device("X2", "res", &[("w", "1"), ("l", "1x")]),
        device("X3", "res", &[("w", "1"), ("l", "0.0004")]),
        device("X4", "cap", &[("c_width", "-1"), ("c_length", "1")]),
        device("X5", "cap", &[("c_width", "1"), ("c_length", "0")]),
    ]);
    assert!(found.iter().all(|(_, size)| size.is_none()), "{found:?}");
}

#[test]
fn other_cells_and_parasitics_have_none() {
    let resistor = Card {
        name: "R0".to_string(),
        element: Some(card::Element::Resistor(Box::new(Parasitic {
            nets: vec!["a".to_string(), "b".to_string()],
            value: "1".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let found = sizes(vec![
        device("X0", "nfet", &[("w", "1"), ("l", "1")]),
        resistor,
        Card {
            element: Some(card::Element::Comment("* a comment".to_string())),
            ..Default::default()
        },
    ]);
    assert!(found.iter().all(|(_, size)| size.is_none()), "{found:?}");
}

#[test]
fn a_classes_geometry_without_its_length_gives_no_size() {
    let mut pdk = pdk();
    pdk.resistor_classes[0].spice = MessageField::some(geometry("w", ""));
    pdk.resistor_classes[1].fixed_width_nm = 0;
    let mut extraction = Extraction {
        cards: vec![
            device("X0", "res", &[("w", "1"), ("l", "1")]),
            device("X1", "fixed", &[("l", "1")]),
        ],
        ..Default::default()
    };
    sized(&mut extraction, &pdk, 1e-6).expect("a unit");
    for found in &extraction.cards {
        let Some(card::Element::Device(device)) = &found.element else {
            panic!("a device");
        };
        assert!(device.size.as_option().is_none(), "{}", found.name);
    }
}

#[test]
fn a_length_in_metres_is_read_in_metres() {
    let mut extraction = Extraction {
        cards: vec![device("X0", "res", &[("w", "1e-06"), ("l", "2.5e-06")])],
        ..Default::default()
    };
    sized(&mut extraction, &pdk(), 1.0).expect("a unit");
    let Some(card::Element::Device(device)) = &extraction.cards[0].element else {
        panic!("a device");
    };
    let size = device.size.as_option().expect("a size");
    assert_eq!((size.width_nm, size.length_nm), (1000, 2500));
}

#[test]
fn a_unit_of_length_that_is_none_is_refused_and_sizes_nothing() {
    for bad in [0.0, -1e-6, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(unit(bad).is_err(), "{bad}");
        // A negative unit and negative parameters would make a positive
        // size of nothing that the layout has.
        let mut extraction = Extraction {
            cards: vec![device("X0", "res", &[("w", "-1"), ("l", "-2")])],
            ..Default::default()
        };
        let refused = sized(&mut extraction, &pdk(), bad).expect_err("refused");
        assert!(refused.contains("unit of length"), "{refused}");
        let Some(card::Element::Device(device)) = &extraction.cards[0].element else {
            panic!("a device");
        };
        assert!(device.size.as_option().is_none(), "{bad}");
    }
    assert_eq!(unit(1e-6), Ok(1e-6));
}

#[test]
fn a_negative_parameter_gives_no_size_whatever_the_unit() {
    assert_eq!(
        sizes(vec![device("X0", "res", &[("w", "-1"), ("l", "-2")])]),
        vec![("X0".to_string(), None)]
    );
}
