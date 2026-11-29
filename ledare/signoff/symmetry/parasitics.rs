// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The extracted wiring capacitance of each pair of nets, as ledare/layout's
//! parasitics.py's `capacitances` gives it for the symmetry check.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::Raised;
use crate::cards::Card;
use net_names as names;

/// The total wiring capacitance of each unordered pair of nets, in farads,
/// of an extracted netlist's `cards`, whose nets are `nets`, in the order
/// that the pairs are first met: a pair of one net where a capacitor's ends
/// are on one. Each pair's femtofarads are summed in the cards' order, then
/// made farads, as parasitics.py sums and scales them.
pub fn capacitances(
    cards: &[Card<'_>],
    nets: &HashSet<String>,
) -> Result<Vec<(BTreeSet<String>, f64)>, Raised> {
    let mut totals: Vec<(BTreeSet<String>, f64)> = Vec::new();
    let mut at: HashMap<BTreeSet<String>, usize> = HashMap::new();
    for (a, b, femtofarads) in names::capacitors(cards)? {
        let pair: BTreeSet<String> = [names::net(&a, nets), names::net(&b, nets)]
            .into_iter()
            .collect();
        match at.get(&pair) {
            Some(&index) => totals[index].1 += femtofarads,
            None => {
                at.insert(pair.clone(), totals.len());
                totals.push((pair, 0.0 + femtofarads));
            }
        }
    }
    Ok(totals
        .into_iter()
        .map(|(pair, value)| (pair, value * 1e-15))
        .collect())
}
