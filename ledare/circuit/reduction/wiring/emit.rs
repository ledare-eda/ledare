// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reconnect the original devices and transport the charge on both
//! ends of each coupling capacitor in a single pass over the cards.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::{Card, Ideal, card::Element};

use super::fit::Fit;

// Both endpoints can interpolate from the same tap. Cancel the
// common share before distributing the capacitor. The remaining positive
// and negative coefficients of the voltage difference give ordinary
// positive capacitors. This is exact for two taps. More generally the
// projection can require negative capacitors, which we omit.
fn excess<'a>(left: &[(&'a str, f64)], right: &[(&str, f64)]) -> Vec<(&'a str, f64)> {
    left.iter()
        .filter_map(|&(node, share)| {
            let common = right
                .iter()
                .find(|&&(n, _)| n == node)
                .map_or(0., |&(_, f)| f);
            let delta = share - common;
            (delta > 1e-14).then_some((node, delta))
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Rewrite<'a> {
    terminals: BTreeMap<&'a str, &'a str>,
    resistors: Vec<(&'a str, &'a str, f64)>,
    weights: BTreeMap<&'a str, Vec<(&'a str, f64)>>,
}

impl<'a> Rewrite<'a> {
    pub(super) fn insert(&mut self, names: &[&'a str], fit: Fit) {
        for (i, j) in fit.terminals {
            self.terminals.insert(names[i], names[j]);
        }
        for (i, j, r) in fit.resistors {
            self.resistors.push((names[i], names[j], r));
        }
        for (&name, shares) in names.iter().zip(fit.weights) {
            self.weights.insert(
                name,
                shares.into_iter().map(|(i, f)| (names[i], f)).collect(),
            );
        }
    }

    pub(super) fn finish(self, original: &Cards) -> Result<Cards, String> {
        if self.weights.is_empty() {
            return Ok(original.clone());
        }
        let mut out = Cards::default();
        let mut caps: BTreeMap<_, Vec<_>> = BTreeMap::new();
        // Two interpolated ends can contribute many products to a few
        // output capacitors. Bound the scratch space for sorted summation
        // independently of the count of distinct node pairs.
        let mut budget = original.cards.len().saturating_mul(64);
        for card in &original.cards {
            match card.element.as_ref().expect("checked element") {
                Element::Device(_) => {
                    let mut copy = card.clone();
                    let Some(Element::Device(device)) = &mut copy.element else {
                        unreachable!()
                    };
                    for node in &mut device.nets {
                        if let Some(name) = self.terminals.get(node.as_str()) {
                            *node = (*name).to_owned();
                        }
                    }
                    out.cards.push(copy);
                }
                Element::Resistor(r) => {
                    if !self.weights.contains_key(r.nets[0].as_str()) {
                        out.cards.push(card.clone());
                    }
                }
                Element::Capacitor(c) => {
                    let (a, b) = (c.nets[0].as_str(), c.nets[1].as_str());
                    let (wa, wb) = (self.weights.get(a), self.weights.get(b));
                    if wa.is_none() && wb.is_none() {
                        out.cards.push(card.clone());
                        continue;
                    }
                    let value = circuit_cards::number(&c.value, 0).map_err(|e| e.to_string())?;
                    if a == b || value == 0. {
                        continue;
                    }
                    let (at_a, at_b) = ([(a, 1.)], [(b, 1.)]);
                    let wa = wa.map_or(&at_a[..], Vec::as_slice);
                    let wb = wb.map_or(&at_b[..], Vec::as_slice);
                    let positive = excess(wa, wb);
                    let negative = excess(wb, wa);
                    let Some(rest) = budget.checked_sub(positive.len() * negative.len()) else {
                        return Ok(original.clone());
                    };
                    budget = rest;
                    for &(i, x) in &positive {
                        for &(j, y) in &negative {
                            caps.entry((i.min(j), i.max(j)))
                                .or_default()
                                .push(value * (x * y));
                        }
                    }
                    if caps.len() > original.cards.len() {
                        return Ok(original.clone());
                    }
                }
            }
        }
        if out.cards.len() + self.resistors.len() + caps.len() >= original.cards.len() {
            return Ok(original.clone());
        }
        // Avoid collisions even with nonconsecutive or mixed-case names.
        let names: BTreeSet<_> = original
            .cards
            .iter()
            .map(|c| c.name.to_ascii_lowercase())
            .collect();
        let mut serial = 0;
        let mut add = |kind, a: &str, b: &str, value: f64| {
            let value = ledare_literals::float(value);
            // A valid input times a small share can need a three-digit
            // exponent. Decline the rewrite instead of dropping charge.
            if !matches!(circuit_cards::number(&value, 0), Ok(v) if v > 0.) {
                return false;
            }
            let ideal = Box::new(Ideal {
                nets: vec![a.to_owned(), b.to_owned()],
                value,
                ..Default::default()
            });
            let name = loop {
                serial += 1;
                let name = format!("{kind}{serial}");
                if !names.contains(&name.to_ascii_lowercase()) {
                    break name;
                }
            };
            out.cards.push(Card {
                name,
                element: Some(if kind == 'R' {
                    Element::Resistor(ideal)
                } else {
                    Element::Capacitor(ideal)
                }),
                ..Default::default()
            });
            true
        };
        for (a, b, r) in self.resistors {
            if !add('R', a, b, r) {
                return Ok(original.clone());
            }
        }
        for ((a, b), mut terms) in caps {
            terms.sort_unstable_by(f64::total_cmp);
            if !add('C', a, b, terms.into_iter().sum()) {
                return Ok(original.clone());
            }
        }
        Ok(out)
    }
}
