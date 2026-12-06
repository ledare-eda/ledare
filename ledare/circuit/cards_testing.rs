// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A body of typed cards of card lines, for tests: each line a card's words,
//! `<name> <net>... <cell or value> [<parameter>=<value>]...`, its element
//! by its name's letter, R a resistor's, C a capacitor's, X or D a device's.
//! Empty lines, comment lines (`*`), the `.subckt`, `+` and `.ends` lines
//! and end comments (` ;`) are left out, so that a test writes a fixture as
//! the netlist that it would be. No program reads SPICE text so: a module's
//! body is its typed cards (ledare/circuit/cards.rs).

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::{Card, Device, Ideal, Parameter, card};

/// The typed card of `line`, a card's words.
///
/// # Panics
///
/// Where `line` isn't a card of a resistor, a capacitor or a device.
#[must_use]
pub fn card(line: &str) -> Card {
    let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
    let name = words.first().expect("a card's name");
    let positional: Vec<&str> = words.iter().copied().filter(|w| !w.contains('=')).collect();
    let element = match name.chars().next() {
        Some(letter @ ('R' | 'C' | 'r' | 'c')) => {
            assert_eq!(positional.len(), 4, "{line}: two nets and a value");
            assert_eq!(
                words.len(),
                4,
                "{line}: no parameter, which a resistor's or a capacitor's typed card can't hold"
            );
            let ideal = Box::new(Ideal {
                nets: vec![positional[1].to_string(), positional[2].to_string()],
                value: positional[3].to_string(),
                ..Default::default()
            });
            if letter.eq_ignore_ascii_case(&'R') {
                card::Element::Resistor(ideal)
            } else {
                card::Element::Capacitor(ideal)
            }
        }
        Some('X' | 'D' | 'x' | 'd') => {
            assert!(positional.len() >= 2, "{line}: a device's cell");
            card::Element::Device(Box::new(Device {
                cell: positional[positional.len() - 1].to_string(),
                nets: (positional[1..positional.len() - 1].iter())
                    .map(|net| net.to_string())
                    .collect(),
                parameters: (words.iter())
                    .filter_map(|word| word.split_once('='))
                    .map(|(name, value)| Parameter {
                        name: name.to_string(),
                        value: value.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))
        }
        _ => panic!("{line}: no card of a resistor, a capacitor or a device"),
    };
    Card {
        name: name.to_string(),
        element: Some(element),
        ..Default::default()
    }
}

/// The typed cards of `text`'s card lines, in order.
#[must_use]
pub fn cards(text: &str) -> Cards {
    let cards = (text.lines())
        .map(|line| line.split(" ;").next().unwrap_or_default().trim())
        .filter(|line| {
            !(line.is_empty()
                || line.starts_with('*')
                || line.starts_with('+')
                || line.starts_with(".subckt")
                || line.starts_with(".ends"))
        })
        .map(card)
        .collect();
    Cards {
        cards,
        ..Default::default()
    }
}
