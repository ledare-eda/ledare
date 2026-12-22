// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Approximate a DC impedance by a sparse network made only of resistors.
//! Row zero is the reference and is omitted from the input impedance.

use super::super::solve::{Resistor, inverse};

const MIN: f64 = magic_netlist::LEAST_OHMS;
const SWEEPS: usize = 6;
const EDGES_PER_TAP: usize = 2;
type Matrix = Vec<Vec<f64>>;

#[derive(Clone, Copy)]
struct Pair {
    i: usize,
    j: usize,
    // Required voltage difference under a unit current from i to j.
    d: f64,
    tree: bool,
    g: f64,
}

impl Pair {
    fn importance(&self) -> f64 {
        self.g * self.d
    }

    fn reset(&mut self) {
        self.g = if self.tree {
            self.d.max(MIN).recip()
        } else {
            0.
        };
    }
}

// Build the grounded admittance on the retained taps, without the reference.
fn admittance(k: usize, pairs: &[Pair]) -> Matrix {
    let mut y = vec![vec![0.; k]; k];
    for &Pair { i, j, g, .. } in pairs {
        y[j - 1][j - 1] += g;
        if i > 0 {
            y[i - 1][i - 1] += g;
            y[i - 1][j - 1] -= g;
            y[j - 1][i - 1] -= g;
        }
    }
    y
}

// The MST in the requested distances supplies a connected initial network.
// Sort ties by indices. Equal electrodes have already been grouped together.
fn initial(z: &[Vec<f64>]) -> Option<Vec<Pair>> {
    let k = z.len();
    let mut pairs = Vec::with_capacity(k * (k + 1) / 2);
    for j in 1..=k {
        let r = z[j - 1][j - 1];
        for i in 0..j {
            let d = if i == 0 {
                r
            } else {
                z[i - 1][i - 1] + r - z[i - 1][j - 1] - z[j - 1][i - 1]
            };
            if !d.is_finite() || d < 1e-8 {
                return None;
            }
            pairs.push(Pair {
                i,
                j,
                d,
                tree: false,
                g: 0.,
            });
        }
    }
    pairs.sort_unstable_by(|a, b| a.d.total_cmp(&b.d).then((a.i, a.j).cmp(&(b.i, b.j))));
    let mut components: Vec<_> = (0..=k).collect();
    for p in &mut pairs {
        let a = components[p.i];
        let b = components[p.j];
        if a != b {
            for id in &mut components {
                if *id == b {
                    *id = a;
                }
            }
            p.tree = true;
            p.reset();
        }
    }
    Some(pairs)
}

// For grounded admittance Y, minimize tr(Y Z) - log det Y one edge at a
// time. A conductance change t adds t b b' with b the incidence vector.
// The objective changes by t d - log(1 + t r), where d is the target and
// r is the present effective resistance. The unconstrained minimizer
// 1/d - 1/r sets this pair exactly. Enforce the physical limits on g and
// use the rank-one inverse update for the next pair. A limited number of
// sweeps is enough for the trial. Re-solve and check the emitted result.
fn improve(k: usize, pairs: &mut [Pair]) -> Option<()> {
    for p in &mut *pairs {
        p.reset();
    }
    let mut y = vec![vec![0.; k + 1]; k + 1];
    let x = inverse(&admittance(k, pairs))?;
    for (row, v) in y[1..].iter_mut().zip(x) {
        row[1..].copy_from_slice(&v);
    }
    let mut u = vec![0.; k + 1];
    for _ in 0..SWEEPS {
        let mut change: f64 = 0.;
        for p in &mut *pairs {
            let (i, j) = (p.i, p.j);
            let r = y[i][i] + y[j][j] - y[i][j] - y[j][i];
            if !r.is_finite() || r <= 0. {
                return None;
            }
            let next = (p.g + (p.d.recip() - r.recip())).clamp(0., MIN.recip());
            let step = next - p.g;
            let size = step * r;
            if size.abs() < 1e-10 {
                continue;
            }
            if !size.is_finite() || 1. + size < 1e-10 {
                return None;
            }
            for ((v, a), b) in u.iter_mut().zip(&y[i]).zip(&y[j]) {
                *v = a - b;
            }
            let factor = step / (1. + size);
            for (row, a) in y.iter_mut().zip(&u).skip(1) {
                let t = a * factor;
                for (v, b) in row.iter_mut().zip(&u).skip(1) {
                    *v -= t * b;
                }
            }
            p.g = next;
            change = change.max(size.abs());
        }
        if change < 1e-7 {
            break;
        }
    }
    Some(())
}

