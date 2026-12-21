// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Approximate the voltage drops on each plate under the charging
//! currents induced by a unit ramp on each port, one port at a time.

use std::collections::BTreeMap;

use super::super::{
    fit::Fit,
    solve::{Factor, Resistor},
};

pub(super) type Matrix = Vec<Vec<f64>>;

pub(super) struct Wire {
    pub edges: Vec<Resistor>,
    /// Driven port, then node. Node zero is the plate's port.
    pub charge: Matrix,
}

pub(super) struct Array<'a> {
    wires: &'a [Wire],
    voltage: Vec<Matrix>,
    capacitance: Vec<f64>,
    loss: Matrix,
}

pub(super) struct Candidate {
    pub fits: Vec<Fit>,
    pub loss: f64,
    pub seconds: f64,
}

// Q = C H, U = G^-1 Q on the non-port rows, U = 0 at every port.
// The port admittance is s H'Q - s² Q'U + O(s³). Each column of Q
// on a single wire has one sign. Solve with normalized currents.
fn voltage(wire: &Wire) -> Option<Matrix> {
    let n = wire.charge[0].len();
    let factor = Factor::new(n, &wire.edges)?;
    wire.charge
        .iter()
        .map(|q| {
            let total: f64 = q[1..].iter().sum();
            if total == 0. {
                return Some(vec![0.; n]);
            }
            let mut unit = vec![0.; n];
            for i in 1..n {
                unit[i] = q[i] / total;
            }
            Some(factor.unit(unit)?.into_iter().map(|u| total * u).collect())
        })
        .collect()
}

// The contribution of a single wire to Q'U. Sum equal-sign products.
fn contribution(q: &Matrix, u: &Matrix) -> Matrix {
    q.iter()
        .map(|a| {
            u.iter()
                .map(|b| a.iter().zip(b).map(|(x, y)| x * y).sum())
                .collect()
        })
        .collect()
}

fn add(total: &mut Matrix, part: &Matrix, scale: f64) {
    for (a, b) in total.iter_mut().zip(part) {
        for (x, y) in a.iter_mut().zip(b) {
            *x += y * scale;
        }
    }
}

impl<'a> Array<'a> {
    pub(super) fn new(wires: &'a [Wire]) -> Option<Self> {
        let mut drops = Vec::new();
        let mut loss = vec![vec![0.; wires.len()]; wires.len()];
        let mut capacitance = Vec::new();
        for (j, wire) in wires.iter().enumerate() {
            let c: f64 = wire.charge[j].iter().sum();
            if !c.is_finite() || c <= 0. {
                return None;
            }
            let u = voltage(wire)?;
            add(&mut loss, &contribution(&wire.charge, &u), 1.);
            drops.push(u);
            capacitance.push(c);
        }
        loss.iter()
            .flatten()
            .all(|v| v.is_finite())
            .then_some(Self {
                wires,
                voltage: drops,
                loss,
                capacitance,
            })
    }

    pub(super) fn try_fit(&self, threshold: f64) -> Option<Candidate> {
        let mut coarse = Vec::new();
        let mut parts = Vec::new();
        for (j, wire) in self.wires.iter().enumerate() {
            let (f, small) = contract(wire, &self.voltage[j], j, &self.loss, threshold)?;
            parts.push(contribution(&small.charge, &voltage(&small)?));
            coarse.push(f);
        }
        let scales = calibrate(&parts, &self.loss)?;
        let mut realized = vec![vec![0.; parts.len()]; parts.len()];
        for ((fit, part), scale) in coarse.iter_mut().zip(parts).zip(scales) {
            add(&mut realized, &part, scale);
            for (_, _, r) in &mut fit.resistors {
                *r *= scale;
                if !r.is_finite() || *r < magic_netlist::LEAST_OHMS {
                    return None;
                }
            }
        }
        let mut loss = 0_f64;
        let mut seconds = 0_f64;
        for (i, row) in realized.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let diff = (self.loss[i][j] - v).abs();
                let norm = self.loss[i][i].sqrt() * self.loss[j][j].sqrt();
                if !diff.is_finite() || diff > 0.005 * norm || diff > 6e-13 * self.capacitance[j] {
                    return None;
                }
                if norm > 0. {
                    loss = loss.max(diff / norm);
                }
                seconds = seconds.max(diff / self.capacitance[j]);
            }
        }
        Some(Candidate {
            fits: coarse,
            loss,
            seconds,
        })
    }
}

