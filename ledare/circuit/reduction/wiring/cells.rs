// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A tie need not leave an entire bank of identical fingers unreduced.
//! Form a quotient only if the resistive mesh is equitable and each
//! cell carries equal loads under every electrode drive.

use super::{
    BTreeMap, BTreeSet, Method, Pins, Plan, Role,
    emit::Rewrite,
    fit::{self, Fit},
    solve::{Group, Resistor},
};

pub(super) struct Cells {
    index: Vec<usize>,
    taps: Vec<String>,
}

impl Cells {
    pub(super) fn group(
        nodes: &[&str],
        colors: &[usize],
        pins: &Pins,
        taken: &BTreeSet<String>,
    ) -> Self {
        // Profiles only refine a tie. Comparing the names of two
        // owners would not commute with a schematic renaming.
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for (&node, &color) in nodes.iter().zip(colors) {
            if let Some(&(owner, role, w)) = pins.get(node)
                && role != Role::Separate
            {
                owners.entry(owner).or_default().push((color, role, w));
            }
        }
        for v in owners.values_mut() {
            v.sort_unstable();
        }
        // Intern each profile once. A large bank can have thousands of
        // contacts sharing one long vector.
        let profiles: BTreeSet<_> = owners.values().collect();
        let ordinal: BTreeMap<_, _> = profiles
            .into_iter()
            .enumerate()
            .map(|(i, v)| (v, i))
            .collect();
        let owner_id: BTreeMap<_, _> = owners.iter().map(|(&o, v)| (o, ordinal[v])).collect();
        let mut ids: Vec<_> = (0..nodes.len()).collect();
        let key = |i: usize| {
            let profile = pins
                .get(nodes[i])
                .filter(|p| p.1 != Role::Separate)
                .map(|p| owner_id[p.0]);
            (colors[i], profile)
        };
        ids.sort_unstable_by_key(|&i| key(i));
        let mut index = vec![0; nodes.len()];
        let mut taps = Vec::new();
        let mut serial = 0usize;
        for cell in ids.chunk_by(|&i, &j| key(i) == key(j)) {
            for &i in cell {
                index[i] = taps.len();
            }
            if let &[i] = cell {
                taps.push(nodes[i].to_owned());
                continue;
            }
            // This tap represents the whole cell. No member is the
            // distinguished survivor. Avoid even case-only collisions.
            // Probe and meter resolution strips exactly one letter
            // and decimal digits (net_names::net). Advance a single
            // counter for the whole wire, including skipped names.
            loop {
                serial += 1;
                let tap = format!("{}.z{serial}", nodes[0]);
                if !taken.contains(&tap.to_ascii_lowercase()) {
                    taps.push(tap);
                    break;
                }
            }
        }
        Self { index, taps }
    }

    pub(super) fn project<'a>(
        &'a self,
        plan: &Plan,
        nodes: &[&'a str],
        output: &mut Rewrite<'a>,
        sparse: bool,
    ) -> Option<()> {
        if self.taps.len() >= nodes.len() {
            return None;
        }
        let n = self.taps.len();
        let mut edges = BTreeMap::<_, Vec<_>>::new();
        let mut incidence = vec![Vec::new(); nodes.len()];
        for (i, j, r) in plan.edges(nodes) {
            let (a, b) = (self.index[i], self.index[j]);
            if a != b {
                edges.entry((a.min(b), a.max(b))).or_default().push(r);
                incidence[i].push((b, r.to_bits()));
                incidence[j].push((a, r.to_bits()));
            }
        }
        let mut witness = vec![None; n];
        let mut bank = Group::new();
        let mut electrode = None;
        let mut merged = false;
        for (i, &node) in nodes.iter().enumerate().skip(1) {
            let a = self.index[i];
            incidence[i].sort_unstable();
            let pin = plan.pins.get(node).copied();
            let fixed = plan.observed.contains(node) || matches!(pin, Some((_, Role::Separate, _)));
            // The sparse model uses only the quotient. A singleton
            // observation survives that step. A subsequent ladder could
            // remove it even when it is on no device terminal.
            if !sparse {
                if fixed {
                    return None;
                }
                if let Some((owner, role, w)) = pin {
                    if electrode
                        .replace((owner, role))
                        .is_some_and(|x| x != (owner, role))
                    {
                        return None;
                    }
                    bank.push((a, w));
                }
            }
            if let Some(j) = witness[a] {
                if fixed
                    || plan.observed.contains(nodes[j])
                    || plan.pins.get(nodes[j]).copied() != pin
                    || incidence[i] != incidence[j]
                {
                    return None;
                }
                merged |= pin.is_some();
            } else {
                witness[a] = Some(i);
            }
        }
        if !merged {
            return None;
        }
        let mut links = Vec::<Resistor>::new();
        for ((i, j), mut parts) in edges {
            parts.sort_unstable_by(f64::total_cmp);
            let r = parts.into_iter().map(f64::recip).sum::<f64>().recip();
            if !r.is_finite() || r < magic_netlist::LEAST_OHMS {
                return None;
            }
            links.push((i, j, r));
        }
        bank.sort_unstable();
        let mut group = Group::new();
        for cell in bank.chunk_by(|a, b| a.0 == b.0) {
            group.push((cell[0].0, cell[0].1 * cell.len()));
        }
        let model = if sparse {
            None
        } else {
            fit::fit(n, &links, &[group], Method::Ladder, None)
        };
        let fitted = model.unwrap_or_else(|| Fit {
            terminals: Vec::new(),
            resistors: links,
            weights: (0..n).map(|i| vec![(i, 1.)]).collect(),
        });
        let mut to: Vec<_> = (0..n).collect();
        for (i, j) in fitted.terminals {
            to[i] = j;
        }
        let names: Vec<_> = self.taps.iter().map(String::as_str).collect();
        let weights = self
            .index
            .iter()
            .map(|&j| fitted.weights[j].clone())
            .collect();
        let terminals = self
            .index
            .iter()
            .enumerate()
            .map(|(i, &j)| (i, to[j]))
            .collect();
        output.insert_onto(
            nodes,
            &names,
            Fit {
                weights,
                terminals,
                resistors: fitted.resistors,
            },
        );
        Some(())
    }
}