// Check the final network, including any removed edges. The error limit
// refers to the group response alone, not to an arbitrary device current.
fn check(z: &[Vec<f64>], y: &[Vec<f64>], tolerance: f64) -> Option<()> {
    let actual = inverse(y)?;

    for (i, row) in actual.iter().enumerate() {
        for (j, a) in row.iter().enumerate() {
            let error = (a - z[i][j]).abs();
            let scale = z[i][i].sqrt() * z[j][j].sqrt();
            if !error.is_finite() || !scale.is_finite() || error > tolerance * scale || scale <= 0.
            {
                return None;
            }
            let v: f64 = row.iter().zip(&y[j]).map(|(x, g)| x * g).sum();
            if !v.is_finite() || (v - f64::from(i == j)).abs() > 1e-8 {
                return None;
            }
        }
    }
    Some(())
}

pub(super) fn fit(z: &[Vec<f64>], budget: usize) -> Option<(Vec<Resistor>, Matrix)> {
    let k = z.len();
    if k == 0 || k > budget {
        return None;
    }
    let mut pairs = initial(z)?;
    improve(k, &mut pairs)?;
    // Rank non-tree pairs by g*d. This is their contribution to
    // tr(Y Z). Refit with just the selected edges.
    let mut extra: Vec<_> = pairs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (!p.tree && p.importance() >= 1e-4).then_some(i))
        .collect();
    extra.sort_by(|&i, &j| pairs[j].importance().total_cmp(&pairs[i].importance()));
    let mut keep: Vec<_> = pairs.iter().map(|p| p.tree).collect();
    for &i in extra.iter().take(budget.min(EDGES_PER_TAP * k) - k) {
        keep[i] = true;
    }
    pairs = pairs
        .into_iter()
        .zip(keep)
        .filter_map(|(p, yes)| yes.then_some(p))
        .collect();
    improve(k, &mut pairs)?;
    polish(z, &mut pairs, 4.)?;
    pairs.retain(|p| p.importance() > 1e-6);
    if pairs.len() < k {
        return None;
    }
    let mut edges = Vec::with_capacity(pairs.len());
    pairs.sort_unstable_by_key(|p| (p.i, p.j));
    for p in &pairs {
        let r = p.g.recip();
        if !r.is_finite() || r < MIN {
            return None;
        }
        edges.push((p.i, p.j, r));
    }
    // A final solve checks KCL and rejects a disconnected support
    // if the optimization zeroed an edge in the spanning tree.
    let y = admittance(k, &pairs);
    check(z, &y, 0.25)?;
    Some((edges, y))
}