// A uniform R scale on one wire scales its contribution to Q'U
// linearly. Match the diagonal simultaneously at all lossy ports.
// Preserve wires without a drop. There is no distinguished ground.
fn calibrate(parts: &[Matrix], original: &Matrix) -> Option<Vec<f64>> {
    let mut system = Vec::new();
    for (i, row) in original.iter().enumerate() {
        if row[i] > 0. && parts[i][i][i] > 0. {
            system.push(parts.iter().map(|p| p[i][i] / row[i]).collect());
        } else {
            let mut eq = vec![0.; original.len()];
            eq[i] = 1.;
            system.push(eq);
        }
    }
    let scales = crate::ports::solve(system, vec![1.; original.len()])?;
    scales
        .iter()
        .all(|&s| (0.8..=1.25).contains(&s))
        .then_some(scales)
}

const BANDS: usize = 24;

// Do not short across branches just because they have equal voltages.
// Protect both ends of a resistor that accounts for a large fraction
// of any *other* drive's loss, and cut voltage bands at those levels.
fn groups(wire: &Wire, u: &Matrix, j: usize, loss: &Matrix, threshold: f64) -> Vec<usize> {
    let own = &u[j];
    let n = own.len();
    let mut parent: Vec<_> = (0..n).collect();
    let peak = own.iter().copied().fold(0., f64::max);
    if n <= BANDS + 1 || peak == 0. {
        return parent;
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    for &(a, b, r) in &wire.edges {
        if u.iter()
            .enumerate()
            .any(|(i, v)| i != j && (v[a] - v[b]).powi(2) / r > threshold * loss[i][i])
        {
            keep[a] = true;
            keep[b] = true;
        }
    }
    let mut cuts: Vec<_> = own
        .iter()
        .zip(&keep)
        .filter_map(|(&v, &k)| k.then_some(v))
        .collect();
    cuts.sort_unstable_by(f64::total_cmp);
    let bands: Vec<_> = own
        .iter()
        .map(|&v| {
            let band = ((BANDS as f64 * (v / peak).sqrt()) as usize).min(BANDS - 1);
            (band, cuts.partition_point(|&cut| cut < v))
        })
        .collect();
    for &(a, b, _) in &wire.edges {
        if !keep[a] && !keep[b] && bands[a] == bands[b] {
            let x = root(&mut parent, a);
            let y = root(&mut parent, b);
            parent[x.max(y)] = x.min(y);
        }
    }
    for i in 0..n {
        parent[i] = root(&mut parent, i);
    }
    parent
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

// Average voltages weighted by the local charging load. To preserve
// the old edge current, multiply its resistance by new drop / old drop.
// Keep the original value across nearly equipotential regions where
// the old drop is negligible or the current would reverse.
fn contract(
    wire: &Wire,
    u: &Matrix,
    j: usize,
    loss: &Matrix,
    threshold: f64,
) -> Option<(Fit, Wire)> {
    let labels = groups(wire, u, j, loss, threshold);
    let taps: Vec<_> = (0..labels.len()).filter(|&i| labels[i] == i).collect();
    let mut index = vec![0; labels.len()];
    for (k, &i) in taps.iter().enumerate() {
        index[i] = k;
    }
    let mut charge = vec![vec![0.; taps.len()]; loss.len()];
    let mut means = vec![0.; taps.len()];
    let mut sums = vec![0.; taps.len()];
    let mut counts = vec![0; taps.len()];
    for (i, &rep) in labels.iter().enumerate() {
        let k = index[rep];
        for (q, orig) in charge.iter_mut().zip(&wire.charge) {
            q[k] += orig[i];
        }
        means[k] += u[j][i] * wire.charge[j][i];
        sums[k] += u[j][i];
        counts[k] += 1;
    }
    let total: f64 = charge[j].iter().sum();
    for k in 0..taps.len() {
        means[k] = if charge[j][k] > 1e-14 * total {
            means[k] / charge[j][k]
        } else {
            sums[k] / counts[k] as f64
        };
    }
    let mut conductance = BTreeMap::new();
    for &(a, b, r) in &wire.edges {
        let x = index[labels[a]];
        let y = index[labels[b]];
        if x == y {
            continue;
        }
        let old = u[j][a] - u[j][b];
        let drop = means[x] - means[y];
        let r = if old.abs() > 1e-10 * means[x].max(means[y])
            && old.signum() == drop.signum()
            && drop != 0.
        {
            r * (drop / old)
        } else {
            r
        };
        *conductance.entry((x.min(y), x.max(y))).or_insert(0.) += 1. / r;
    }
    let mut edges = Vec::new();
    let mut resistors = Vec::new();
    for ((a, b), g) in conductance {
        if !g.is_finite() || g <= 0. {
            return None;
        }
        edges.push((a, b, 1. / g));
        resistors.push((taps[a], taps[b], 1. / g));
    }
    let fit = Fit {
        terminals: labels.iter().copied().enumerate().collect(),
        weights: labels.iter().map(|&k| vec![(k, 1.)]).collect(),
        resistors,
    };
    Some((fit, Wire { edges, charge }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_on_two_branches_and_one_shared_return() {
        // Three plates. Under drive 0, draw 2 F and 3 F through
        // a common 1 ohm stem, then 3 and 4 ohms. The returns see
        // the opposite currents through 6 and 7 ohms.
        let wires = [
            Wire {
                edges: vec![(0, 1, 1.), (1, 2, 3.), (1, 3, 4.)],
                charge: vec![
                    vec![0., 0., 2., 3.],
                    vec![0., 0., -2., 0.],
                    vec![0., 0., 0., -3.],
                ],
            },
            Wire {
                edges: vec![(0, 1, 6.)],
                charge: vec![vec![0., -2.], vec![0., 2.], vec![0., 0.]],
            },
            Wire {
                edges: vec![(0, 1, 7.)],
                charge: vec![vec![0., -3.], vec![0., 0.], vec![0., 3.]],
            },
        ];
        let a = Array::new(&wires).unwrap();
        assert_eq!(a.capacitance, [5., 2., 3.]);
        // 5² + 2² (3 + 6) + 3² (4 + 7) = 160. Drives 1 and 2
        // share only the stem and dissipate a cross term of 2 × 3.
        let expected = [[160., -46., -114.], [-46., 40., 6.], [-114., 6., 108.]];
        for (row, want) in a.loss.iter().zip(expected) {
            for (v, w) in row.iter().zip(want) {
                assert!((v - w).abs() < 1e-12);
            }
        }
        let parts: Vec<_> = wires
            .iter()
            .zip(&a.voltage)
            .map(|(w, u)| contribution(&w.charge, u))
            .collect();
        let mut target = vec![vec![0.; 3]; 3];
        let scales = [1.11, 0.96, 1.08];
        for (m, s) in parts.iter().zip(scales) {
            add(&mut target, m, s);
        }
        for (x, y) in calibrate(&parts, &target).unwrap().iter().zip(scales) {
            assert!((x - y).abs() < 1e-12);
        }
        target[0][0] *= 3.;
        assert!(calibrate(&parts, &target).is_none());
        let rank_one = vec![vec![1., -1.], vec![-1., 1.]];
        assert!(calibrate(&[rank_one.clone(), rank_one.clone()], &rank_one).is_none());
    }

    #[test]
    fn preserve_branch_boundaries_and_significant_return_paths() {
        let n = 101;
        let w = Wire {
            edges: (1..n)
                .map(|i| (if i == 51 { 0 } else { i - 1 }, i, 1.))
                .collect(),
            charge: vec![],
        };
        let u = vec![vec![1.; n], vec![0.; n]];
        let loss = vec![vec![1.; 2]; 2];
        let y = groups(&w, &u, 0, &loss, 0.01);
        assert_eq!(y[0], 0);
        assert_eq!(y[50], 1);
        assert_eq!(y[100], 51);
        let mut u = u;
        u[1][26..51].fill(-0.2);
        let z = groups(&w, &u, 0, &loss, 0.01);
        assert_eq!(&z[24..28], &[1, 25, 26, 27]);
        assert_eq!(z[100], 51);
    }
}
