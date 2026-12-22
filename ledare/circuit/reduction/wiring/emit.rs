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
fn excess<'a>(left: &[(&'a str, f64)], right: &[(&str, f64)], floor: f64) -> Vec<(&'a str, f64)> {
    left.iter()
        .filter_map(|&(node, share)| {
            let common = right
                .iter()
                .find(|&&(n, _)| n == node)
                .map_or(0., |&(_, f)| f);
            let delta = share - common;
            (delta > floor).then_some((node, delta))
        })
        .collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Connection {
    Contact(usize, usize),
    Weight(usize, usize),
    Resistor(usize, usize),
}

#[derive(Default)]
pub(super) struct Rewrite<'a> {
    complete: bool,
    terminals: BTreeMap<&'a str, &'a str>,
    resistors: Vec<(&'a str, &'a str, f64)>,
    weights: BTreeMap<&'a str, Vec<(&'a str, f64)>>,
}

impl<'a> Rewrite<'a> {
    // The energy estimate for the interior pass uses the complete
    // difference of the harmonic interpolation rows. Keep every share.
    pub(super) fn interior() -> Self {
        Self {
            complete: true,
            ..Default::default()
        }
    }

    // Compare a proposed rewrite using electrical positions within the
    // wire. A tap named after a surviving contact is identified instead
    // by the first device contact that drives it. Otherwise choosing a
    // different alias for the same tap would invalidate the comparison.
    fn signature(
        &self,
        names: &[&str],
        pins: &super::Pins,
        adjacency: &BTreeMap<&str, Vec<(&str, f64)>>,
    ) -> Option<Vec<(Connection, f64)>> {
        let mut ids = BTreeMap::new();
        ids.insert(names[0], 0usize);
        for (i, &n) in names.iter().enumerate().skip(1) {
            if pins.contains_key(n) {
                ids.entry(self.terminals.get(n).copied().unwrap_or(n))
                    .or_insert(i);
            }
        }
        for (i, &n) in names.iter().enumerate().skip(1) {
            ids.entry(n).or_insert(names.len() + i);
        }
        let mut out = Vec::new();
        for (i, &n) in names.iter().enumerate() {
            if pins.contains_key(n) {
                let mapped = self.terminals.get(n).copied().unwrap_or(n);
                out.push((Connection::Contact(i, *ids.get(mapped)?), 1.));
            }
            if let Some(row) = self.weights.get(n) {
                for &(dst, f) in row {
                    if f > 1e-6 {
                        out.push((Connection::Weight(i, *ids.get(dst)?), f));
                    }
                }
            }
            if let Some(ends) = adjacency.get(n) {
                for &(b, r) in ends {
                    let j = *ids.get(b)?;
                    let h = ids[n];
                    if j > h {
                        out.push((Connection::Resistor(h, j), r));
                    }
                }
            }
        }
        out.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        Some(out)
    }

    // If the reductions disagree, withdraw all of them before moving
    // any capacitor. Preserve the differences in the source circuit.
    // Sibling fits need only agree within screening tolerances. No
    // resistance or interpolation coefficient is averaged across wires.
    pub(super) fn reconcile(&mut self, plan: &super::Plan) {
        if plan.order.peers.is_empty() || self.weights.is_empty() {
            return;
        }
        let mut connected = BTreeMap::<_, Vec<_>>::new();
        let mut pending = Vec::new();
        let mut adjacency = BTreeMap::<_, Vec<_>>::new();
        for &(a, b, x) in &self.resistors {
            adjacency.entry(a).or_default().push((b, x));
            adjacency.entry(b).or_default().push((a, x));
        }
        for group in &plan.order.peers {
            let first = group.wires[0][0];
            for names in &group.wires[1..] {
                connected.entry(first).or_default().push(names[0]);
                connected.entry(names[0]).or_default().push(first);
            }
            let same = || {
                // Check the whole range. Comparing to just one arm
                // could let its name break a three-way near tie.
                let mark = |wire: &[&str]| self.signature(wire, &plan.pins, &adjacency);
                let mut range: Vec<_> = mark(&group.wires[0])?
                    .into_iter()
                    .map(|(key, x)| (key, x, x))
                    .collect();
                for names in &group.wires[1..] {
                    let other = mark(names)?;
                    if range.len() != other.len() {
                        return None;
                    }
                    for ((key, lo, hi), (other, y)) in range.iter_mut().zip(other) {
                        if *key != other {
                            return None;
                        }
                        *lo = lo.min(y);
                        *hi = hi.max(y);
                        let tolerance = match key {
                            Connection::Weight(_, _) => 5e-5,
                            Connection::Resistor(_, _) => 5e-5 * *hi,
                            Connection::Contact(_, _) => 0.,
                        };
                        if *hi - *lo > tolerance {
                            return None;
                        }
                    }
                }
                Some(())
            };
            if group.tied || same().is_none() {
                pending.push(first);
            }
        }
        // A group on the original circuit may overlap a group on the
        // partially reduced circuit. A withdrawal must reach both,
        // independent of which comparison happened to run first.
        let mut excluded = BTreeSet::new();
        while let Some(root) = pending.pop() {
            if excluded.contains(root) {
                continue;
            }
            pending.extend(connected.remove(root).unwrap_or_default());
            for &n in &plan.nets[root] {
                excluded.insert(n);
                if let Some(tap) = self.terminals.remove(n) {
                    excluded.insert(tap);
                }
                if let Some(row) = self.weights.remove(n) {
                    excluded.extend(row.into_iter().map(|(a, _)| a));
                }
            }
        }
        self.resistors
            .retain(|(a, b, _)| !excluded.contains(a) && !excluded.contains(b));
    }

    pub(super) fn insert(&mut self, names: &[&'a str], fit: Fit) {
        self.insert_onto(names, names, fit);
    }

    pub(super) fn insert_onto(&mut self, names: &[&'a str], to: &[&'a str], fit: Fit) {
        for (i, j) in fit.terminals {
            self.terminals.insert(names[i], to[j]);
        }
        for (i, j, r) in fit.resistors {
            self.resistors.push((to[i], to[j], r));
        }
        for (&name, shares) in names.iter().zip(fit.weights) {
            self.weights
                .insert(name, shares.into_iter().map(|(i, f)| (to[i], f)).collect());
        }
    }

    // A whole wire can be held by the measurement. Leave its passive
    // cards in place. A coupling to another wire may still move at the
    // far end. The caller supplies complete resistor-connected wires.
    pub(super) fn retain_wires(&mut self, held: &BTreeSet<&str>) {
        if held.is_empty() {
            return;
        }
        for &name in held {
            debug_assert!(!self.terminals.contains_key(name));
            self.weights.remove(name);
        }
        debug_assert!(
            self.resistors
                .iter()
                .all(|(a, b, _)| !held.contains(a) && !held.contains(b))
        );
    }

    pub(super) fn finish(self, original: &Cards) -> Result<Cards, String> {
        self.finish_with(original, |_| {})
    }

    pub(super) fn finish_with<'b>(
        self,
        original: &'b Cards,
        pack: impl FnOnce(&mut BTreeMap<(&'b str, &'b str), Vec<f64>>),
    ) -> Result<Cards, String>
    where
        'a: 'b,
    {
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
                    let floor = if self.complete { 0. } else { 1e-14 };
                    let positive = excess(wa, wb, floor);
                    let negative = excess(wb, wa, floor);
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
        pack(&mut caps);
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
