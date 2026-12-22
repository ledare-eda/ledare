// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Partial elimination on the wires left by a fit. Keep *every* terminal,
//! including all individual contacts of matched devices. Use the same
//! conductance fractions to interpolate the eliminated nodes' voltages.
//!
//! The order must commute with relabeling the wire. Take equal-priority
//! pivots together on a snapshot. They are either independent stars or
//! directly connected pairs. Leave larger tied components in place.

use std::collections::{BTreeMap, BTreeSet};

use super::fit::Fit;
use super::solve::{Mesh, Resistor, Star};

const PATH_SECONDS: f64 = 1e-13;
const MAX_DEGREE: usize = 12;
const MAX_SUPPORT: usize = 64;

type Row = BTreeMap<usize, f64>;

// Sum the same set of values in the same order even when the contributing
// nodes have changed places. This also applies at a delay cutoff.
fn sum(mut values: Vec<f64>) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    values.into_iter().sum()
}

// After current degree, prefer short paths from the schematic root,
// then low initial RC and load. All values are nonnegative. None of the
// three secondary keys changes during elimination.
fn priorities(rows: &[Row], load: &[f64]) -> Vec<(usize, u64, u64)> {
    let mut distance = vec![usize::MAX; rows.len()];
    let mut todo = vec![0];
    distance[0] = 0;
    for k in 0..rows.len() {
        let i = todo[k];
        for &j in rows[i].keys() {
            if distance[j] == usize::MAX {
                distance[j] = distance[i] + 1;
                todo.push(j);
            }
        }
    }
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let rc = load[i] / sum(row.values().copied().collect());
            (distance[i], rc.to_bits(), load[i].to_bits())
        })
        .collect()
}

// Accumulate the changes before editing the mesh. Different pivots
// can touch the same edge and feed the same load.
#[derive(Default)]
struct Batch {
    // Additional conductances and loads as positive f64 bits for sorting.
    links: Vec<(usize, usize, u64)>,
    loads: Vec<(usize, u64, u64)>,
    stars: Vec<Star>,
}

impl Batch {
    fn link(&mut self, i: usize, j: usize, g: f64) -> Option<()> {
        if !g.is_finite() || g <= 0. {
            return None;
        }
        self.links.push((i.min(j), i.max(j), g.to_bits()));
        Some(())
    }

    fn single(&mut self, node: usize, row: &Row, load: f64, arrival: f64) -> Option<()> {
        let r = sum(row.values().copied().collect()).recip();
        if !r.is_finite() || r <= 0. {
            return None;
        }
        let delay = arrival + load * r;
        if !delay.is_finite() || delay > PATH_SECONDS {
            return Some(());
        }
        let mut shares = Vec::with_capacity(row.len());
        for (&j, &g) in row {
            // Keep each product identical if the endpoints swap.
            for (&k, &h) in row.range(..j) {
                self.link(j, k, g.max(h) * (g.min(h) * r))?;
            }
            let share = g * r;
            shares.push((j, share));
            self.loads
                .push((j, (load * share).to_bits(), delay.to_bits()));
        }
        self.stars.push(Star {
            node,
            resistance: r,
            shares,
        });
        Some(())
    }

    // Eliminate two adjacent pivots without choosing one of them first.
    // The local conductance matrix has rows [a + c, -c] and [-c, b + c].
    // Write its inverse as [[p, t], [t, q]]. The determinant below has
    // no cancellation, even for a very conductive link between the two.
    fn pair(
        &mut self,
        i: usize,
        j: usize,
        rows: &[Row],
        load: &[f64],
        arrival: &[f64],
    ) -> Option<()> {
        let mut ends = BTreeMap::<usize, (f64, f64)>::new();
        for (&k, &g) in &rows[i] {
            if k != j {
                ends.entry(k).or_default().0 = g;
            }
        }
        for (&k, &g) in &rows[j] {
            if k != i {
                ends.entry(k).or_default().1 = g;
            }
        }
        if ends.len() > MAX_DEGREE {
            return Some(());
        }
        let a = sum(ends.values().map(|e| e.0).collect());
        let b = sum(ends.values().map(|e| e.1).collect());
        let c = rows[i][&j];
        let det = a * b + c * (a + b);
        if !det.is_finite() || det <= 0. {
            return None;
        }
        let (p, q, t) = ((b + c) / det, (a + c) / det, c / det);
        let x = arrival[i] + (p * load[i] + t * load[j]);
        let y = arrival[j] + (q * load[j] + t * load[i]);
        let delay = x.max(y);
        if !x.is_finite() || !y.is_finite() || delay > PATH_SECONDS {
            return Some(());
        }
        let mut left = Vec::new();
        let mut right = Vec::new();
        for (&k, &(u, v)) in &ends {
            // Voltage weights also distribute charge, by reciprocity.
            let (f, g) = (p * u + t * v, q * v + t * u);
            if !f.is_finite() || !g.is_finite() || f <= 0. || g <= 0. {
                return None;
            }
            left.push((k, f));
            right.push((k, g));
            self.loads
                .push((k, (load[i] * f + load[j] * g).to_bits(), delay.to_bits()));
            for (&h, &(w, z)) in ends.range(..k) {
                self.link(k, h, (p * (u * w) + q * (v * z)) + t * (u * z + v * w))?;
            }
        }
        self.stars.push(Star {
            node: i,
            resistance: p,
            shares: left,
        });
        self.stars.push(Star {
            node: j,
            resistance: q,
            shares: right,
        });
        Some(())
    }
}

