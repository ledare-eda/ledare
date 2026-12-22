// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fit the mean impedance and the voltage spread seen by channel
//! contacts. At fixed total current, a spread of source voltages
//! redistributes current between fingers. Averaging the contacts in
//! each voltage band loses the variation within the band.

use super::{
    BANDS, Factor, Fit, Group, MAX_TAPS, Resistor, average, bands, inverse, realize, smaller,
};

fn count(group: &Group) -> f64 {
    group.iter().map(|p| p.1 as f64).sum()
}

// Let A[b,i] be the fraction of terminal group i in band b. With the
// unadjusted band impedance Z, the original mean impedance B = A' Z A.
// Expand the drops of each channel's own bands about their mean by the
// ratio of the two standard deviations. The correction D to Z A has
// A' D = 0. Put L = I + D B^-1 A'. Then
//
//     Z* = L Z L',    Z* A = Z A + D,    A' Z* A = B.
//
// This keeps reciprocity and positive definiteness. We separately test
// whether the result can be made from positive two-terminal resistors.
fn lift(
    groups: &[Group],
    channels: usize,
    drops: &[Vec<f64>],
    base: &[Vec<f64>],
    admittance: &[Vec<f64>],
    split: &[Group],
    owners: &[usize],
) -> Option<Vec<Vec<f64>>> {
    let m = split.len();
    let mut result = vec![vec![0.; m]; m];
    for (i, row) in result.iter_mut().enumerate() {
        row[i] = 1.;
    }
    for i in 0..channels {
        let group = &groups[i];
        let h = base[i][i];
        let full = group
            .iter()
            .map(|&(j, w)| w as f64 * (drops[i][j] - h).powi(2))
            .sum::<f64>();
        let banded = split
            .iter()
            .zip(owners)
            .filter(|&(_, &j)| j == i)
            .map(|(p, _)| count(p) * (average(p, &drops[i]) - h).powi(2))
            .sum::<f64>();
        // Leave an effectively flat response unscaled. Avoid amplifying
        // small differences when the bands explain too little variation.
        if banded <= 1e-16 * count(group) * h * h {
            continue;
        }
        let gain = (full / banded).sqrt() - 1.;
        if !gain.is_finite() || gain.abs() > 0.35 {
            return None;
        }
        for (j, p) in split.iter().enumerate() {
            if owners[j] != i {
                continue;
            }
            let delta = gain * (average(p, &drops[i]) - h);
            for (k, &owner) in owners.iter().enumerate() {
                result[j][k] +=
                    delta * admittance[i][owner] * count(&split[k]) / count(&groups[owner]);
            }
        }
    }
    Some(result)
}

fn multiply(left: &[Vec<f64>], right: &[Vec<f64>]) -> Vec<Vec<f64>> {
    left.iter()
        .map(|row| {
            let mut out = vec![0.; right[0].len()];
            for (col, &w) in right.iter().zip(row) {
                for (u, &x) in out.iter_mut().zip(col) {
                    *u += x * w;
                }
            }
            out
        })
        .collect()
}

fn impedance(groups: &[Group], drops: &[Vec<f64>]) -> Vec<Vec<f64>> {
    groups
        .iter()
        .map(|g| drops.iter().map(|col| average(g, col)).collect())
        .collect()
}

// Only retry with fewer body bands when at least two of them would
// be occupied. The extreme drops always occupy opposite bins whenever
// the range is non-flat and the group has room for two. A flat body
// response can still use the original fit.
fn retry_body(group: &Group, drop: &[f64]) -> bool {
    bands(group, drop, 2.min(group.len() / 3)).len() >= 2
}

