// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Several passive realizations of one net's DC response. All node
//! numbers refer to the original network. No new nodes are needed.

use super::Method;
use super::solve::{Factor, Group, Resistor, inverse};

mod balanced;
mod spokes;

pub(super) use spokes::geometry;

const MAX_TAPS: usize = 8;
// Aim for at least three contact nodes per band on the shared wire.
pub(super) const PAIR_CONTACTS: usize = 3 * MAX_TAPS;

const BANDS: usize = 4;
const MAX_GROUPS: usize = 24;

pub(super) struct Fit {
    /// Each device contact reconnects to its own group's representative.
    pub terminals: Vec<(usize, usize)>,
    pub resistors: Vec<Resistor>,
    /// Distribute each end of a capacitor over these nodes.
    pub weights: Vec<Vec<(usize, f64)>>,
}

pub(super) fn average(group: &Group, values: &[f64]) -> f64 {
    let sum: f64 = group.iter().map(|&(i, w)| values[i] * w as f64).sum();
    sum / group.iter().map(|&(_, w)| w).sum::<usize>() as f64
}

// Partition by voltage under uniform current per contact. Equal drops
// stay together, even across a wide plateau in a symmetric layout.
pub(super) fn bands(group: &Group, drop: &[f64], count: usize) -> Vec<Group> {
    let (mut lo, mut hi) = (f64::INFINITY, 0_f64);
    for &(i, _) in group {
        lo = lo.min(drop[i]);
        hi = hi.max(drop[i]);
    }
    if count < 2 || hi - lo <= 1e-10 * hi {
        return vec![group.clone()];
    }
    let mut parts = vec![vec![]; count];
    for &(i, w) in group {
        let bin = ((drop[i] - lo) * count as f64 / (hi - lo)) as usize;
        parts[bin.min(count - 1)].push((i, w));
    }
    parts.retain(|part| !part.is_empty());
    parts
}

fn smaller(m: usize, n: usize) -> bool {
    (1..=MAX_GROUPS).contains(&m) && (m + 1) * 10 < 9 * n
}

pub(super) fn fit(
    n: usize,
    edges: &[Resistor],
    groups: &[Group],
    method: Method,
    gate: Option<usize>,
) -> Option<Fit> {
    if !smaller(groups.len(), n) {
        return None;
    }
    let factor = Factor::new(n, edges)?;
    let solve = |groups: &[Group]| {
        groups
            .iter()
            .map(|g| factor.solve(g))
            .collect::<Option<Vec<_>>>()
    };
    let drops = solve(groups)?;
    if method == Method::Ladder && groups.len() == 1 {
        // A finer split can demand a sub-milliohm segment or save
        // too few nodes. One tap is the unsplit mean.
        return (1..=BANDS)
            .rev()
            .find_map(|count| ladder(&groups[0], &drops[0], count));
    }
    if matches!(method, Method::Bands | Method::Ladder) {
        let split: Vec<_> = groups
            .iter()
            .zip(&drops)
            .flat_map(|(g, v)| bands(g, v, BANDS.min(g.len() / 3)))
            .collect();
        if split.len() > groups.len()
            && smaller(split.len(), n)
            && let Some(v) = solve(&split)
            && let Some(fit) = network(&split, &v, edges.len())
        {
            return Some(fit);
        }
    }
    if method == Method::Ladder
        && let Some(i) = gate
        && let Some(arms) = separate(groups, &drops, i, edges)
    {
        return Some(arms);
    }
    network(groups, &drops, edges.len())
}

