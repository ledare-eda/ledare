// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A module's body of cards (circuit.proto's `Cards`), as its readers read
//! it: each card's element letter, nets, cell or value and parameters; the
//! nodes of a module of cards, its ports and its cards' nets, which a probe
//! resolves to (ledare/sim/compile/probed.rs); a value's number (`number`);
//! and the body of an extraction's typed result, its cards without its
//! comment lines (`of_extraction`). It reads no PDK's vocabulary: which cell
//! and which parameters a card may give is the simulator's to check, where
//! it writes the cards (ledare/toolbox/ngspice/compile/body.rs;
//! decisions/netlists_and_simulation.md, "Ledare writes the SPICE that
//! ngspice reads of an extracted block from the block's typed cards, ...").

use std::collections::HashSet;

use circuit_rust_proto::ledare::cards::{self, Card, Ideal, Parameter, card};
use circuit_rust_proto::ledare::{Cards, Module, module};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction;

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;

/// The most digits of a number.
pub const DIGITS: usize = 21;

/// A value that isn't a number: its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotANumber(pub String);

impl std::fmt::Display for NotANumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotANumber {}

/// The parts of a number of `([0-9]+)(?:\.([0-9]+))?(?:e[+-][0-9][0-9]?)?(f|p|n|u|m)?`,
/// whole: where its mantissa ends, how many digits it has, and its scale's
/// suffix, of those of Magic's `esSIvalue` from femto to milli.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number {
    pub mantissa: usize,
    pub digits: usize,
    pub suffix: Option<char>,
}

/// The parts of `value`, a number as an extraction writes one, or None where
/// it isn't one.
#[must_use]
pub fn parts(value: &str) -> Option<Number> {
    let bytes = value.as_bytes();
    let digits = |at: usize| {
        let mut end = at;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        end
    };
    let whole = digits(0);
    if whole == 0 {
        return None;
    }
    let mut at = whole;
    let mut counted = whole;
    if bytes.get(at) == Some(&b'.') {
        let end = digits(at + 1);
        if end > at + 1 {
            counted += end - at - 1;
            at = end;
        }
    }
    if bytes.get(at) == Some(&b'e') && matches!(bytes.get(at + 1), Some(b'+' | b'-')) {
        let end = digits(at + 2);
        // One or two digits, the exponent's.
        if end > at + 2 {
            at = (at + 2) + (end - at - 2).min(2);
        }
    }
    let suffix = match bytes.get(at) {
        Some(&c @ (b'f' | b'p' | b'n' | b'u' | b'm')) => Some(char::from(c)),
        _ => None,
    };
    let mantissa = at;
    if suffix.is_some() {
        at += 1;
    }
    (at == bytes.len()).then_some(Number {
        mantissa,
        digits: counted,
        suffix,
    })
}

/// Each suffix's power of ten.
fn power_of(suffix: Option<char>) -> i32 {
    match suffix {
        None => 0,
        Some('m') => -3,
        Some('u') => -6,
        Some('n') => -9,
        Some('p') => -12,
        Some('f') => -15,
        Some(other) => unreachable!("parts has no suffix {other:?}"),
    }
}

/// `value`, a number of a card, as Ledare reads it, in units of
/// 10^`power`: its ASCII digits and exponent, times the power of ten that its
/// suffix leaves; NotANumber of what isn't one, or of one of more than
/// `DIGITS` digits.
///
/// # Errors
///
/// NotANumber of a value that isn't a number.
pub fn number(value: &str, power: i32) -> Result<f64, NotANumber> {
    let refused = || NotANumber(format!("{} isn't a number", ledare_literals::quoted(value)));
    let found = parts(value)
        .filter(|found| found.digits <= DIGITS)
        .ok_or_else(refused)?;
    // Every accepted character is ASCII, so `mantissa` is both a char and a
    // byte length.
    let read: f64 = value[..found.mantissa].parse().map_err(|_| refused())?;
    let scale: f64 = format!("1e{}", i64::from(power_of(found.suffix)) - i64::from(power))
        .parse()
        .map_err(|_| refused())?;
    Ok(read * scale)
}

