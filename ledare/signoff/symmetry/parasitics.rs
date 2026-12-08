// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extracted wiring capacitance of each pair of nets, as ledare/layout's
//! parasitics.py's `capacitances` gives it for the symmetry check, via the
//! shared `capacitances` crate (`//ledare/circuit:capacitances_rust`).

use std::collections::{BTreeSet, HashSet};

use crate::Raised;
use crate::cards::Card;

/// The total wiring capacitance of each unordered pair of nets, in farads,
/// of an extracted netlist's `cards`, whose nets are `nets`, in the order
/// that the pairs are first met: a pair of one net where a capacitor's ends
/// are on one. Each pair's femtofarads are summed in the cards' order, then
/// made farads, as parasitics.py sums and scales them.
pub fn capacitances(
    cards: &[Card<'_>],
    nets: &HashSet<String>,
) -> Result<Vec<(BTreeSet<String>, f64)>, Raised> {
    Ok(capacitances::of_cards(cards, nets)?
        .into_iter()
        .map(|((a, b), farads)| ([a, b].into_iter().collect(), farads))
        .collect())
}