// A joint band fit can require negative resistors on a long gate
// branch. Before falling back to a single mean, try a ladder just
// for that branch. When grounded at the root, positive resistors
// make the gate drive positive on its entire connected component
// and zero on every other one. Test this separation without a
// tolerance. Keep the ordinary contact fit everywhere else.
fn separate(groups: &[Group], drops: &[Vec<f64>], gate: usize, edges: &[Resistor]) -> Option<Fit> {
    let bank = groups.get(gate)?;
    let drive = &drops[gate];
    if bank.len() < MAX_TAPS
        || groups
            .iter()
            .enumerate()
            .any(|(i, g)| i != gate && g.iter().any(|&(n, _)| drive[n] != 0.))
        // A zero from underflow must not masquerade as isolation.
        || edges.iter().any(|&(i, j, _)| {
            i != 0 && j != 0 && (drive[i] == 0.) != (drive[j] == 0.)
        })
    {
        return None;
    }
    let mut other = groups.to_vec();
    let mut responses = drops.to_vec();
    other.remove(gate);
    responses.remove(gate);
    let branch = network(&other, &responses, edges.len())?;
    // Both branches share the wire's ordinary tap and resistor budgets.
    let mut arm = (2..=MAX_TAPS.min(bank.len() / 3)).rev().find_map(|count| {
        let arm = ladder(bank, drive, count)?;
        let k = arm.resistors.len();
        (k > 1
            && smaller(k + other.len(), drive.len())
            && k + branch.resistors.len() <= edges.len())
        .then_some(arm)
    })?;
    arm.terminals.extend(branch.terminals);
    arm.resistors.extend(branch.resistors);
    for (i, w) in branch.weights.into_iter().enumerate() {
        if drive[i] == 0. {
            arm.weights[i] = w;
        }
    }
    Some(arm)
}

// For a single group, preserve the mean voltage in each band under
// the original excitation. Current in a segment is the fraction of
// contacts at and beyond that band. Other excitations are unconstrained.
fn ladder(group: &Group, drop: &[f64], count: usize) -> Option<Fit> {
    let parts = bands(group, drop, count);
    if !smaller(parts.len(), drop.len()) {
        return None;
    }
    let mut taps = vec![(0, 0.)];
    let mut terminals = Vec::new();
    let mut resistors = Vec::new();
    let total: usize = group.iter().map(|&(_, w)| w).sum();
    let mut remaining = total;
    for part in parts {
        let name = part[0].0;
        let v = average(&part, drop);
        let &(last, before) = taps.last()?;
        let r = (v - before) * total as f64 / remaining as f64;
        if r < magic_netlist::LEAST_OHMS || !r.is_finite() {
            return None;
        }
        resistors.push((last, name, r));
        taps.push((name, v));
        for (i, w) in part {
            terminals.push((i, name));
            remaining -= w;
        }
    }
    let weights = drop
        .iter()
        .map(|&v| {
            let j = taps.partition_point(|&(_, t)| t < v);
            if j == 0 {
                Some(vec![(0, 1.)])
            } else if j == taps.len() {
                Some(vec![(taps[j - 1].0, 1.)])
            } else {
                let (a, lo) = taps[j - 1];
                let (b, hi) = taps[j];
                normalize([(a, (hi - v) / (hi - lo)), (b, (v - lo) / (hi - lo))])
            }
        })
        .collect::<Option<_>>()?;
    Some(Fit {
        terminals,
        resistors,
        weights,
    })
}

// An individual contact can lie outside the range of the group means.
// Clip extrapolation only when distributing capacitance. Suppress tiny
// shares to bound fill, then conserve the charge between logical nets.
fn normalize(weights: impl IntoIterator<Item = (usize, f64)>) -> Option<Vec<(usize, f64)>> {
    let mut kept: Vec<_> = weights.into_iter().filter(|&(_, f)| f >= 1e-6).collect();
    let total: f64 = kept.iter().map(|&(_, f)| f).sum();
    if !total.is_finite() || total <= 0. {
        return None;
    }
    for (_, f) in &mut kept {
        *f /= total;
    }
    Some(kept)
}

// For contact-current distributions Q and grounded conductance G, the
// columns of drops are U = G^-1 Q. Z = Q' U takes group currents to
// contact-weighted mean voltages. Its inverse must admit ordinary positive
// resistors, a stronger requirement than positive definiteness.
fn network(groups: &[Group], drops: &[Vec<f64>], original: usize) -> Option<Fit> {
    let z: Vec<Vec<f64>> = groups
        .iter()
        .map(|g| drops.iter().map(|v| average(g, v)).collect())
        .collect();
    realize(groups, drops, original, &z)
}

