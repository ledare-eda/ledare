// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Partial elimination on the wires left by a fit. Keep *every* terminal,
//! including all individual contacts of matched devices. Use the same
//! conductance fractions to interpolate the eliminated nodes' voltages.

use std::collections::BTreeMap;

use super::fit::Fit;
use super::solve::{Mesh, Resistor, Star};

const PATH_SECONDS: f64 = 1e-13;
const MAX_DEGREE: usize = 12;
const MAX_SUPPORT: usize = 64;

pub(super) fn fit(edges: &[Resistor], fixed: &[bool], mut load: Vec<f64>) -> Option<Fit> {
    let n = fixed.len();
    let mut mesh = Mesh::new(n, edges, |i| !fixed[i]);
    let mut arrival = vec![0_f64; n];
    let mut stars = Vec::new();
    // Both ends stay put. Eliminating a series node leaves the next
    // one at degree two and has no effect on any other branch's pivots.
    let mut branches = mesh.take_branches(fixed).into_iter();
    while let Some((degree, node)) = branches.next().map(|i| (2, i)).or_else(|| mesh.pop()) {
        if degree > MAX_DEGREE {
            break;
        }
        let r = mesh.resistance(node)?;
        // Count each incident capacitor in full at both ends. Propagate
        // this load and the longest path through an eliminated neighbor.
        // This is a local time-scale screen, not an error bound.
        let delay = arrival[node] + load[node] * r;
        if !delay.is_finite() || delay > PATH_SECONDS {
            continue;
        }
        let star = mesh.eliminate(node, r)?;
        for &(j, share) in &star.shares {
            load[j] += load[node] * share;
            arrival[j] = arrival[j].max(delay);
        }
        stars.push(star);
    }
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
// nodes. Suppress only negligible shares and renormalize every row.
fn interpolation(n: usize, stars: &[Star]) -> Option<Vec<Vec<(usize, f64)>>> {
    let mut weights: Vec<_> = (0..n).map(|i| vec![(i, 1.)]).collect();
    for star in stars.iter().rev() {
        let mut row = BTreeMap::<usize, f64>::new();
        for &(i, fraction) in &star.shares {
            for &(j, w) in &weights[i] {
                *row.entry(j).or_default() += fraction * w;
            }
        }
        row.retain(|_, w| *w >= 1e-12);
        let total: f64 = row.values().sum();
        if row.len() > MAX_SUPPORT || !total.is_finite() || (total - 1.).abs() > 1e-9 {
            return None;
        }
        weights[star.node] = row.into_iter().map(|(i, w)| (i, w / total)).collect();
    }
    Some(weights)
}
