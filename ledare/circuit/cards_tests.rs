// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::Port;
use extraction_rust_proto::ledare::extraction::{
    self, Device as ExtractedDevice, Parameter as ExtractedParameter, Parasitic,
};

use super::*;

#[test]
fn a_number_is_read_in_its_scale() {
    assert_eq!(number("5", 0), Ok(5.0));
    assert_eq!(number("2f", 0), Ok(2.0 * 1e-15));
    assert_eq!(number("1.5e+3p", -12), Ok(1.5e3 * 1e0));
    // Each scale that Magic writes a parameter in, by its magnitude.
    assert_eq!(number("93.59999f", 0), Ok(93.59999 * 1e-15));
    assert_eq!(number("2n", 0), Ok(2.0 * 1e-9));
    assert_eq!(number("8u", 0), Ok(8.0 * 1e-6));
    assert_eq!(number("3m", 0), Ok(3.0 * 1e-3));
    for refused in [
        "",
        "x",
        "1.",
        "1e5",
        "-1",
        "1k",
        "1meg",
        "1a",
        "1e+123",
        "1234567890123456789012",
        "\u{0665}",
        "\u{0661}.\u{0665}e-\u{0663}",
    ] {
        assert_eq!(
            number(refused, 0),
            Err(NotANumber(format!(
                "{} isn't a number",
                ledare_literals::quoted(refused)
            ))),
            "{refused}"
        );
    }
}

#[test]
fn a_numbers_parts_are_its_mantissa_digits_and_suffix() {
    assert_eq!(
        parts("0.786142f"),
        Some(Number {
            mantissa: 8,
            digits: 7,
            suffix: Some('f')
        })
    );
    assert_eq!(
        parts("12"),
        Some(Number {
            mantissa: 2,
            digits: 2,
            suffix: None
        })
    );
    assert_eq!(parts("1k"), None);
}

fn extracted_card(name: &str, element: extraction::card::Element) -> extraction::Card {
    extraction::Card {
        name: name.to_string(),
        element: Some(element),
        ..Default::default()
    }
}

#[test]
fn an_extractions_body_is_its_cards_without_its_comment_lines() {
    let extraction = Extraction {
        cards: vec![
            extracted_card(
                "X0",
                extraction::card::Element::Device(Box::new(ExtractedDevice {
                    cell: "nfet".to_string(),
                    nets: vec!["d".into(), "g".into(), "s".into(), "b".into()],
                    parameters: vec![ExtractedParameter {
                        name: "w".to_string(),
                        value: "1.2".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })),
            ),
            extracted_card(
                "",
                extraction::card::Element::Comment("* between".to_string()),
            ),
            extraction::Card {
                end_comment: " ; **FLOATING".to_string(),
                ..extracted_card(
                    "C4",
                    extraction::card::Element::Capacitor(Box::new(Parasitic {
                        nets: vec!["d".into(), "s".into()],
                        value: "0.786142f".to_string(),
                        ..Default::default()
                    })),
                )
            },
            extracted_card(
                "R1",
                extraction::card::Element::Resistor(Box::new(Parasitic {
                    nets: vec!["g".into(), "g.n1".into()],
                    value: "8.6086".to_string(),
                    ..Default::default()
                })),
            ),
        ],
        ..Default::default()
    };
    let body = of_extraction(&extraction).unwrap();
    let names: Vec<&str> = body.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["X0", "C4", "R1"]);
    let [device, capacitor, resistor] = &body.cards[..] else {
        panic!("three cards");
    };
    assert_eq!(letter(device), Some('X'));
    assert_eq!(cell(device), Some("nfet"));
    assert_eq!(nets(device), ["d", "g", "s", "b"]);
    assert_eq!(parameters(device)[0].name, "w");
    assert_eq!(value(device), None);
    assert_eq!(value(capacitor), Some("0.786142f"));
    assert!(matches!(
        capacitor.element,
        Some(card::Element::Capacitor(_))
    ));
    assert_eq!(cell(resistor), None);
    assert!(matches!(resistor.element, Some(card::Element::Resistor(_))));
    assert!(parameters(resistor).is_empty());

    let module = Module {
        name: "m".to_string(),
        ports: vec![Port {
            name: "vdd".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Cards(Box::new(body))),
        ..Default::default()
    };
    let found = nodes(&module, self::body(&module).expect("a body of cards"));
    let mut sorted: Vec<&str> = found.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    assert_eq!(sorted, ["b", "d", "g", "g.n1", "s", "vdd"]);
}

/// A card of no element, which the extraction writes none of, is refused,
/// rather than left out of the body.
#[test]
fn an_extractions_card_of_no_element_is_refused() {
    let extraction = Extraction {
        cards: vec![extraction::Card {
            name: "X0".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        of_extraction(&extraction).unwrap_err(),
        "card 'X0': has no element"
    );
}