// The balanced fit adjusts both the target impedance and the voltage
// interpolation. Require the same realizability and KCL checks for it.
fn realize(groups: &[Group], drops: &[Vec<f64>], original: usize, z: &[Vec<f64>]) -> Option<Fit> {
    let m = groups.len();
    let y = inverse(z)?;
    let names: Vec<_> = groups.iter().map(|g| g[0].0).collect();
    let mut realized = vec![vec![0.; m]; m];
    let mut resistors = Vec::new();
    for i in 0..m {
        // Column m denotes the reference. Reconstruct the admittance
        // from the actual resistors, omitting numerical zeros.
        for j in (i + 1)..=m {
            let g = if j == m {
                y[i].iter().sum()
            } else {
                -(y[i][j] + y[j][i]) * 0.5
            };
            let scale = if j == m {
                y[i][i]
            } else {
                y[i][i].min(y[j][j])
            };
            if !g.is_finite() || g < -1e-12 * scale {
                return None;
            }
            if g <= 1e-12 * scale {
                continue;
            }
            let r = g.recip();
            if r < magic_netlist::LEAST_OHMS || !r.is_finite() {
                return None;
            }
            resistors.push((names[i], names.get(j).copied().unwrap_or(0), r));
            realized[i][i] += g;
            if j < m {
                realized[j][j] += g;
                realized[i][j] = -g;
                realized[j][i] = -g;
            }
        }
    }
    if resistors.len() > original {
        return None;
    }
    // A unit injection in each column must come back as the same
    // injection on the realized network, including the zeros.
    for (i, row) in realized.iter().enumerate() {
        for (j, _) in z[0].iter().enumerate() {
            let current: f64 = (0..m).map(|k| row[k] * z[k][j]).sum();
            if !current.is_finite() || (current - f64::from(i == j)).abs() > 1e-9 {
                return None;
            }
        }
    }
    let mut weights = Vec::new();
    for (i, _) in drops[0].iter().enumerate() {
        // Reconstruct a wire voltage from group voltages using U Y.
        // The reference gets the remaining fraction.
        let mut shares = Vec::with_capacity(m + 1);
        let mut left = 1.;
        for (j, row) in realized.iter().enumerate() {
            let w: f64 = (0..m).map(|k| drops[k][i] * row[k]).sum();
            if !w.is_finite() {
                return None;
            }
            left -= w;
            shares.push((names[j], w));
        }
        shares.push((0, left));
        weights.push(normalize(shares)?);
    }
    let terminals = groups
        .iter()
        .zip(&names)
        .flat_map(|(g, &name)| g.iter().map(move |&(i, _)| (i, name)))
        .collect();
    Some(Fit {
        terminals,
        resistors,
        weights,
    })
}

pub(super) enum Distribution {
    Mesh(Fit),
    Tree(Fit),
}

// A large shared channel can be loaded from either side. Prefer a
// multi-terminal fit there. The single-channel alternative also applies
// to the other end of the transistor when the mesh is unrealizable.
pub(super) fn distributed<'a, 'b>(
    nodes: &[&str],
    edges: &[Resistor],
    groups: &[Group],
    channels: usize,
    pair: bool,
    geometry: impl FnOnce() -> &'a spokes::Geometry<'b>,
) -> Option<Distribution>
where
    'b: 'a,
{
    if nodes.len() <= 2 * MAX_TAPS
        || groups[..channels]
            .iter()
            .any(|g| g.len() < MAX_TAPS || g.iter().map(|p| p.1).sum::<usize>() < 2 * MAX_TAPS)
    {
        return None;
    }
    if pair && let Some(fit) = balanced::fit(nodes.len(), edges, groups, channels) {
        return Some(Distribution::Mesh(fit));
    }
    if channels == 1 {
        spokes::fit(nodes, edges, groups, geometry(), pair).map(Distribution::Tree)
    } else {
        None
    }
}
