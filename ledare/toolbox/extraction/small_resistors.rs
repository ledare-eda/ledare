// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistors that Magic's networks leave under the least resistance of
//! Ledare's netlists, `magic_netlist::LEAST_OHMS`, taken out, each one's
//! two nodes joined into one (decisions/signoff.md, "Extraction joins the
//! two nodes of a resistor that Magic leaves under 1 mΩ"). Magic's
//! `extresist minres`, which the extraction sets to that least, folds a
//! resistor under it into its smallest neighbour where it can, and leaves
//! the last resistor of a net, which has none, a resistor between two
//! ports, and the parallel resistors that its exact reduction combines
//! after folding. Joining a resistor's two nodes changes the resistance
//! between any two nodes left by at most its own, wherever it is in its
//! network.

use std::collections::{HashMap, HashSet};

use magic_netlist::{Item, LEAST_OHMS, LEAST_OHMS_WRITTEN, Spice};
use net_names::Card;

use crate::floating;

#[cfg(test)]
#[path = "small_resistors_tests.rs"]
mod tests;

/// A capacitor's card: its place in the netlist's body, its capacitance,
/// and whether either of its nodes is joined into another.
struct Capacitor {
    place: usize,
    farads: f64,
    moved: bool,
}

/// The node that `node` is joined into, of those joined so far by
/// `joined`, each node by the one it was joined into.
fn into<'a>(joined: &HashMap<&'a str, &'a str>, node: &'a str) -> &'a str {
    let mut found = node;
    while let Some(&next) = joined.get(found) {
        found = next;
    }
    found
}

/// `spice`, the netlist that Magic extracted with resistance, parsed, with
/// the two nodes of each resistor under `LEAST_OHMS` joined into one, as it
/// is where there is none: the node that keeps its name is a pin of the
/// subcircuit, else the one that the netlist names first, its pins, then
/// each card's nodes, in order. Every card on a joined node is then on the
/// node that it was joined into; a resistor whose two nodes are then one is
/// left out, as is a capacitor's, and the capacitors that then stand
/// between the same two nodes, one of them on a joined node, are one card,
/// the first's, of their capacitances' sum.
///
/// # Errors
///
/// The words of a resistor under the least that joins two pins, directly or
/// through others, as joining them would lose one; and of a value that isn't
/// a number, which the grammar doesn't let through.
pub fn fold(spice: &Spice) -> Result<Spice, String> {
    Ok(fold_joined(spice)?.0)
}

/// `fold`'s netlist, and each node that it joins into another by the node
/// that it is then (extraction/pins.rs carries a point's weight of it
/// there).
///
/// # Errors
///
/// `fold`'s.
pub fn fold_joined(spice: &Spice) -> Result<(Spice, HashMap<String, String>), String> {
    let module = &spice.subckt;
    let refused = |card: &magic_netlist::Card, what: String| {
        format!(
            "{module}: line {} {what}: {}",
            card.line,
            ledare_literals::quoted(&card.text())
        )
    };
    let mut small = Vec::new();
    for card in spice.cards() {
        if Card::kind(card).map_err(|raised| raised.words)? != 'R' {
            continue;
        }
        let value = Card::value(card).map_err(|raised| raised.words)?;
        let ohms = net_names::number(value, 0).map_err(|raised| raised.words)?;
        if ohms < LEAST_OHMS {
            small.push(card);
        }
    }
    if small.is_empty() {
        return Ok((spice.clone(), HashMap::new()));
    }
    let pins: HashSet<&str> = spice.pins.iter().map(String::as_str).collect();
    let mut first: HashMap<&str, usize> = HashMap::new();
    let named = (spice.pins.iter().map(String::as_str)).chain(spice.cards().flat_map(Card::nodes));
    for node in named {
        let next = first.len();
        first.entry(node).or_insert(next);
    }
    let mut joined: HashMap<&str, &str> = HashMap::new();
    for card in small {
        let [a, b] = net_names::two(&Card::nodes(card)).map_err(|raised| raised.words)?;
        let (a, b) = (into(&joined, a), into(&joined, b));
        if a == b {
            continue;
        }
        let kept = match (pins.contains(a), pins.contains(b)) {
            (true, true) => {
                return Err(refused(
                    card,
                    format!(
                        "joins the pins {a} and {b} by less than {LEAST_OHMS_WRITTEN} ohm, the \
                         least resistance of Ledare's netlists, under which the extraction \
                         joins a resistor's two nodes, which would lose one of the pins"
                    ),
                ));
            }
            (true, false) => a,
            (false, true) => b,
            (false, false) if first[a] <= first[b] => a,
            (false, false) => b,
        };
        let gone = if kept == a { b } else { a };
        joined.insert(gone, kept);
    }
    let renamed = |node: &str| into(&joined, node).to_string();
    // The capacitors by the pair of their nodes as joined, each pair's in
    // the body's order.
    let mut capacitors: HashMap<(String, String), Vec<Capacitor>> = HashMap::new();
    for (place, item) in spice.body.iter().enumerate() {
        let Item::Card(card) = item else { continue };
        if Card::kind(card).map_err(|raised| raised.words)? != 'C' {
            continue;
        }
        let [a, b] = net_names::two(&Card::nodes(card)).map_err(|raised| raised.words)?;
        let moved = joined.contains_key(a) || joined.contains_key(b);
        let farads = net_names::number(Card::value(card).map_err(|raised| raised.words)?, 0)
            .map_err(|raised| raised.words)?;
        capacitors
            .entry(floating::pair(&renamed(a), &renamed(b)))
            .or_default()
            .push(Capacitor {
                place,
                farads,
                moved,
            });
    }
    // The cards that a pair's capacitors become, where they are several and
    // one is on a joined node: the first's place with their sum, and the
    // others' places left out.
    let mut sums: HashMap<usize, f64> = HashMap::new();
    let mut left: HashSet<usize> = HashSet::new();
    for held in capacitors.values() {
        if held.len() < 2 || !held.iter().any(|capacitor| capacitor.moved) {
            continue;
        }
        let mut total = 0.0;
        for capacitor in held {
            total += capacitor.farads;
        }
        sums.insert(held[0].place, total);
        left.extend(held[1..].iter().map(|capacitor| capacitor.place));
    }
    let mut body = Vec::with_capacity(spice.body.len());
    for (k, item) in spice.body.iter().enumerate() {
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        if left.contains(&k) {
            continue;
        }
        let mut card = card.clone();
        let positional = card.positional().len();
        for word in &mut card.words[1..positional - 1] {
            *word = renamed(word);
        }
        let kind = Card::kind(&card).map_err(|raised| raised.words)?;
        if matches!(kind, 'R' | 'C') && card.words[1] == card.words[2] {
            continue;
        }
        if let Some(&farads) = sums.get(&k) {
            card.words[3] = floating::written(farads);
        }
        body.push(Item::Card(card));
    }
    let joins = (joined.keys())
        .map(|&gone| (gone.to_string(), renamed(gone)))
        .collect();
    Ok((
        Spice {
            body,
            ..spice.clone()
        },
        joins,
    ))
}