// Minimize squared relative response error, weighting the diagonal
// separately. X(g+t)=X(g)-alpha u u' with u=X(g)b and alpha=t/(1+tr).
fn polish(z: &[Vec<f64>], pairs: &mut [Pair], bonus: f64) -> Option<()> {
    let n = z.len();
    let mut x = inverse(&admittance(n, pairs))?;
    let scale: Vec<_> = (0..n).map(|i| z[i][i].recip()).collect();
    let mut u = vec![0.; n];
    let mut w = vec![0.; n];
    for _ in 0..4 {
        for p in &mut *pairs {
            let (i, j) = (p.i, p.j - 1);
            for h in 0..n {
                u[h] = x[j][h] - if i == 0 { 0. } else { x[i - 1][h] };
                w[h] = u[h] * scale[h];
            }
            let r = u[j] - if i == 0 { 0. } else { u[i - 1] };
            if !r.is_finite() || r <= 0. {
                return None;
            }
            let mut norm = 0.;
            let mut diagonal = 0.;
            let mut cross = 0.;
            for (k, row) in x.iter().enumerate() {
                let v = u[k] * w[k];
                norm += v;
                diagonal += v * v;
                let b: f64 = row
                    .iter()
                    .zip(&z[k])
                    .zip(&w)
                    .map(|((v, target), a)| (v - target) * a)
                    .sum();
                cross += w[k] * (b + bonus * w[k] * (row[k] - z[k][k]));
            }
            let mut alpha = cross / (norm * norm + bonus * diagonal);
            if !alpha.is_finite() {
                return None;
            }
            alpha = alpha.min(0.9 / r);
            let next = (p.g + alpha / (1. - alpha * r)).clamp(0., MIN.recip());
            let step = next - p.g;
            if step.abs() * r < 1e-10 || 1. + step * r < 1e-8 {
                continue;
            }
            let update = step / (1. + step * r);
            for (row, &a) in x.iter_mut().zip(&u) {
                let t = a * update;
                for (v, b) in row.iter_mut().zip(&u) {
                    *v -= t * b;
                }
            }
            p.g = next;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiring::solve::Factor;

    // Solve the emitted resistors from scratch without using the
    // admittance or its inverse from the optimizer.
    fn measured(edges: &[Resistor], n: usize) -> Matrix {
        assert!(
            edges
                .iter()
                .all(|&(i, j, r)| i < j && j <= n && r >= MIN && r.is_finite())
        );
        let factor = Factor::new(n + 1, edges).unwrap();
        (1..=n)
            .map(|j| factor.solve(&vec![(j, 1)]).unwrap()[1..].to_vec())
            .collect()
    }

    fn error(got: &Matrix, want: &Matrix) -> f64 {
        let mut worst = 0_f64;
        for (i, row) in got.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let scale = (want[i][i] * want[j][j]).sqrt();
                worst = worst.max((v - want[i][j]).abs() / scale);
            }
        }
        worst
    }

    #[test]
    fn fit_a_tree_and_a_bridge() {
        let tree = vec![vec![2., 2.], vec![2., 5.]];
        let (edges, _) = fit(&tree, 2).unwrap();
        assert_eq!(edges.len(), 2);
        assert!(error(&measured(&edges, 2), &tree) < 1e-10);
        // Three equal 1-ohm resistors form a triangle. A spanning tree
        // alone cannot give this transfer and both driving impedances.
        let z = vec![vec![2. / 3., 1. / 3.], vec![1. / 3., 2. / 3.]];
        let (edges, y) = fit(&z, 3).unwrap();
        assert_eq!(edges.len(), 3);
        assert!(error(&measured(&edges, 2), &z) < 1e-4);
        assert!(check(&z, &y, 1e-4).is_some());
        assert!(fit(&z, 1).is_none());
    }

    #[test]
    fn approximate_a_response_whose_exact_inverse_is_nonphysical() {
        // Average a pair of 1-ohm paths, and also drive their two
        // separate 1-ohm extensions. In the exact inverse the two
        // extensions would have a negative resistor between them.
        let z = vec![vec![0.5, 0.5, 0.5], vec![0.5, 2., 0.], vec![0.5, 0., 2.]];
        assert!(inverse(&z).unwrap()[1][2] > 0.);
        let (edges, _) = fit(&z, 4).unwrap();
        assert!(edges.len() <= 4);
        let e = error(&measured(&edges, 3), &z);
        assert!(e > 0. && e <= 0.25);
        assert_eq!(edges, fit(&z, 4).unwrap().0);
    }

    #[test]
    fn limit_fill_and_reject_bad_responses() {
        // A complete network can spend at most two resistors per tap.
        let mut z = vec![vec![0.15; 6]; 6];
        for (i, row) in z.iter_mut().enumerate() {
            row[i] = 1.;
        }
        for budget in [8, 21] {
            let (edges, _) = fit(&z, budget).unwrap();
            assert!(edges.len() <= budget.min(12));
            assert!(error(&measured(&edges, 6), &z) <= 0.25);
        }
        for bad in [0., f64::INFINITY, f64::NAN, MIN / 10.] {
            assert!(fit(&[vec![bad]], 1).is_none());
        }
        assert!(fit(&[vec![1., 1.], vec![1., 1.]], 3).is_none());
        assert!(check(&z, &[vec![1., -1.], vec![-1., 1.]], 0.25).is_none());
    }
}