fn eliminate(rows: &mut [Row], fixed: &[bool], mut load: Vec<f64>) -> Option<Vec<Star>> {
    let keys = priorities(rows, &load);
    let mut queue: BTreeSet<_> = (0..rows.len())
        .filter(|&i| !fixed[i])
        .map(|i| (rows[i].len(), keys[i], i))
        .collect();
    let mut arrival = vec![0_f64; rows.len()];
    let mut stars = Vec::new();
    let mut tied = vec![false; rows.len()];
    while let Some((degree, key, i)) = queue.pop_first() {
        if degree > MAX_DEGREE {
            break;
        }
        let mut group = vec![i];
        while let Some(&(d, k, j)) = queue.first() {
            if (degree, key) != (d, k) {
                break;
            }
            queue.pop_first();
            group.push(j);
        }
        for &node in &group {
            tied[node] = true;
        }
        let mut batch = Batch::default();
        for &node in &group {
            let mut peers = rows[node].keys().copied().filter(|&j| tied[j]);
            if let Some(j) = peers.next() {
                // The index comparison only avoids visiting a pair twice.
                if node < j
                    && peers.next().is_none()
                    && rows[j].keys().all(|&k| k == node || !tied[k])
                {
                    batch.pair(node, j, rows, &load, &arrival)?;
                }
            } else {
                batch.single(node, &rows[node], load[node], arrival[node])?;
            }
        }
        for node in group {
            tied[node] = false;
        }
        let mut update = Vec::new();
        for star in &batch.stars {
            let node = star.node;
            for &(j, _) in &star.shares {
                if queue.remove(&(rows[j].len(), keys[j], j)) {
                    update.push(j);
                }
                rows[j].remove(&node);
            }
            rows[node].clear();
        }
        // Every incident capacitor counted in full at both of its ends
        // enters the load. Propagate it and the longest path through an
        // eliminated neighbor. This screen limits local time scales.
        batch.loads.sort_unstable();
        for (j, q, t) in batch.loads {
            load[j] += f64::from_bits(q);
            arrival[j] = arrival[j].max(f64::from_bits(t));
        }
        batch.links.sort_unstable();
        for (i, j, g) in batch.links {
            *rows[i].entry(j).or_default() += f64::from_bits(g);
            *rows[j].entry(i).or_default() += f64::from_bits(g);
        }
        for j in update {
            queue.insert((rows[j].len(), keys[j], j));
        }
        stars.extend(batch.stars);
    }
    Some(stars)
}

pub(super) fn fit(edges: &[Resistor], fixed: &[bool], load: Vec<f64>) -> Option<Fit> {
    let n = fixed.len();
    let mut mesh = Mesh::new(n, edges, |_| false);
    let stars = eliminate(&mut mesh.rows, fixed, load)?;
    if stars.is_empty() {
        return None;
    }
    let mut resistors = Vec::new();
    for (i, row) in mesh.rows.iter().enumerate() {
        for (&j, &g) in row.range(i + 1..) {
            let r = g.recip();
            if !r.is_finite() || r < magic_netlist::LEAST_OHMS {
                return None;
            }
            resistors.push((i, j, r));
        }
    }
    // Even low-degree stars can leave a clique among the contacts.
    // Charge fill to this wire, after parallel edges have combined.
    if resistors.len() > edges.len() {
        return None;
    }
    Some(Fit {
        terminals: vec![],
        resistors,
        weights: interpolation(n, &stars)?,
    })
}

// A pivot's voltage is the conductance-weighted mean of its neighbors'.
// Back-substitute once so charge is transported directly to the final
// nodes. Retain the complete support or decline this wire.
fn interpolation(n: usize, stars: &[Star]) -> Option<Vec<Vec<(usize, f64)>>> {
    let mut weights: Vec<_> = (0..n).map(|i| vec![(i, 1.)]).collect();
    for star in stars.iter().rev() {
        let mut row = BTreeMap::<usize, Vec<f64>>::new();
        for &(i, fraction) in &star.shares {
            for &(j, w) in &weights[i] {
                let part = fraction * w;
                if part == 0. {
                    return None;
                }
                row.entry(j).or_default().push(part);
            }
        }
        let row: Vec<_> = row.into_iter().map(|(i, t)| (i, sum(t))).collect();
        if row.iter().any(|&(_, w)| w <= 0.) {
            return None;
        }
        let total = sum(row.iter().map(|&(_, f)| f).collect());
        if row.len() > MAX_SUPPORT || !total.is_finite() || (total - 1.).abs() > 1e-9 {
            return None;
        }
        weights[star.node] = row.into_iter().map(|(i, w)| (i, w / total)).collect();
    }
    Some(weights)
}
