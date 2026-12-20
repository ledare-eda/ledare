// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! DC solves on one connected resistor network. Node zero is the
//! reference. No DC load at any of the other nodes except the specified
//! current injections. The same factor can serve several partitions.

use std::collections::{BTreeMap, BTreeSet};

/// Two local node indices and a resistance in ohms.
pub(super) type Resistor = (usize, usize, f64);

/// Local node and number of terminal contacts on it, one group per column.
pub(super) type Group = Vec<(usize, usize)>;

struct Star {
    node: usize,
    resistance: f64,
    shares: Vec<(usize, f64)>,
}

pub(super) struct Factor<'a> {
    edges: &'a [Resistor],
    stars: Vec<Star>,
}

fn add(graph: &mut [BTreeMap<usize, f64>], a: usize, b: usize, g: f64) {
    if a != b {
        *graph[a].entry(b).or_default() += g;
        *graph[b].entry(a).or_default() += g;
    }
}

impl<'a> Factor<'a> {
    // At a pivot i, neighbor j gets the fraction gij / sum(gik) of
    // the injected current. Eliminating i adds a positive conductance
    // between every pair of its neighbors. Avoid subtracting two nearly
    // equal conductances and keep the original graph for a residual check.
    pub(super) fn new(n: usize, edges: &'a [Resistor]) -> Option<Self> {
        let mut graph = vec![BTreeMap::new(); n];
        for &(a, b, resistance) in edges {
            add(&mut graph, a, b, resistance.recip());
        }
        let mut queue: BTreeSet<_> = (1..n).map(|i| (graph[i].len(), i)).collect();
        let mut stars = Vec::with_capacity(n);
        while let Some((degree, node)) = queue.pop_first() {
            // Avoid quadratic fill on a dense net. A refused net keeps
            // its original wiring.
            if degree == 0 || degree > 48 {
                return None;
            }
            let incident = std::mem::take(&mut graph[node]);
            let resistance = incident.values().sum::<f64>().recip();
            if resistance <= 0. || !resistance.is_finite() {
                return None;
            }
            let mut shares = Vec::with_capacity(degree);
            for (&j, &g) in &incident {
                if j != 0 {
                    queue.remove(&(graph[j].len(), j));
                }
                graph[j].remove(&node);
                for &(k, fraction) in &shares {
                    add(&mut graph, j, k, g * fraction);
                }
                shares.push((j, g * resistance));
            }
            for &j in incident.keys().filter(|&&j| j != 0) {
                queue.insert((graph[j].len(), j));
            }
            stars.push(Star {
                node,
                resistance,
                shares,
            });
        }
        Some(Self { edges, stars })
    }

    /// Response in volts to one amp across a group's contacts, drawn
    /// back at node zero. Check Kirchhoff's law at the original nodes.
    pub(super) fn solve(&self, group: &Group) -> Option<Vec<f64>> {
        let total = group.iter().map(|&(_, w)| w).sum::<usize>() as f64;
        let mut drop = vec![0.; self.stars.len() + 1];
        for &(i, w) in group {
            drop[i] = w as f64 / total;
        }
        let mut residual = drop.clone();
        residual[0] = -1.;
        for star in &self.stars {
            let current = drop[star.node];
            for &(j, share) in &star.shares {
                drop[j] += share * current;
            }
            drop[star.node] = current * star.resistance;
        }
        drop[0] = 0.;
        for star in self.stars.iter().rev() {
            for &(j, share) in &star.shares {
                drop[star.node] += share * drop[j];
            }
        }
        for &(a, b, r) in self.edges {
            let current = (drop[a] - drop[b]) / r;
            residual[a] -= current;
            residual[b] += current;
        }
        residual.iter().all(|v| v.abs() <= 1e-8).then_some(drop)
    }
}

/// Invert the small impedance matrix by solving for each basis vector
/// with the same Cholesky factor. Only positive definite responses qualify.
pub(super) fn inverse(z: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = z.len();
    let mut l = vec![vec![0.; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let xy: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            let d = (z[i][j] + z[j][i]) * 0.5 - xy;
            l[i][j] = if i == j {
                if !d.is_finite() || d <= 1e-12 * z[i][i] {
                    return None;
                }
                d.sqrt()
            } else {
                d / l[j][j]
            };
        }
    }
    let mut y = vec![vec![0.; n]; n];
    for (column, x) in y.iter_mut().enumerate() {
        x[column] = 1.;
        for i in column..n {
            let dot: f64 = (column..i).map(|j| x[j] * l[i][j]).sum();
            x[i] = (x[i] - dot) / l[i][i];
        }
        for i in (0..n).rev() {
            let dot: f64 = (i + 1..n).map(|j| x[j] * l[j][i]).sum();
            x[i] = (x[i] - dot) / l[i][i];
        }
    }
    Some(y)
}
