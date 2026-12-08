// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `capacitances`: extracted wiring capacitance by unordered pair of
//! resolved nets, as `ledare/layout/parasitics.py`'s `capacitances` computes
//! it, shared by sign-off's symmetry check (`//ledare/signoff/symmetry`) and
//! the block under test (`//ledare/spec/dut:records_rust`).
//!
//! Lives beside `net_names` (`//ledare/circuit:net_names_rust`) rather than in
//! it so that editing it rebuilds the symmetry check and the block under test,
//! not the extraction tool.

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::card;
use net_names::{Card, Raised};

#[cfg(test)]
#[path = "capacitances_tests.rs"]
mod tests;

/// An unordered pair of net names, canonically ordered `(a, b)` with `a <= b`
/// (matching `frozenset((a, b))`). A self-pair is `(net, net)`.
pub type Pair = (String, String);

/// An unordered pair of net names, canonically ordered `(a, b)` with `a <= b`
/// so `(a, b)` and `(b, a)` share one key (matching `frozenset((a, b))`).
///
/// A capacitor whose two ends resolve to the same net has key `(net, net)`.
#[must_use]
pub fn pair_key(a: &str, b: &str) -> Pair {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// The capacitors of an extracted netlist's typed `cards`: their two nodes and
/// value in femtofarads (`names.py`'s `capacitors`, the typed-card counterpart
/// of [`net_names::capacitors`]).
///
/// # Errors
///
/// Returns `ValueError` (via [`net_names::two`]) if a capacitor card does not
/// have exactly two nets, or `SpiceError` (via [`net_names::number`]) if its
/// value cannot be parsed.
pub fn typed_capacitors(cards: &Cards) -> Result<Vec<(String, String, f64)>, Raised> {
    let mut found = Vec::new();
    for card in &cards.cards {
        let Some(card::Element::Capacitor(cap)) = &card.element else {
            continue;
        };
        let [a, b] = match cap.nets.as_slice() {
            [a, b] => [a.as_str(), b.as_str()],
            other => {
                let refs: Vec<&str> = other.iter().map(String::as_str).collect();
                net_names::two(&refs)?
            }
        };
        let femtofarads = net_names::number(&cap.value, -15)?;
        found.push((a.to_string(), b.to_string(), femtofarads));
    }
    Ok(found)
}

/// Sums each unordered pair's wiring capacitance in femtofarads in the
/// capacitors' order (starting from `0.0`), then scales each total to farads
/// (`* 1e-15`), preserving the order in which pairs are first met.
///
/// Each node is resolved against `nets` via [`net_names::net`], and each pair
/// is keyed by [`pair_key`].
#[must_use]
pub fn sum_capacitances(
    capacitors: impl IntoIterator<Item = (String, String, f64)>,
    nets: &HashSet<String>,
) -> Vec<(Pair, f64)> {
    let mut totals: Vec<(Pair, f64)> = Vec::new();
    let mut at: HashMap<Pair, usize> = HashMap::new();
    for (a, b, femtofarads) in capacitors {
        let key = pair_key(&net_names::net(&a, nets), &net_names::net(&b, nets));
        match at.get(&key) {
            Some(&index) => totals[index].1 += femtofarads,
            None => {
                at.insert(key.clone(), totals.len());
                totals.push((key, 0.0 + femtofarads));
            }
        }
    }
    totals
        .into_iter()
        .map(|(pair, value)| (pair, value * 1e-15))
        .collect()
}

/// Total wiring capacitance in farads for each unordered pair of resolved nets
/// in word-based `cards` ([`net_names::Card`]), in the order that pairs are
/// first met (`parasitics.py`'s `capacitances`).
///
/// # Errors
///
/// Propagates any error from [`net_names::capacitors`].
pub fn of_cards<C: Card>(cards: &[C], nets: &HashSet<String>) -> Result<Vec<(Pair, f64)>, Raised> {
    Ok(sum_capacitances(net_names::capacitors(cards)?, nets))
}

/// Total wiring capacitance in farads for each unordered pair of resolved nets
/// in typed `cards` (`circuit.proto`'s [`Cards`]), in the order that pairs are
/// first met (`parasitics.py`'s `capacitances`).
///
/// # Errors
///
/// Propagates any error from [`typed_capacitors`].
pub fn of_typed_cards(cards: &Cards, nets: &HashSet<String>) -> Result<Vec<(Pair, f64)>, Raised> {
    Ok(sum_capacitances(typed_capacitors(cards)?, nets))
}
