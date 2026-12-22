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

pub(super) struct Star {
    pub node: usize,
    pub resistance: f64,
    pub shares: Vec<(usize, f64)>,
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

/// Positive conductances and a deterministic minimum-degree queue. Only
/// queued nodes can be eliminated, so arbitrary terminals can remain.
pub(super) struct Mesh {
    pub rows: Vec<BTreeMap<usize, f64>>,
    queue: BTreeSet<(usize, usize)>,
}

impl Mesh {
    pub(super) fn new(n: usize, edges: &[Resistor], eligible: impl Fn(usize) -> bool) -> Self {
        let mut rows = vec![BTreeMap::new(); n];
        for &(a, b, resistance) in edges {
            add(&mut rows, a, b, resistance.recip());
        }
        let queue = (0..n)
            .filter(|&i| eligible(i))
            .map(|i| (rows[i].len(), i))
            .collect();
        Self { rows, queue }
    }

    /// Pull simple chains from the schematic root to a fixed contact
    /// out of the degree queue. Visit each from the root, so a delay
    /// cutoff cannot pick opposite ends of two identical chains just
    /// because their internal nodes sort in opposite orders.
    pub(super) fn take_branches(&mut self, fixed: &[bool]) -> Vec<usize> {
        assert_eq!(fixed.first(), Some(&true));
        let mut order = Vec::new();
        for &start in self.rows[0].keys() {
            let at = order.len();
            let (mut last, mut i) = (0, start);
            while !fixed[i] && self.rows[i].len() == 2 {
                order.push(i);
                let next = self.rows[i].keys().copied().find(|&j| j != last).unwrap();
                (last, i) = (i, next);
            }
            if i == 0 || !fixed[i] {
                // A loop back to the root, a stub or part of a larger mesh.
                order.truncate(at);
            }
        }
        for &i in &order {
            self.queue.remove(&(2, i));
        }
        order
    }

    /// The caller can stop at a fill limit or reject a pivot. A
    /// rejected node stays in the network, out of the queue.
    pub(super) fn pop(&mut self) -> Option<(usize, usize)> {
        self.queue.pop_first()
    }

    pub(super) fn resistance(&self, node: usize) -> Option<f64> {
        let r = self.rows[node].values().sum::<f64>().recip();
        (r.is_finite() && r > 0.).then_some(r)
    }

    // At a pivot i, neighbor j gets the fraction gij / sum(gik) of
    // the injected current. Eliminating i adds a positive conductance
    // between every pair of its neighbors. Avoid subtracting two nearly
    // equal conductances and keep the original graph for a residual check.
    pub(super) fn eliminate(&mut self, node: usize, resistance: f64) -> Option<Star> {
        let incident = std::mem::take(&mut self.rows[node]);
        let mut shares = Vec::with_capacity(incident.len());
        let mut update = Vec::with_capacity(incident.len());
        for (&j, &g) in &incident {
            if self.queue.remove(&(self.rows[j].len(), j)) {
                update.push(j);
            }
            self.rows[j].remove(&node);
            for &(k, fraction) in &shares {
                let added: f64 = g * fraction;
                if !added.is_finite() || added <= 0. {
                    return None;
                }
                add(&mut self.rows, j, k, added);
            }
            shares.push((j, g * resistance));
        }
        for j in update {
            self.queue.insert((self.rows[j].len(), j));
        }
        Some(Star {
            node,
            resistance,
            shares,
        })
    }
}

impl<'a> Factor<'a> {
    pub(super) fn new(n: usize, edges: &'a [Resistor]) -> Option<Self> {
        let mut mesh = Mesh::new(n, edges, |i| i != 0);
        let mut stars = Vec::with_capacity(n);
        while let Some((degree, node)) = mesh.pop() {
            if degree == 0 || degree > 48 {
                return None;
            }
            stars.push(mesh.eliminate(node, mesh.resistance(node)?)?);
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
        self.unit(drop)
    }

    /// The non-reference entries are fractions of a nonnegative load,
    /// summing to one. The total leaves at the reference.
    pub(super) fn unit(&self, mut drop: Vec<f64>) -> Option<Vec<f64>> {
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