/// The body of `module`, a module of cards; None of a netlist's.
#[must_use]
pub fn body(module: &Module) -> Option<&Cards> {
    match &module.body {
        Some(module::Body::Cards(cards)) => Some(cards),
        _ => None,
    }
}

/// `card`'s element letter, its name's first: X or D of a device, R of a
/// resistor, C of a capacitor, as written; None of a card without a name.
#[must_use]
pub fn letter(card: &Card) -> Option<char> {
    card.name.chars().next()
}

/// The nets on `card`'s terminals, in order.
#[must_use]
pub fn nets(card: &Card) -> &[String] {
    match &card.element {
        Some(card::Element::Device(device)) => &device.nets,
        Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => &ideal.nets,
        None => &[],
    }
}

/// The cell of `card`, a device's; None of a resistor or a capacitor.
#[must_use]
pub fn cell(card: &Card) -> Option<&str> {
    match &card.element {
        Some(card::Element::Device(device)) => Some(&device.cell),
        _ => None,
    }
}

/// The value of `card`, a resistor's or a capacitor's; None of a device.
#[must_use]
pub fn value(card: &Card) -> Option<&str> {
    match &card.element {
        Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
            Some(&ideal.value)
        }
        _ => None,
    }
}

/// The parameters of `card`, a device's, in order; none of another.
#[must_use]
pub fn parameters(card: &Card) -> &[Parameter] {
    match &card.element {
        Some(card::Element::Device(device)) => &device.parameters,
        _ => &[],
    }
}

/// The nodes of `module`, a module of `cards`: its ports and every card's
/// nets, each whole, as a deck names them inside the module.
#[must_use]
pub fn nodes(module: &Module, cards: &Cards) -> HashSet<String> {
    let mut found: HashSet<String> = module.ports.iter().map(|port| port.name.clone()).collect();
    for card in &cards.cards {
        found.extend(nets(card).iter().cloned());
    }
    found
}

/// The body of `extraction`, an extraction's typed result
/// (ledare/circuit/extraction.proto): its cards, in order, each with its
/// name, element, cell or value, nets and parameters, without its comment
/// lines and its cards' end comments, which no reader reads.
///
/// # Errors
///
/// The words of a card of no element, which the extraction writes none of
/// and the card writer refuses (extraction_cards.rs's `words_of`), rather
/// than a body without it.
pub fn of_extraction(extraction: &Extraction) -> Result<Cards, String> {
    let ideal = |parasitic: &extraction::Parasitic| {
        Box::new(Ideal {
            nets: parasitic.nets.clone(),
            value: parasitic.value.clone(),
            ..Default::default()
        })
    };
    let mut cards = Vec::with_capacity(extraction.cards.len());
    for card in &extraction.cards {
        let element = match card.element.as_ref() {
            None => {
                return Err(format!(
                    "card {}: has no element",
                    ledare_literals::quoted(&card.name)
                ));
            }
            Some(element) => match element {
                extraction::card::Element::Device(device) => {
                    card::Element::Device(Box::new(cards::Device {
                        cell: device.cell.clone(),
                        nets: device.nets.clone(),
                        parameters: (device.parameters.iter())
                            .map(|parameter| Parameter {
                                name: parameter.name.clone(),
                                value: parameter.value.clone(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    }))
                }
                extraction::card::Element::Resistor(parasitic) => {
                    card::Element::Resistor(ideal(parasitic))
                }
                extraction::card::Element::Capacitor(parasitic) => {
                    card::Element::Capacitor(ideal(parasitic))
                }
                extraction::card::Element::Comment(_) => continue,
            },
        };
        cards.push(Card {
            name: card.name.clone(),
            element: Some(element),
            ..Default::default()
        });
    }
    Ok(Cards {
        cards,
        ..Default::default()
    })
}