pub(super) fn fit(n: usize, edges: &[Resistor], groups: &[Group], channels: usize) -> Option<Fit> {
    let factor = Factor::new(n, edges)?;
    let solve = |parts: &[Group]| {
        parts
            .iter()
            .map(|g| factor.solve(g))
            .collect::<Option<Vec<_>>>()
    };
    let drops = solve(groups)?;
    let base = impedance(groups, &drops);
    let admittance = inverse(&base)?;
    // Fewer bands can make a passive realization possible. Below five
    // taps the ordinary method already tries a four-band network.
    // Once those choices fail on a channel with body contacts, try
    // the same channel resolutions with fewer body bands. Require
    // at least two in the retry to keep the body voltage spread.
    let fewest = if channels == 1 && groups.len() == 2 && retry_body(&groups[1], &drops[1]) {
        2
    } else {
        BANDS
    };
    for body in (fewest..=BANDS).rev() {
        for parts in ((BANDS + 1)..=MAX_TAPS).rev() {
            let mut split = Vec::new();
            let mut owners = Vec::new();
            for (i, g) in groups.iter().enumerate() {
                let size = if i < channels { parts } else { body };
                for band in bands(g, &drops[i], size.min(g.len() / 3)) {
                    split.push(band);
                    owners.push(i);
                }
            }
            let m = split.len();
            if !smaller(m, n) || m * (m + 1) > 2 * edges.len() {
                continue;
            }
            let Some(l) = lift(
                groups,
                channels,
                &drops,
                &base,
                &admittance,
                &split,
                &owners,
            ) else {
                continue;
            };
            let u = solve(&split)?;
            let z = impedance(&split, &u);
            let product = multiply(&l, &z);
            let adjusted: Vec<Vec<f64>> = product
                .iter()
                .map(|v| {
                    l.iter()
                        .map(|r| v.iter().zip(r).map(|(a, b)| a * b).sum())
                        .collect()
                })
                .collect();
            // U stores one node response per column (outer vector). Use
            // U L' to interpolate capacitor voltages. This keeps U L' A = U A
            // under original group currents before passive weight clipping.
            let values = multiply(&l, &u);
            if let Some(net) = realize(&split, &values, edges.len(), &adjusted) {
                return Some(net);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    // Check an unequal number of fingers on two channels and on a
    // channel sharing the wire with body contacts. The body keeps
    // its mean and cross impedance. Only channels require the spread.
    #[test]
    fn keep_both_mean_drops_their_cross_term_and_their_spread() {
        check(1, [72, 72], [8, 4]);
        check(2, [72, 72], [8, 8]);
    }

    #[test]
    fn taper_only_the_body_to_stay_within_the_resistor_budget() {
        // Even the five-band channel plus four body bands needs
        // room for 45 resistors. With 39 edges there is room for
        // 5 + 3 (36). With 33 there is only room for 5 + 2 (28).
        check(1, [24, 12], [5, 3]);
        check(1, [18, 12], [5, 2]);
    }

    #[test]
    fn only_retry_a_body_that_can_split() {
        let mut group: Group = (1..=6).map(|i| (i, 1)).collect();
        let mut drop = [0., 1., 1., 1., 1., 1., 1.];
        assert!(!retry_body(&group, &drop));
        drop[1] = 2.;
        assert!(retry_body(&group, &drop));
        group.pop();
        assert!(!retry_body(&group, &drop));
    }

    fn check(channels: usize, counts: [usize; 2], expected: [usize; 2]) {
        let mut edges = vec![(0, 1, 1.5), (1, 2, 0.6), (1, 3, 1.3)];
        let mut n = 4;
        let groups: Vec<Group> = (0..2)
            .map(|i| {
                (0..counts[i])
                    .map(|j| {
                        let k = n;
                        let w = 1 + (j + i) % 2;
                        edges.push((2 + i, k, (10. + (j * 7 % counts[i]) as f64) / w as f64));
                        n += 1;
                        (k, w)
                    })
                    .collect()
            })
            .collect();
        let model = fit(n, &edges, &groups, channels).unwrap();
        assert_eq!(model.terminals.len(), counts.iter().sum::<usize>());
        if expected[1] < BANDS {
            // The second channel must never be treated as a body.
            assert!(fit(n, &edges, &groups, 2).is_none());
        }
        assert!(model.resistors.len() <= edges.len());
        let nodes: BTreeSet<_> = model
            .resistors
            .iter()
            .flat_map(|&(i, j, _)| [i, j])
            .collect();
        assert_eq!(nodes.len(), 1 + expected.iter().sum::<usize>());
        let ids: BTreeMap<_, _> = nodes.iter().copied().zip(0..).collect();
        let reduced: Vec<_> = model
            .resistors
            .iter()
            .map(|&(i, j, r)| {
                assert!(r.is_finite() && r >= magic_netlist::LEAST_OHMS);
                (ids[&i], ids[&j], r)
            })
            .collect();
        let fitted = Factor::new(nodes.len(), &reduced).unwrap();
        let original = Factor::new(n, &edges).unwrap();
        let taps: BTreeMap<_, _> = model.terminals.iter().copied().collect();
        for (i, g) in groups.iter().enumerate() {
            let mut input = BTreeMap::<usize, usize>::new();
            for &(j, w) in g {
                *input.entry(ids[&taps[&j]]).or_default() += w;
            }
            assert_eq!(input.len(), expected[i]);
            let response = fitted.solve(&input.into_iter().collect()).unwrap();
            let v = original.solve(g).unwrap();
            let mut w = vec![0.; n];
            for (&source, tap) in &taps {
                w[source] = response[ids[tap]];
            }
            for group in &groups {
                assert!((average(group, &v) - average(group, &w)).abs() < 1e-10);
            }
            if i >= channels {
                continue;
            }
            let mean = average(g, &v);
            let sum = |u: &[f64]| {
                g.iter()
                    .map(|&(k, f)| f as f64 * (u[k] - mean).powi(2))
                    .sum::<f64>()
            };
            let variance = sum(&v);
            assert!(variance > 0.1);
            assert!((sum(&w) / variance - 1.).abs() < 1e-9, "channel {i}");
        }
        assert_eq!(model.weights.len(), n);
        for row in model.weights {
            assert!(row.iter().all(|&(i, w)| nodes.contains(&i) && w > 0.));
            assert!((row.iter().map(|p| p.1).sum::<f64>() - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn retry_after_a_split_hides_the_voltage_spread() {
        // Two outliers set the range. With eight bands all 238
        // interior values land in one bin. Seven bands split them.
        let mut edges = vec![(0, 1, 1.)];
        let mut group = vec![];
        for j in 0..240 {
            let r = match j {
                0 => 1.,
                1 => 2.,
                _ if j % 2 == 0 => 1.39,
                _ => 1.49,
            };
            edges.push((1, j + 2, r));
            group.push((j + 2, 1));
        }
        let drops = vec![Factor::new(242, &edges).unwrap().solve(&group).unwrap()];
        let split = bands(&group, &drops[0], 8);
        let groups = [group];
        let base = impedance(&groups, &drops);
        assert_eq!(split.len(), 3);
        assert!(
            lift(
                &groups,
                1,
                &drops,
                &base,
                &inverse(&base).unwrap(),
                &split,
                &[0; 3]
            )
            .is_none()
        );
        let fitted = fit(242, &edges, &groups, 1).unwrap();
        let taps: BTreeSet<_> = fitted.terminals.into_iter().map(|(_, j)| j).collect();
        assert_eq!(taps.len(), 4);
    }
}
