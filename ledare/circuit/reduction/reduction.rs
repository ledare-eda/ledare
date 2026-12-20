// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Experimental reduction of a flat extraction for simulation.
//! Operates on a copy of the circuit's typed cards, without changing the
//! extraction, attaching layout metadata or selecting a simulation model.

#![deny(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::card::Element;

mod clusters;
pub mod ports;
pub mod wiring;

#[cfg(test)]
#[path = "reduction_tests.rs"]
mod tests;

/// Research baselines, with limits in ohms. Neither limit bounds the
/// error in a simulated quantity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Policy {
    /// Keep the input cards exactly.
    Identity,
    /// Join endpoints of individual resistors up to this resistance.
    /// A chain of such resistors can short an arbitrarily large resistance.
    Threshold(f64),
    /// Limit the total resistance of the tree of joins in each group.
    Bounded(f64),
}

/// A candidate for simulation. It carries no LVS or sign-off evidence.
#[derive(Debug)]
pub struct Reduced {
    /// The original device cards with terminals reconnected and the
    /// remaining parasitics. Device names, order and parameters are retained.
    pub cards: Cards,
    /// Original node to group name, including unchanged nodes and ports.
    /// An isolated group can lose its last card during contraction.
    pub representatives: BTreeMap<String, String>,
}

/// Contract a validated block's extracted cards. Distinct ports always
/// remain distinct. Consider resistors in increasing order and skip a join
/// that would merge ports. Keep coupling between distinct representatives
/// and combine parallel capacitors after contraction. If no join is
/// accepted, return the original cards including any parallel capacitors.
///
/// # Errors
///
/// Refuses invalid limits, missing elements, malformed parasitic cards
/// and sums outside the card number grammar.
pub fn reduce(cards: &Cards, ports: &[String], policy: Policy) -> Result<Reduced, String> {
    let limit = match policy {
        Policy::Identity => 0.0,
        Policy::Threshold(r) | Policy::Bounded(r) if r.is_finite() && r >= 0.0 => r,
        _ => return Err("resistance limit must be finite and nonnegative".into()),
    };
    let mut nodes: BTreeSet<_> = ports.iter().map(String::as_str).collect();
    let mut edges = Vec::new();
    for card in &cards.cards {
        nodes.extend(circuit_cards::nets(card).iter().map(String::as_str));
        match &card.element {
            Some(Element::Device(_)) => {}
            Some(Element::Resistor(rc) | Element::Capacitor(rc)) => {
                let [a, b] = rc.nets.as_slice() else {
                    return Err(format!("{} needs two nodes", card.name));
                };
                let value = circuit_cards::number(&rc.value, 0)
                    .map_err(|e| format!("{}: {e}", card.name))?;
                if matches!(card.element, Some(Element::Resistor(_))) {
                    if value == 0.0 {
                        return Err(format!("{} has zero resistance", card.name));
                    }
                    if value <= limit {
                        edges.push((value, a.min(b).as_str(), a.max(b).as_str()));
                    }
                }
            }
            None => return Err(format!("{} has no element", card.name)),
        }
    }
    let representatives = clusters::representatives(&nodes, ports, &mut edges, policy);
    let mut result = Reduced {
        cards: cards.clone(),
        representatives,
    };
    if result.representatives.iter().any(|(a, b)| a != b) {
        reconnect(&mut result)?;
    }
    Ok(result)
}

// Keep the first capacitor of a pair in its original place. Only rewrite
// its value if another capacitor ends up in parallel with it.
fn reconnect(result: &mut Reduced) -> Result<(), String> {
    let mut groups = BTreeMap::<(&str, &str), (usize, Vec<f64>)>::new();
    let names = &result.representatives;
    let cards = &mut result.cards.cards;
    let original = std::mem::take(cards);
    cards.reserve(original.len());
    for mut card in original {
        let element = card.element.as_mut().expect("checked above");
        match element {
            Element::Device(d) => {
                for node in &mut d.nets {
                    node.clone_from(&names[node]);
                }
            }
            Element::Resistor(rc) | Element::Capacitor(rc) => {
                let a = names[&rc.nets[0]].as_str();
                let b = names[&rc.nets[1]].as_str();
                if a == b {
                    continue;
                }
                rc.nets = vec![a.to_owned(), b.to_owned()];
                if let Element::Capacitor(c) = element {
                    let (_, values) = groups
                        .entry((a.min(b), a.max(b)))
                        .or_insert_with(|| (cards.len(), Vec::new()));
                    values.push(circuit_cards::number(&c.value, 0).map_err(|e| e.to_string())?);
                    if values.len() > 1 {
                        continue;
                    }
                }
            }
        }
        cards.push(card);
    }
    for (i, mut values) in groups.into_values().filter(|(_, v)| v.len() > 1) {
        values.sort_unstable_by(f64::total_cmp);
        let value = ledare_literals::float(values.into_iter().sum());
        circuit_cards::number(&value, 0).map_err(|e| format!("capacitance sum: {e}"))?;
        if let Some(Element::Capacitor(c)) = &mut cards[i].element {
            c.value = value;
        }
    }
    Ok(())
}
