// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Typed-card parasitic capacitors and unordered-pair wiring capacitances.
//!
//! Delegates flat schematic net names and extracted node resolution to
//! `net_names::{flat_nets, net}` (`//ledare/circuit:net_names_rust`), keeping
//! only typed-card `capacitors` and pair `capacitances` (from
//! `ledare/layout/names.py` / `parasitics.py`, left for step 4 to fold with
//! sign-off's symmetry check).

use std::collections::{HashMap, HashSet};
use std::fmt;

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::card;

/// Why reading parasitic capacitors failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NetNamesError(pub(crate) String);

impl fmt::Display for NetNamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetNamesError {}

/// An unordered pair of net names, canonicalized so `(a, b)` and `(b, a)` share
/// one key, matching `frozenset((a, b))`.
pub(crate) fn pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// The capacitors of an extracted netlist's typed `cards`: their two nodes and
/// value in femtofarads (`names.py`'s `capacitors`).
pub(crate) fn capacitors(cards: &Cards) -> Result<Vec<(String, String, f64)>, NetNamesError> {
    let mut found = Vec::new();
    for card in &cards.cards {
        let Some(card::Element::Capacitor(cap)) = &card.element else {
            continue;
        };
        let [a, b] = match cap.nets.as_slice() {
            [a, b] => [a, b],
            other if other.len() < 2 => {
                return Err(NetNamesError(format!(
                    "not enough values to unpack (expected 2, got {})",
                    other.len()
                )));
            }
            _ => {
                return Err(NetNamesError(
                    "too many values to unpack (expected 2)".to_string(),
                ));
            }
        };
        let femtofarads =
            circuit_cards::number(&cap.value, -15).map_err(|error| NetNamesError(error.0))?;
        found.push((a.clone(), b.clone(), femtofarads));
    }
    Ok(found)
}

/// Total wiring capacitance in farads for each unordered pair of resolved nets
/// (`parasitics.py`'s `capacitances`).
///
/// Femtofarads for each pair are summed starting from `0.0` in the order of
/// `cards.cards`, then scaled by `* 1e-15`, matching Python's arithmetic.
pub(crate) fn capacitances(
    cards: &Cards,
    nets: &HashSet<String>,
) -> Result<HashMap<(String, String), f64>, NetNamesError> {
    let mut totals: HashMap<(String, String), f64> = HashMap::new();
    for (a, b, femtofarads) in capacitors(cards)? {
        let key = pair_key(&net_names::net(&a, nets), &net_names::net(&b, nets));
        *totals.entry(key).or_insert(0.0) += femtofarads;
    }
    Ok(totals
        .into_iter()
        .map(|(pair, value)| (pair, value * 1e-15))
        .collect())
}
